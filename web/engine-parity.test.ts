// Runs the builder's output through the real engine validator (`frc-sim validate-season`) and
// checks that the builder's own check reaches the same accept or reject decision.
//
// This needs the release CLI built from this checkout (target/release/frc-sim, from
// `cargo build --release -p frc-sim`). Without it, or when it is older than src/model.rs, the
// group is reported as skipped, which is not a pass: fidelity.test.ts then remains the only
// parity evidence, and it compares against the ranges read out of the Rust source.
import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterAll, describe as group, expect, test } from "vitest";
import presetFile from "../data/driver-presets.json";
import base from "../seasons/range.json";
import { fields, fromShown, plainBot, problems, readDraft, setField, shownRange, toForceModel, withPreset, type Draft } from "./fidelity";
import { cases, draftWith, ranges } from "./fidelity.cases";
import { applied, merge, toSpec } from "./robots";
import type { Robot, Season, Variation } from "./types";

const bin = "target/release/frc-sim";
const built = existsSync(bin) && statSync(bin).mtimeMs >= statSync("src/model.rs").mtimeMs;
const dir = built ? mkdtempSync(join(tmpdir(), "fieldlab-parity-")) : "";
afterAll(() => {
  if (dir) rmSync(dir, { recursive: true, force: true });
});
// The bundled synthetic range season with its one robot given a bot policy, an equipment block
// and an arm, so every opt-in field has something to act on. Not an official field.
const season = base as unknown as Season;
const robot: Robot = {
  ...season.robots[0],
  bot: plainBot,
  equipment: { intake: true, shooter: true, place: true, climb: true, intake_edge: "Front", intake_width: null, transfer_ticks: 0, elevation_spread: 0 },
  arm: { reach: 0.8, height: 1, lift: 0.4, ticks: 150 },
};
let n = 0;
/** The engine's verdict on the robot the builder would store for this draft. */
function engine(d: Draft, from: Robot = robot): { ok: boolean; error: string } {
  const next = merge(from, applied(from, toSpec(from), false, d)),
    file = join(dir, `season-${n++}.json`);
  writeFileSync(file, JSON.stringify({ ...season, robots: [next] }));
  const run = spawnSync(bin, ["validate-season", "--definition", file], { encoding: "utf8" });
  return { ok: run.status === 0, error: run.stderr.trim() };
}
const code = { bot: "E_BOT", drivetrain: "E_DRIVETRAIN", reliability: "E_RELIABILITY", driver: "E_DRIVER", equipment: "E_EQUIPMENT" };

group.skipIf(!built)("the engine validator agrees with the builder's check", () => {
  test("the unedited test robot is valid", () => {
    expect(engine(readDraft(robot))).toEqual({ ok: true, error: "" });
  });
  test.each(ranges)("%s.%s at and just outside %d to %d", (...row) => {
    const [block, key] = row;
    for (const [v, ok] of cases(row)) {
      // The bot policy replaces the robot's own; everything else is layered on it.
      const d = { ...readDraft(robot), ...draftWith(block, key, v) },
        mine = problems(d).length === 0,
        theirs = engine(d);
      // A negative or fractional tick count cannot be read into the engine's unsigned field at all,
      // which it reports as a parse error; either way it is a rejection.
      expect(theirs.ok, `${block}.${key} = ${v}: engine says ${theirs.error || "valid"}`).toBe(ok);
      expect(mine, `${block}.${key} = ${v}: builder check`).toBe(theirs.ok);
      if (!theirs.ok && Number.isInteger(v) && v >= 0) expect(theirs.error, `${block}.${key} = ${v}`).toContain(code[block]);
    }
  });
  const shapes: [string, Variation][] = [
    ["uniform across the range", { Uniform: { min: 0, max: 300 } }],
    ["uniform reversed", { Uniform: { min: 51, max: 50 } }],
    ["uniform above the range", { Uniform: { min: 0, max: 301 } }],
    ["normal well formed", { Normal: { mean: 30, sd: 5, min: 10, max: 60 } }],
    ["normal mean on a limit", { Normal: { mean: 60, sd: 0, min: 10, max: 60 } }],
    ["normal mean below the minimum", { Normal: { mean: 9, sd: 5, min: 10, max: 60 } }],
    ["normal mean above the maximum", { Normal: { mean: 61, sd: 5, min: 10, max: 60 } }],
    ["normal negative spread", { Normal: { mean: 30, sd: -1, min: 10, max: 60 } }],
    ["normal reversed limits", { Normal: { mean: 30, sd: 5, min: 60, max: 10 } }],
  ];
  test.each(shapes)("Variation::within: %s", (_, v) => {
    const d: Draft = { ...readDraft(robot), driver: { align_delay: v } },
      theirs = engine(d);
    expect(problems(d).length === 0, theirs.error).toBe(theirs.ok);
  });
  test("cross-field rules", () => {
    const both = (d: Draft, ok: boolean, from: Robot = robot) => {
      const theirs = engine({ ...readDraft(from), ...d }, from);
      expect(theirs.ok, JSON.stringify(d) + " " + theirs.error).toBe(ok);
      expect(problems({ ...readDraft(from), ...d }).length === 0, JSON.stringify(d)).toBe(ok);
    };
    both({ reliability: { jam_chance: 0.1 } }, false);
    both({ reliability: { jam_chance: 0 } }, true);
    both({ reliability: { jam_chance: 0.1, jam_ticks: { Fixed: { value: 100 } } } }, true);
    both({ drivetrain: { max_force: 400, accel_curve: [[0, 6], [4, 1]], reference_mass: 50 } }, true);
    both({ drivetrain: { max_force: 400, accel_curve: [[0, 6], [4, 1]] } }, false);
    both({ drivetrain: { max_force: 400, reference_mass: 50 } }, false);
    both({ drivetrain: { max_force: 400, accel_curve: [[0.5, 6], [4, 1]], reference_mass: 50 } }, false);
    both({ drivetrain: { max_force: 400, accel_curve: [[0, 6], [4, 1], [4, 0.5]], reference_mass: 50 } }, false);
    both({ drivetrain: { max_force: 400, accel_curve: [[0, 6]], reference_mass: 50 } }, false);
    both({ driver: { label: "x".repeat(64), risk: 0.5 } }, true);
    both({ driver: { label: "x".repeat(65), risk: 0.5 } }, false);
    both({ driver: { label: " ", risk: 0.5 } }, false);
    // A driver profile without a bot policy (E_DRIVER).
    const { bot: _, ...unpiloted } = robot;
    both({ driver: { risk: 0.5 } }, false, unpiloted as Robot);
    both({}, true, unpiloted as Robot);
  });
  test("every preset from data/driver-presets.json is accepted as the builder writes it", () => {
    for (const p of presetFile.presets) expect(engine(withPreset(readDraft(robot), p.id)), p.id).toEqual({ ok: true, error: "" });
  });
  test("the migration to the force-limited model and every optional field at its shown limits are accepted", () => {
    const forced: Draft = { ...withPreset(readDraft(robot), "experienced"), drivetrain: toForceModel(7, 54).drivetrain };
    expect(engine(forced)).toEqual({ ok: true, error: "" });
    for (const u of ["imperial", "metric"] as const)
      for (const side of [0, 1] as const) {
        // All fields at their low ends together, then all at their high ends.
        let d = forced;
        for (const f of fields) d = setField(d, f.block, f.key, fromShown(f, shownRange(f, u)[side], u));
        d = setField(d, "reliability", "jam_ticks", { Fixed: { value: 100 } });
        expect(problems(d), `${u} ${side}`).toEqual([]);
        expect(engine(d), `${u} ${side}`).toEqual({ ok: true, error: "" });
      }
  });
  test("spin-up time on a robot without an equipment block is accepted with the block the builder writes", () => {
    const bare = season.robots[0];
    expect(bare.equipment ?? null).toBeNull();
    expect(engine(setField(readDraft(bare), "equipment", "spinup_ticks", 600), bare)).toEqual({ ok: true, error: "" });
  });
});
