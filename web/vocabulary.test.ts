// The shared parameter vocabulary (tests/fixtures/parameters.json, section "vocabulary"): the
// same cases run in tests/experiment.rs against the Rust core, so the workspace's ids, units,
// bounds, availability, baselines and quantization cannot drift from what the engine runs. The
// robots in the fixture are SYNTHETIC, derived from the synthetic Arena robot B1.
import { describe, expect, test } from "vitest";
import fixture from "../tests/fixtures/parameters.json";
import type { Robot } from "./types";
import { fidelityParameters, launchSpeed, unit } from "./parameters";
import { baselineOf, caveatOf, check, coreIdOf, emptyForm, forCore, offered, planFor, type Setting } from "./experiments";

type Case = { robot: string; id: string; value: number; changes?: Record<string, number>; effective?: number; refused?: "same" | "range" };
const v = fixture.vocabulary as unknown as {
  robots: Record<string, Robot>;
  parameters: { id: string; unit: string; min: number; max: number; owns: string[] }[];
  unavailable: Record<string, Record<string, string>>;
  caveat: Record<string, string[]>;
  baseline: Record<string, Record<string, number>>;
  cases: Case[];
};
const robot = (name: string) => structuredClone(v.robots[name]);
const close = (a: number, b: number, rel = 1e-9) => Math.abs(a - b) <= rel * Math.max(Math.abs(a), Math.abs(b), 1);
const the = (id: string) => {
  const p = forCore(id);
  if (!p) throw new Error(`no workspace setting for core id ${id}`);
  return p;
};
/** Every leaf of a robot as a JSON pointer; an absent lane or batch count is the engine's 1. */
function leaves(r: Robot): Map<string, unknown> {
  const out = new Map<string, unknown>();
  const walk = (at: string, x: unknown) => {
    if (x === null || x === undefined) return;
    if (Array.isArray(x)) x.forEach((y, i) => walk(`${at}/${i}`, y));
    else if (typeof x === "object") for (const [k, y] of Object.entries(x)) walk(`${at}/${k}`, y);
    else out.set(at, x);
  };
  walk("", JSON.parse(JSON.stringify(r)));
  for (const k of ["/profile/lanes", "/profile/pickup_batch"]) if (!out.has(k)) out.set(k, 1);
  return out;
}
function diff(a: Robot, b: Robot): Record<string, unknown> {
  const [x, y] = [leaves(a), leaves(b)],
    out: Record<string, unknown> = {};
  for (const [k, w] of y) if (x.get(k) !== w) out[k] = w;
  for (const k of x.keys()) if (!y.has(k)) out[k] = null;
  return out;
}
const unitOf = (p: Setting) => ("unit" in p ? (p as { unit: string }).unit : undefined);

describe("shared vocabulary", () => {
  test("every fidelity parameter and launch speed is listed with the core's unit, range and owned fields", () => {
    const ids = v.parameters.map((p) => p.id);
    for (const p of [...fidelityParameters, launchSpeed]) expect(ids, p.id).toContain(p.id);
    for (const row of v.parameters) {
      const p = the(row.id);
      expect(coreIdOf(p), row.id).toBe(row.id);
      expect(unitOf(p), row.id).toBe(row.unit);
      const b = p.bounds(robot("full"));
      expect(close(b.min, row.min) && close(b.max, row.max), `${row.id} ${b.min} to ${b.max}`).toBe(true);
      expect("owns" in p && p.owns, row.id).toEqual(row.owns);
    }
    // The workspace offers each core parameter once.
    const sent = offered().map(coreIdOf);
    expect(new Set(sent).size).toBe(sent.length);
  });
  test.each(Object.keys(v.robots))("availability, caveats and baselines on %s", (name) => {
    const r = robot(name);
    for (const { id } of v.parameters) {
      const p = the(id),
        a = p.available(r),
        word = v.unavailable[name]?.[id];
      if (word) {
        expect(a.ok, `${name} ${id}`).toBe(false);
        expect(!a.ok && a.reason.toLowerCase(), `${name} ${id}`).toContain(word);
        continue;
      }
      expect(a, `${name} ${id}`).toEqual({ ok: true });
      expect(caveatOf(p, r) !== null, `${name} ${id} caveat`).toBe(v.caveat[name].includes(id));
      const want = v.baseline[name]?.[id];
      const got = baselineOf(p, r);
      expect(Number.isNaN(got), `${name} ${id} baseline is a number`).toBe(false);
      if (want !== undefined) expect(close(got, want, 1e-12), `${name} ${id} baseline ${got}, want ${want}`).toBe(true);
    }
  });
  test.each(v.cases.map((c) => [`${c.robot} ${c.id} ${c.value}`, c] as const))("%s", (_, c) => {
    const r = robot(c.robot),
      p = the(c.id),
      // What the user types, in display units; the form converts back to the base unit.
      typed = c.value * unit(p.kind, "metric").k,
      planned = planFor(p, r, typed, "metric");
    if (c.refused === "same") {
      expect(!planned.ok && planned.reason).toMatch(/already (runs|uses)/);
      return;
    }
    if (c.refused === "range") {
      expect(!planned.ok && planned.reason).toMatch(/^The (minimum|maximum) is /);
      return;
    }
    expect(planned.ok, !planned.ok ? planned.reason : "").toBe(true);
    if (!planned.ok) return;
    // The value sent to the core is the base value (up to display-unit round trip).
    expect(close(planned.value, c.value), `${planned.value}`).toBe(true);
    // Written exactly as the core writes it: same fields, same stored values (f32 aside).
    const written = diff(r, p.write(r, c.value));
    expect(Object.keys(written).sort()).toEqual(Object.keys(c.changes!).sort());
    for (const [k, x] of Object.entries(c.changes!)) expect(close(written[k] as number, x, 1e-6), `${k}: ${written[k]} vs ${x}`).toBe(true);
    expect(Object.keys(diff(r, planned.robot)).sort()).toEqual(Object.keys(c.changes!).sort());
    expect(close(p.effective(p.write(r, c.value)).value, c.effective!, 1e-6), "effective").toBe(true);
  });
  test("a one-setting request carries the core id and the base value the core quantizes", () => {
    const r = robot("full");
    for (const c of v.cases.filter((x) => !x.refused && x.robot === "full")) {
      const p = the(c.id);
      const form = { ...emptyForm(0), question: "Synthetic vocabulary check?", parameter: p.id, value: String(c.value * unit(p.kind, "metric").k) };
      const { errors, request } = check(form, [r], "metric");
      expect(errors, c.id).toEqual([]);
      expect(request!.parameter, c.id).toBe(c.id);
      expect(close(request!.value as number, c.value), c.id).toBe(true);
    }
  });
});
