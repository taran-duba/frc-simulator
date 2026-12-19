// Mechanism search for the combobox: names, aliases, keywords, seasons and game pieces, with synonyms,
// common misspellings and one-letter typos. Synonym groups and misspellings follow the December 2026
// research report (docs/MECHANISM_CATALOG.md).
import { systems, type Part, type System } from "./library";

/** Words that mean the same thing to someone looking for a part. Each group searches as one. */
export const synonyms: string[][] = [
  ["tank", "differential", "skid steer", "wcd", "west coast", "6wd", "drop center"],
  ["swerve", "holonomic", "module"],
  ["otb", "over the bumper", "slapdown"],
  ["utb", "under the bumper"],
  ["hopper", "magazine", "storage"],
  ["indexer", "serializer", "spindexer", "conveyor"],
  ["shooter", "launcher", "flywheel"],
  ["elevator", "lift"],
  ["climber", "climb", "hang", "endgame"],
  ["claw", "gripper", "end effector", "manipulator"],
  ["treads", "tracks"],
  ["frisbee", "disc"],
];
/** Misspellings and run-together spellings, mapped to the word they mean. */
export const misspellings: Record<string, string> = {
  mechanum: "mecanum",
  macanum: "mecanum",
  meccanum: "mecanum",
  sweve: "swerve",
  swerv: "swerve",
  swirve: "swerve",
  elevater: "elevator",
  elavator: "elevator",
  spindexor: "spindexer",
  climer: "climber",
  telescopic: "telescoping",
  diffy: "differential",
  diff: "differential",
};
const stop = new Set(["a", "an", "the", "for", "that", "with", "of", "to", "and", "on", "in", "which", "can", "i", "want", "robot", "mechanism"]);

const norm = (s: string) =>
  s
    .toLowerCase()
    .replace(/[’'`]/g, "")
    .replace(/[^a-z0-9]+/g, " ")
    .trim();
const compact = (s: string) => norm(s).replace(/ /g, "");
/** Plural and verb endings off, so "balls" finds "ball" and "grabs" finds "grab". */
const stem = (w: string) =>
  w.length > 4 && w.endsWith("es") && !w.endsWith("ses") ? w.slice(0, -1) : w.length > 3 && w.endsWith("s") && !w.endsWith("ss") ? w.slice(0, -1) : w;

/** Edit distance, capped: only "at most one" matters here. */
function withinOne(a: string, b: string) {
  if (Math.abs(a.length - b.length) > 1) return false;
  let i = 0,
    j = 0,
    edits = 0;
  while (i < a.length && j < b.length) {
    if (a[i] === b[j]) (i++, j++);
    else {
      if (++edits > 1) return false;
      if (a.length > b.length) i++;
      else if (b.length > a.length) j++;
      else if (a[i + 1] === b[j] && a[i] === b[j + 1])
        ((i += 2), (j += 2)); // swapped letters
      else (i++, j++);
    }
  }
  return edits + (a.length - i) + (b.length - j) <= 1;
}

type Field = {
  kind: string;
  text: string;
  words: string[];
  whole: string;
  weight: number;
};
type Entry = { part: Part; fields: Field[] };
export type Hit = {
  part: Part;
  score: number;
  /** Why it matched, for the result row: an alias, a keyword or a season. */
  reason?: string;
};

const label: Record<System, string> = Object.fromEntries(systems.map((s) => [s.id, s.label])) as Record<System, string>;
function field(kind: string, text: string, weight: number): Field {
  return {
    kind,
    text,
    words: norm(text).split(" ").filter(Boolean).map(stem),
    whole: compact(text),
    weight,
  };
}
function index(p: Part): Entry {
  const fields: Field[] = [
    field("name", p.name, 6),
    field("name", p.short, 5),
    ...(p.aliases ?? []).map((a) => field("alias", a, 6)),
    ...(p.keywords ?? []).map((k) => field("keyword", k, 3)),
    field("system", label[p.system], 2),
    ...(p.tags?.gamePieces ?? []).map((g) => field("piece", g, 2)),
    ...(p.tags?.seasons ?? []).map((y) => field("season", String(y), 2)),
    ...(p.examples ?? []).map((e) => field("game", e.game, 1.5)),
    ...(p.cots ?? []).map((c) => field("product", c.vendor + " " + c.product, 4)),
    field("summary", p.summary, 1),
  ];
  if (p.since) fields.push(field("season", String(p.since), 1));
  return { part: p, fields };
}

/** One word of the query, with the words that stand in for it. A synonym counts for less than the word itself. */
function alternatives(word: string): [string, number][] {
  const w = misspellings[word] ?? word;
  const out = new Map<string, number>([
    [w, 1],
    [stem(w), 1],
  ]);
  for (const g of synonyms)
    if (g.some((x) => compact(x) === w || stem(compact(x)) === stem(w))) for (const x of g) if (!out.has(compact(x))) out.set(compact(x), 0.6);
  return [...out];
}
/** How well one query word matches one field: 1 exact, 0.8 prefix, 0.7 inside, 0.5 typo, 0 none; times the synonym's weight. */
function strength(alts: [string, number][], f: Field, word: string) {
  let best = 0;
  for (const [a, k] of alts) {
    if (f.words.includes(a) || f.whole === a) best = Math.max(best, k);
    else if (a.length >= 2 && (f.words.some((x) => x.startsWith(a)) || (a.length >= 3 && f.whole.startsWith(a)))) best = Math.max(best, 0.8 * k);
    // A run-together word ("maxswerve", "mk4i") inside a spaced field ("max swerve", "mk 4i").
    else if (a.length >= 4 && f.whole.includes(a)) best = Math.max(best, 0.7 * k);
  }
  if (!best && word.length >= 5 && f.kind !== "summary" && f.words.some((x) => x.length >= 4 && withinOne(word, x))) best = 0.5;
  return best;
}

export type Searcher = (query: string, opts?: { system?: System; limit?: number }) => Hit[];
/** Builds a searcher over a list of parts. The index is made once. */
export function searcher(list: Part[]): Searcher {
  const entries = list.map(index);
  return (query, opts = {}) => {
    const words = norm(query)
      .split(" ")
      .filter((w) => w && !stop.has(w));
    if (!words.length) return [];
    const whole = compact(query);
    const hits: (Hit & { matched: number })[] = [];
    for (const e of entries) {
      if (opts.system && e.part.system !== opts.system) continue;
      let score = 0,
        matched = 0,
        reason: string | undefined,
        reasonWeight = 0;
      for (const w of words) {
        const alts = alternatives(w);
        let best = 0,
          by: Field | undefined;
        for (const f of e.fields) {
          const s = strength(alts, f, w) * f.weight;
          if (s > best) [best, by] = [s, f];
        }
        if (best > 0) {
          matched++;
          score += best;
          if (by && by.kind !== "name" && by.kind !== "summary" && best > reasonWeight) [reason, reasonWeight] = [`${by.kind}: ${by.text}`, best];
        }
      }
      // A query that is a whole name or alias, however it is spaced, ranks first.
      const exact = e.fields.find((f) => (f.kind === "name" || f.kind === "alias" || f.kind === "product") && f.whole === whole);
      if (exact) {
        score += 20;
        if (exact.kind !== "name") reason = `${exact.kind}: ${exact.text}`;
      }
      const need = words.length <= 2 ? words.length : words.length - 1;
      if (matched >= need || exact)
        // The general family is the better first answer than one of its variants.
        hits.push({
          part: e.part,
          score: score + matched * 10 + (e.part.level === "family" ? 1.5 : 0),
          reason,
          matched,
        });
    }
    const rank = (p: Part) => (p.status === "restricted" || p.status === "illegal" ? 2 : p.status === "obsolete" || p.status === "discontinued" ? 1 : 0);
    hits.sort((a, b) => b.score - a.score || rank(a.part) - rank(b.part) || a.part.name.localeCompare(b.part.name));
    return hits.slice(0, opts.limit ?? 12).map(({ part, score, reason }) => ({ part, score, reason }));
  };
}
