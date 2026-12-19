import { expect, test } from "vitest";
import { controlNames } from "./controlNames";
import type { Robot, Season } from "./types";

const robot = { id: "B1", side: 0 } as Robot;
const season = (labels: boolean) =>
  ({
    piece: { id: "note" },
    targets: [
      { id: "speaker_b", side: 0, label: labels ? "Speaker" : undefined },
      { id: "mic_b", side: 0, piece_type: "high_note", label: "Microphone" },
      { id: "speaker_r", side: 1, label: "Red speaker" },
    ],
    stations: [
      { id: "amp_b", side: 0, kind: "Place", label: labels ? "Amp" : undefined },
      { id: "trap_b", side: 0, kind: "Place", from_climb: ["chain_b"], label: labels ? "Trap" : undefined },
      { id: "chain_b", side: 0, kind: "Climb", label: labels ? "Stage chain" : undefined },
      { id: "chain_b2", side: 0, kind: "Climb", label: labels ? "Stage chain (left)" : undefined },
    ],
    sources: [{ id: "src", side: 0, stock: 3, label: labels ? "Source" : undefined }],
  }) as unknown as Season;

test("controls are named after the game's own goals", () => {
  expect(controlNames(season(true), robot)).toEqual({
    intake: "intake note",
    fire: "shoot at Speaker",
    assist: "drive to Speaker and shoot",
    place: "place in Amp, or Trap while climbing",
    climb: "climb Stage chain and more",
    dump: "release Source",
  });
});

test("a season without labels keeps the plain names", () => {
  expect(controlNames(season(false), robot)).toMatchObject({ fire: "shoot", assist: "drive to shoot", place: "place", climb: "climb", dump: "human player dump" });
});
