// Words and numbers of the driving view and the run summary. Everything here comes from the frame
// the engine sent; nothing is worked out about the match itself.
import { show, type UnitSystem } from "./units";
import type { DriverView, Power, RunReport, Season } from "./types";

export const mmss = (ticks: number) => {
  const s = Math.max(0, Math.ceil(ticks / 100));
  return Math.floor(s / 60) + ":" + String(s % 60).padStart(2, "0");
};
export const seconds = (ticks: number, digits = 1) => (ticks / 100).toFixed(digits) + " s";
const whole = (ticks: number) => Math.max(1, Math.ceil(ticks / 100)) + " s";

/** What the goals of one alliance are called: the name they share, or "Goal". */
export function goalName(s: Pick<Season, "targets">, side: number) {
  const names = new Set(s.targets.filter((t) => t.side === side).map((t) => t.label));
  const [only] = names;
  return names.size === 1 && only ? only : "Goal";
}
/** "Hub closed, opens in 18 s". A change that hangs on who leads says "may". */
export function goalText(goal: NonNullable<DriverView["goal"]>, name: string) {
  const may = goal.unsure ? "may " : "";
  const verb = goal.open ? (may ? "close" : "closes") : may ? "open" : "opens";
  const next = goal.changes_in === undefined ? "" : `, ${may}${verb} in ${whole(goal.changes_in)}`;
  const grace = goal.grace ? `, pieces still count for ${whole(goal.grace)}` : "";
  return `${name} ${goal.open ? "open" : "closed"}${grace}${next}`;
}
/** The names of a season's piece types, in the order the engine counts them. */
export const pieceNames = (s: Pick<Season, "piece" | "extra_pieces">) =>
  [s.piece, ...(s.extra_pieces ?? [])].map((p) => {
    const name = p.id.replace(/[-_]/g, " ");
    return name[0].toUpperCase() + name.slice(1);
  });

const partNames: Record<string, string> = {
  battery: "battery",
  drive: "drive motors",
  limits: "drive current limits",
  shooter: "shooter motors",
  intake: "intake motors",
  feeder: "feeder motors",
  arm: "arm motors",
  climber: "climber motors",
};
/** Which parts of a power block are typical values, as a sentence. Null when none is. */
export function guessText(p: Pick<Power, "guessed">) {
  const parts = (p.guessed ?? []).map((g) => partNames[g] ?? g);
  if (!parts.length) return null;
  const list = parts.length > 1 ? parts.slice(0, -1).join(", ") + " and " + parts.at(-1) : parts[0];
  return `Typical values, not measured on this robot: ${list}.`;
}

/**
 * The current limits a drive runs with when the robot's code sets none, A per motor: what its motor
 * controller does by itself. Talon FX (Kraken and Falcon): 120 A stator, 70 A supply, 40 A after a
 * second at the limit, in place since Phoenix 6 of 2025
 * (v6.docs.ctr-electronics.com/en/2025/docs/yearly-changes/yearly-changelog.html). SPARK MAX: 80 A
 * (docs.revrobotics.com/brushless/spark-max/parameters), taken as motor current and, as an
 * estimate, for SPARK Flex too. Any other motor: none.
 */
export function controllerLimits(motor: string): Pick<Power["drive"], "stator_limit" | "supply_limit" | "sustained_limit"> {
  const none = { stator_limit: undefined, supply_limit: undefined, sustained_limit: undefined };
  if (/^(kraken|falcon)/.test(motor)) return { stator_limit: 120, supply_limit: 70, sustained_limit: 40 };
  return /^neo/.test(motor) ? { ...none, stator_limit: 80 } : none;
}

/** Holds a sign on screen long enough to read, in match ticks. */
export class Linger {
  private until = -1;
  private last = -1;
  constructor(private hold: number) {}
  see(on: boolean, tick: number) {
    if (tick < this.last) this.until = -1;
    this.last = tick;
    if (on) this.until = tick + this.hold;
    return tick <= this.until;
  }
}

/** Facts about a run that point at what to practise next, most important first. */
export function lessons(r: RunReport, units: UnitSystem): string[] {
  const out: string[] = [];
  const p = r.power;
  if (p?.brownouts) {
    // The electronics draw little and all the time, which nobody can drive around.
    const work = p.energy.map((e, i) => (r.mechanisms?.[i] === "Electronics" ? 0 : e)),
      top = work.indexOf(Math.max(...work));
    out.push(
      `The motors cut out ${p.brownouts === 1 ? "once" : p.brownouts + " times"}, for ${seconds(p.brownout_ticks)} in all. ${r.mechanisms?.[top] ?? "Drive"} took the most energy.`,
    );
  }
  if (r.cycles.length >= 2) {
    const slow = r.cycles.reduce((a, b) => (b[0] > a[0] ? b : a));
    const mean = r.cycles.reduce((n, c) => n + c[0], 0) / r.cycles.length;
    if (slow[0] > mean * 1.3) out.push(`The slowest cycle took ${seconds(slow[0])} and ended at ${mmss(slow[1])}. The average was ${seconds(mean)}.`);
  }
  if (r.cycles.length >= 6) {
    const third = Math.floor(r.cycles.length / 3);
    const mean = (c: [number, number][]) => c.reduce((n, x) => n + x[0], 0) / c.length;
    const [first, last] = [mean(r.cycles.slice(0, third)), mean(r.cycles.slice(-third))];
    if (Math.abs(last - first) > 0.1 * first)
      out.push(`Cycles got ${last > first ? "slower" : "faster"}: ${seconds(first)} on average at the start, ${seconds(last)} at the end.`);
  }
  if (p && p.ticks) {
    const share = (n: number) => Math.round((100 * n) / p.ticks);
    if (share(p.limited_ticks) >= 5) out.push(`The drive motors ran at their current limit ${share(p.limited_ticks)}% of the time. That is hard starts, reversals and pushing.`);
    if (share(p.slip_ticks) >= 5) out.push(`The wheels slipped ${share(p.slip_ticks)}% of the time. Slipping draws current without moving the robot.`);
    const top = Math.max(0, ...p.trace.map((t) => t[3]));
    if (top > 0) out.push(`Top speed was ${show(top, "speed", units)}.`);
  }
  return out;
}
/** The trace in ten second steps, for people who read numbers rather than lines. */
export function traceTable(trace: [number, number, number, number][], step = 10) {
  const rows: { from: number; low: number; amps: number; speed: number }[] = [];
  for (let i = 0; i < trace.length; ) {
    const from = Math.floor(trace[i][0] / step) * step,
      bin: typeof trace = [];
    while (i < trace.length && trace[i][0] < from + step) bin.push(trace[i++]);
    const mean = (k: 2 | 3) => bin.reduce((n, t) => n + t[k], 0) / bin.length;
    rows.push({ from, low: Math.min(...bin.map((t) => t[1])), amps: mean(2), speed: mean(3) });
  }
  return rows;
}
