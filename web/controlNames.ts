// Driver controls named in the game's own words, from the labels its season gives its goals.
import type { Robot, Season } from "./types";

const list = (names: (string | undefined)[], limit = 2) => {
  const unique = [...new Set(names.filter((n): n is string => !!n))];
  if (!unique.length) return "";
  return unique.length > limit ? unique.slice(0, limit).join(", ") + " and more" : unique.join(" or ");
};

/**
 * What each action does for this robot in this game ("shoot at Speaker", "place in Amp",
 * "climb Stage chain"). A goal without a label leaves the plain name, so an unlabeled or older
 * season reads exactly as before.
 */
export function controlNames(s: Season, r: Robot | undefined) {
  const side = r?.side;
  const takes = r?.allowed_pieces ?? [s.piece.id];
  const fits = (kind?: string | null) => takes.includes(kind ?? s.piece.id);
  const stations = (s.stations ?? []).filter((t) => t.side === side);
  const goals = list(s.targets.filter((t) => t.side === side && fits(t.piece_type)).map((t) => t.label));
  const slots = list(stations.filter((t) => t.kind === "Place" && !t.from_climb && fits(t.piece_type)).map((t) => t.label));
  const hanging = list(stations.filter((t) => t.kind === "Place" && t.from_climb).map((t) => t.label));
  const bars = list(stations.filter((t) => t.kind === "Climb").map((t) => t.label), 1);
  const feeds = list((s.sources ?? []).filter((g) => g.side === side && g.stock > 0).map((g) => g.label), 1);
  const piece = takes.length === 1 ? takes[0].replace(/[_-]+/g, " ") : "";
  return {
    intake: piece ? `intake ${piece}` : "intake",
    fire: goals ? `shoot at ${goals}` : "shoot",
    assist: goals ? `drive to ${goals} and shoot` : "drive to shoot",
    place: (slots ? `place in ${slots}` : "place") + (hanging ? `, or ${hanging} while climbing` : ""),
    climb: bars ? `climb ${bars}` : "climb",
    dump: feeds ? `release ${feeds}` : "human player dump",
  };
}
