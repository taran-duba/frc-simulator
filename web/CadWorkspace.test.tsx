// The From CAD page's pieces on a small made-up robot; the season is the SYNTHETIC Arena.
import { describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ReactElement } from "react";
import arenaRaw from "../seasons/arena.json?raw";
import type { Finding } from "./bench";
import { Builder } from "./Builder";
import type { Assembly, CadOpen, Derived, RobotCad, Setup } from "./cad";
import { changesOf, Done, Findings } from "./CadApply";
import { Facing, Weight } from "./CadCheck";
import { GetRobot } from "./CadGet";
import { dropped, importing, type Importing } from "./cadImport";
import { Joints } from "./CadJoints";
import { Parts } from "./CadParts";
import { SoftPieces } from "./CadSoft";
import { findingRows } from "./cadText";
import { CadWorkspace, Selection } from "./CadWorkspace";
import { afterCad, fromSpec, keepCad, presetSpec, presets, toSpec } from "./robots";
import type { Info, Robot, Season } from "./types";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

const page = (el: ReactElement) =>
  renderToStaticMarkup(el)
    .replace(/<[^>]+>/g, " ")
    .replace(/&#x27;/g, "'")
    .replace(/&quot;/g, '"')
    .replace(/&amp;/g, "&")
    .replace(/\s+/g, " ");
const nothing = () => {};
const never = <T,>() => new Promise<T>(nothing);
const arena = JSON.parse(arenaRaw) as Season;

const box = [[-0.3, -0.3, 0], [0.3, 0.3, 0.1]];
const assembly = {
  version: 1, id: "0123456789abcdef", source: { kind: "Step", name: "Test bot" }, mates: [], relations: [], bounds: box, triangles: 24, notes: [],
  parts: [
    { id: 0, name: "Belly pan", path: ["Test bot"], box, first: 0, count: 12, volume: 0.001, mass: 6, mass_from: "Material", com: [0, 0, 0], inertia: [] },
    { id: 1, name: "Wheel", path: ["Test bot"], box, first: 12, count: 12, volume: 0.001, mass: 1, mass_from: "Assumed", com: [0, 0, 0], inertia: [] },
  ],
} as unknown as Assembly;
const setup: Setup = {
  version: 1, up: "ZPlus", front: "XPlus", bumper: 0.08, parts: [], groups: [{ name: "Wheel", parts: [1] }],
  joints: [{ name: "Left wheel", kind: "Revolute", role: "DriveWheel", group: 0, origin: [0, 0, 0], axis: [0, 1, 0], motor: "neo", motors: 1, ratio: 6.75 }],
};
const finding = (field: string, value: unknown, basis: Finding["basis"] = "Cad") => ({ field, value, unit: "", basis, from: "Read from the drawing." }) as Finding;
const cad: RobotCad = { id: assembly.id, name: "Test bot", placement: { position: [0, 0, 0], rotation: [0, 0, 0, 1] }, base: 0.1, solids: [], inertia: [3, 3, 4], joints: [] };
const derived: Derived = { cad, findings: [finding("/profile/size", [0.9, 0.8, 0.5]), finding("/profile/mass", 60, "Assumed")], notes: ["No shooter was found."] };
const idle: Importing = { busy: false, progress: "", started: 0, trouble: null, done: null };

const get = (p: Partial<Parameters<typeof GetRobot>[0]>) => (
  <GetRobot entries={[]} open={null} keys={{ saved: false, host: "cad.onshape.com" }} importing={idle} units="metric" choose={nothing} remove={nothing} start={nothing} cancel={nothing} dismiss={nothing} saveKeys={async () => true} forgetKeys={nothing} {...p} />
);

describe("getting the robot", () => {
  it("puts a STEP file first and offers the ways that keep more under it", () => {
    const text = page(get({}));
    const order = ["Choose a STEP file Works with every CAD program", "Using SolidWorks? Keep your mates Also keeps masses", "Using Onshape? Keep your mates Also keeps masses", "Only have a SolidWorks Pack and Go zip?"].map((w) => text.indexOf(w));
    expect(order.every((at) => at >= 0)).toBe(true);
    expect(order).toEqual([...order].sort((a, b) => a - b));
    // What a STEP file leaves to the user is said before they choose it.
    expect(text).toContain("You then set what moves, and check the weight.");
    expect(text).toContain("No robots yet");
    expect(page(get({ entries: null }))).toContain("Looking for robots");
  });
  it("asks for the keys in password fields that hold nothing, and holds the link back until they are saved", () => {
    const html = renderToStaticMarkup(get({ first: "onshape" }));
    for (const name of ["access", "secret"]) {
      const field = html.match(new RegExp(`<input[^>]*name="${name}"[^>]*>`))![0];
      expect(field).toContain('type="password"');
      expect(field).not.toContain("value=");
      expect(field).toContain('autoComplete="off"');
    }
    expect(html).toMatch(/<input[^>]*disabled=""[^>]*name="link"/);
    const saved = renderToStaticMarkup(get({ first: "onshape", keys: { saved: true, host: "cad.onshape.com" } }));
    expect(saved).not.toContain("password");
    expect(saved).toContain("Forget keys");
  });
  it("says where a zip goes and keeps the public yes off", () => {
    const html = renderToStaticMarkup(get({ first: "pack", keys: { saved: true, host: "cad.onshape.com" }, zip: "/home/a/Robot.zip" }));
    expect(html).toMatch(/aria-label="Allow a public document"[^>]*aria-(checked|pressed)="false"|aria-(checked|pressed)="false"[^>]*aria-label="Allow a public document"/);
    const text = page(get({ first: "pack", keys: { saved: true, host: "cad.onshape.com" }, zip: "/home/a/Robot.zip" }));
    expect(text).toContain("uploads the whole zip to your own Onshape account");
    expect(text).toContain("A free Onshape account can only make public ones");
    expect(text).toContain("Upload Robot.zip");
  });
  it("shows progress with a way out, and an error with what to do next", () => {
    const busy = page(get({ importing: { ...idle, busy: true, started: Date.now(), progress: "Reading part 4 of 80" } }));
    expect(busy).toContain("Reading part 4 of 80");
    expect(busy).toContain("Cancel");
    expect(page(get({ importing: { ...idle, trouble: { code: "E_STEP", text: "No solids.", next: "Export it again." } } }))).toContain("No solids. Export it again.");
  });
  it("tells dropped files apart by name", () => {
    expect(dropped(["/a/Bot.STEP"])).toEqual({ source: "step", path: "/a/Bot.STEP" });
    expect(dropped(["/a/bot.fieldlab-robot"])).toMatchObject({ source: "solidworks" });
    expect(dropped(["/a/bot.zip"])).toMatchObject({ source: "pack" });
    expect(dropped(["/a/bot.SLDASM"])).toContain("File, Save As, STEP");
    expect(dropped(["/a/1.step", "/a/2.step"])).toBe("Drop one robot file at a time.");
  });
  it("runs one import at a time and reports how it ended", async () => {
    let finish: (id: string) => void = nothing;
    invoke.mockImplementation((op: string) => (op === "robot_ingest" ? new Promise((yes) => (finish = yes)) : Promise.resolve("")));
    const first = importing.start({ source: "step" });
    await importing.start({ source: "solidworks" });
    expect(invoke.mock.calls.filter(([op]) => op === "robot_ingest")).toHaveLength(1);
    expect(importing.get().busy).toBe(true);
    finish("0123456789abcdef");
    await first;
    expect(importing.get()).toMatchObject({ busy: false, done: "0123456789abcdef" });
    invoke.mockRejectedValue("E_STOP: cancelled");
    await importing.start({ source: "step" });
    expect(importing.get().trouble?.cancelled).toBe(true);
    importing.clear();
    expect(importing.get()).toEqual(idle);
  });
});

describe("checking it", () => {
  it("names the sides, the joints and the guesses in plain words", () => {
    expect(page(<Facing setup={setup} edit={nothing} />)).toContain("The front is its Front Left side Back Right side");
    const weight = page(<Weight a={assembly} setup={setup} units="metric" mass={null} edit={nothing} guesses={nothing} />);
    expect(weight).toContain("7 kg");
    expect(weight).toContain("1 kg of it is a guess");
    const joints = page(<Joints a={assembly} setup={setup} active={null} selected={new Set()} motors={[]} units="metric" focus={nothing} edit={nothing} />);
    expect(joints).toContain("Drive wheel rolls the robot along the floor Left wheel Turns on a side to side axle");
    const parts = page(<Parts a={assembly} setup={setup} selected={new Set()} units="metric" find={() => never()} select={nothing} edit={nothing} />);
    expect(parts.indexOf("Belly pan")).toBeLessThan(parts.indexOf("Wheel"));
    expect(parts).toContain("Guess");
  });
  it("offers what fits the selection", () => {
    const open = { assembly, setup, derived } as CadOpen;
    const bar = (ids: number[], joint: number | null = null) => page(<Selection open={open} setup={setup} selected={new Set(ids)} joint={joint} units="metric" edit={nothing} clear={nothing} focus={nothing} />);
    expect(bar([])).toContain("Click a part to select it");
    expect(bar([1])).toContain("Wheel 1 kg, moves with Left wheel");
    expect(bar([1])).toContain("Fix to the frame");
    expect(bar([0], 0)).toContain("Add to Left wheel");
    expect(bar([0], 0)).not.toContain("Fix to the frame");
  });
});

describe("putting it on a robot", () => {
  it("lets every value be skipped except the size", () => {
    const html = renderToStaticMarkup(<Findings derived={derived} season={arena} slot={0} skip={new Set(["/profile/mass"])} units="metric" toggle={nothing} choose={nothing} />);
    const [size, mass] = html.match(/<input type="checkbox"[^>]*>/g)!;
    expect(size).toContain("disabled");
    expect(size).toContain("checked");
    expect(mass).not.toContain("disabled");
    expect(mass).not.toContain("checked");
    expect(html).toContain("No shooter was found.");
    expect(html).toContain("Guess");
  });
  it("lists only what really changed", () => {
    const rows = findingRows(derived.findings, arena.robots[0], "metric");
    const changes = changesOf(rows, new Set(["/profile/mass"]));
    expect(changes.map((c) => c.label)).toEqual(["Size with bumpers"]);
    const text = page(<Done applied={{ slot: 0, name: "B1", changes, kept: 1 }} busy={false} drive={nothing} tune={nothing} again={nothing} />);
    expect(text).toContain("B1 is drawn from the CAD");
    expect(text).toContain("Drive it now");
    expect(text).toContain("own value for 1 other thing");
    const moved = "B1 is too large for the place it started from, so it now starts 4 cm away, at x 3.59 m and y 3.30 m.";
    expect(text).not.toContain("too large");
    expect(page(<Done applied={{ slot: 0, name: "B1", changes, kept: 1, moved }} busy={false} drive={nothing} tune={nothing} again={nothing} />)).toContain(moved);
  });
});

it("opens on the first step with the later ones shut", () => {
  const info = { project: { season: arena, human: null }, epoch: 1 } as unknown as Info;
  const html = renderToStaticMarkup(
    <CadWorkspace info={info} slot={0} locked={false} units="metric" tabs={null} command={() => never()} load={async () => {}} leave={async () => true} drive={nothing} tune={nothing} drop={{ current: null }} />,
  );
  expect(html).toContain("See your own robot here");
  // Check it, Put it on and the cut list all wait for a robot.
  expect(html.match(/role="tab"[^>]*disabled/g)).toHaveLength(3);
});

describe("a robot drawn from CAD in the builder", () => {
  const r: Robot = { ...arena.robots[0], cad };
  const season: Season = { ...arena, robots: [r, ...arena.robots.slice(1)] };
  const builder = (s: Season) => page(<Builder season={s} slot={0} select={nothing} locked={false} units="metric" setUnits={nothing} apply={nothing} dirty={nothing} cad={{ change: nothing, clear: nothing }} />);
  it("says so, with a way to change it or go back to the box", () => {
    expect(builder(season)).toContain("Drawn from CAD: Test bot Change Use the plain box instead");
    expect(builder(arena)).not.toContain("Drawn from CAD");
  });
  it("keeps the CAD's size and weight when a preset is loaded", () => {
    const now = toSpec(r);
    const made = keepCad(r, presetSpec(r, now, presets[0], season, "metric").spec, now);
    expect([made.length, made.width, made.height, made.mass]).toEqual([now.length, now.width, now.height, now.mass]);
    expect(fromSpec(r, made).profile!.size).toEqual(r.profile.size);
    // The same preset on a plain robot is free to change them.
    expect(keepCad(arena.robots[0], { ...now, mass: 1 }, now).mass).toBe(1);
  });
  it("scales how hard it is to turn with a new weight", () => {
    const out = fromSpec(r, { ...toSpec(r), mass: (r.profile.mass as number) / 2 });
    expect(out.cad!.inertia).toEqual([1.5, 1.5, 2]);
    expect(fromSpec(r, toSpec(r)).cad).toBeUndefined();
  });
});

it("explains the squishy pieces switch and locks it while a match runs", () => {
  const html = renderToStaticMarkup(<SoftPieces on={false} locked pieces={[{ id: "fuel" }]} set={nothing} />);
  expect(html).toContain("disabled");
  expect(html).toContain("Squishy pieces");
  expect(html).toContain("estimate");
  const guess = "fuel: it takes about 70 N to squash it by 10%. This is an estimate, scaled from Fuel (2026), the most similar piece on file.";
  const pieces = [{ id: "fuel", soft: { squash: 70, damping: 0.2 } }, { id: "gem" }];
  const on = renderToStaticMarkup(<SoftPieces on locked={false} pieces={pieces} notes={[guess]} set={nothing} />);
  expect(on).toContain(guess);
  expect(renderToStaticMarkup(<SoftPieces on={false} locked={false} pieces={pieces} notes={[guess]} set={nothing} />)).not.toContain(guess);
  // Opened again later, the engine's sentences are gone but the numbers are in the game.
  const later = renderToStaticMarkup(<SoftPieces on locked={false} pieces={pieces} set={nothing} />);
  expect(later).toContain("fuel: it takes about 70 N to squash it by 10%. Treat this as an estimate");
  expect(later).toContain("gem: it stays rigid.");
});

it("a robot whose CAD has swerve modules is not called an H-drive in the builder", () => {
  expect(afterCad({ drive: "h-drive-slide", intake: "over" }, "Swerve")).toEqual({ drive: "swerve-drive", intake: "over" });
  expect(afterCad({}, "Swerve").drive).toBe("swerve-drive");
  // A swerve someone already picked is more exact than the CAD, and a drivetrain left out changes nothing.
  expect(afterCad({ drive: "swerve-wcp-x2" }, "Swerve").drive).toBe("swerve-wcp-x2");
  expect(afterCad({ drive: "h-drive-slide" }, undefined).drive).toBe("h-drive-slide");
});
