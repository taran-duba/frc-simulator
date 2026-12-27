import { describe, expect, test, vi } from "vitest";
import { driverPresets } from "./fidelity";
import { FIDELITY_RANGE } from "./parameters";
import { archetypes, driveEstimate, motorDrivetrain, presetDraft, presets, PRESET_DRIVER } from "./robots";

describe("famous robots come set up with the newer settings", () => {
  test("the motor estimate follows the year: Falcons before 2024, Krakens from 2024", () => {
    expect(driveEstimate(2023).motor).toBe("Falcon 500");
    expect(driveEstimate(2024).motor).toBe("Kraken X60");
  });
  test("peak force and free speed come from the motor, gearing and wheel", () => {
    // 4 Krakens limited to 60 A (7.09 N·m × 60 / 366 A), 6.75:1, 90 % efficient, 2 in wheel radius.
    const kraken = motorDrivetrain(driveEstimate(2026));
    expect(kraken.max_force).toBeCloseTo((4 * ((7.09 * 60) / 366) * 6.75 * 0.9) / 0.0508, 1);
    // 6000 rpm at the wheel through 6.75:1: 4.73 m/s.
    expect(kraken.free_speed).toBeCloseTo(4.73, 2);
    const falcon = motorDrivetrain(driveEstimate(2022));
    expect(falcon.free_speed).toBeCloseTo(5.03, 2);
  });
  test("every preset's drivetrain sits inside the validated ranges", () => {
    const [flo, fhi] = FIDELITY_RANGE.drivetrain.max_force,
      [slo, shi] = FIDELITY_RANGE.drivetrain.free_speed;
    for (const p of presets) {
      const d = presetDraft({}, p).drivetrain!;
      expect(d.max_force).toBeGreaterThanOrEqual(flo);
      expect(d.max_force).toBeLessThanOrEqual(fhi);
      expect(d.free_speed!).toBeGreaterThanOrEqual(slo);
      expect(d.free_speed!).toBeLessThanOrEqual(shi);
    }
  });
  test("a preset switches the bot policy on with the elite driver profile and keeps other blocks", () => {
    const elite = driverPresets.find((x) => x.id === PRESET_DRIVER)!;
    const d = presetDraft({ reliability: { intake_success: 0.9 } }, presets[0]);
    expect(d.bot).toMatchObject(elite.bot);
    expect(d.driver).toEqual(elite.driver);
    expect(d.reliability).toEqual({ intake_success: 0.9 });
  });
});

test("damaged saved robots are left out instead of crashing the pages that list them", () => {
  const stored = (v: string) =>
    vi.stubGlobal("localStorage", { getItem: () => v, setItem: () => {}, removeItem: () => {} });
  for (const v of ["{}", "[null]", '[{"name":"x"}]', "{", '"text"']) {
    stored(v);
    expect(archetypes(), v).toEqual([]);
  }
  vi.unstubAllGlobals();
});
