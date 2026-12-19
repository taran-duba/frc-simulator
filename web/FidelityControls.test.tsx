import { describe as group, expect, test } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ReactElement } from "react";
import presetFile from "../data/driver-presets.json";
import { Builder } from "./Builder";
import { DriverPanel, Provenance, ReliabilityGroup, ResponseModel, profileChoices, responseModels } from "./FidelityControls";
import { readDraft, setBot, setField, toForceModel, withPreset, type Draft } from "./fidelity";
import type { Robot, Season } from "./types";

// Server-side render checks for the builder's fidelity controls. The robots and seasons here are
// synthetic test data, not taken from any official field or measurement.
const robot: Robot = {
  id: "B1",
  side: 0,
  profile: {
    drive: "Swerve", size: [0.75, 0.72, 0.45], mass: 54, speed: 4, accel: 7, yaw_rate: 5, grip: 1,
    capacity: 12, pickup_ticks: 15, intake: 0.28, outlet: [0.25, 0, 0.37], launch: 6.4, elevation: 0.85, fire_ticks: 25,
  },
  equipment: { intake: true, shooter: true, place: true, climb: true, intake_edge: "Front", transfer_ticks: 20, elevation_spread: 0.02 },
  arm: { reach: 0.8, height: 1, lift: 0.4, ticks: 150 },
  bot: { role: "Scorer", speed_scale: 0.92, reaction_ticks: 10, steering_noise: 0 },
  route: [],
  start: [1, 1, 0],
  preload: 8,
};
const text = (el: ReactElement) =>
  renderToStaticMarkup(el)
    .replace(/<[^>]+>/g, " ")
    .replace(/&#x27;/g, "'")
    .replace(/&amp;/g, "&")
    .replace(/\s+/g, " ");
const none = () => {};

group("drive tab response model", () => {
  const model = (draft: Draft, base: Draft = readDraft(robot), surface = 1) =>
    text(<ResponseModel id="B1" draft={draft} base={base} accel={7} mass={54} grip={1} speed={4} surface={surface} units="metric" set={none} />);
  test("the legacy model shows only the choice and what it does", () => {
    const page = model(readDraft(robot));
    expect(page).toContain("Response model");
    // Radix renders the picker's options only in the browser; the list itself is checked here.
    expect(responseModels.map((m) => m.label)).toEqual(["Simple cap", "Force limited"]);
    expect(renderToStaticMarkup(<ResponseModel id="B1" draft={{}} base={{}} accel={7} mass={54} grip={1} speed={4} surface={1} units="metric" set={none} />)).toContain(
      'aria-label="Response model"',
    );
    expect(page).toContain("accelerates at the Acceleration setting whatever the robot weighs");
    expect(page).not.toContain("Peak force");
    expect(page).not.toContain("Braking");
  });
  test("a fresh migration states the prefill, its standstill acceleration and time to top speed", () => {
    const page = model({ ...readDraft(robot), drivetrain: toForceModel(7, 54).drivetrain });
    expect(page).toContain("accelerates at drive force ÷ weight, up to traction · weight changes acceleration");
    expect(page).toContain("Peak force is prefilled as acceleration × weight: 7 m/s² × 54 kg = 378 N, which reproduces today's standstill acceleration setting");
    expect(page).toContain("From now on a weight change changes acceleration");
    expect(page).toContain("standstill acceleration 7 m/s²");
    expect(page).toContain("top speed in 0.57 s on open floor");
    for (const row of ["Free speed", "Braking", "Yaw acceleration", "Response delay", "Turn response delay"]) expect(page, row).toContain(row);
    // Unset optional rows say what the engine does without them.
    expect(page).toContain("Constant force at any speed");
    expect(page).toContain("12 rad/s², as the simple model");
    expect(page).toContain("No delay");
  });
  test("a peak force held up to its 10 N floor says acceleration rises, not falls", () => {
    const page = text(<ResponseModel id="B1" draft={{ drivetrain: toForceModel(0.5, 10).drivetrain }} base={{}} accel={0.5} mass={10} grip={1} speed={4} surface={1} units="metric" set={none} />);
    expect(page).toContain("0.50 m/s² × 10 kg = 5 N, held to the 10 N limit, so standstill acceleration becomes 1 m/s² instead of today's 0.50 m/s².");
    expect(page).not.toContain("lower than before");
  });
  test("traction, including the season's surface grip, caps the standstill acceleration it reports", () => {
    const page = model({ ...readDraft(robot), drivetrain: { max_force: 1000 } }, readDraft(robot), 0.5);
    expect(page).toContain("standstill acceleration 4.9 m/s², the lower of force ÷ weight (18.5 m/s²) and traction × 9.81 (4.9 m/s²)");
  });
  test("set delays are shown in seconds with their ticks", () => {
    const page = model({ ...readDraft(robot), drivetrain: { max_force: 378, response_ticks: 4 } });
    expect(page).toContain("drive commands act 0.04 s late (4 ticks)");
  });
  test("a fitted curve is shown read-only with its reference mass and where it came from", () => {
    const fitted: Draft = { ...readDraft(robot), drivetrain: { max_force: 378, accel_curve: [[0, 6], [2, 4], [4, 1]], reference_mass: 50 } };
    const html = renderToStaticMarkup(
      <ResponseModel id="B1" draft={fitted} base={fitted} accel={7} mass={54} grip={1} speed={4} surface={1} units="metric" set={none} />,
    );
    expect(html).toContain('<table class="curve m">');
    // No input edits the curve.
    expect(html.match(/<table[\s\S]*<\/table>/)![0]).not.toContain("<input");
    const page = text(<ResponseModel id="B1" draft={fitted} base={fitted} accel={7} mass={54} grip={1} speed={4} surface={1} units="metric" set={none} />);
    expect(page).toContain("Fitted acceleration from a calibration profile");
    expect(page).toContain("reference mass of 50 kg");
    expect(page).toContain("cannot be edited by hand");
    expect(page).not.toContain("Peak force");
  });
});

group("reliability groups", () => {
  const groupOf = (area: Parameters<typeof ReliabilityGroup>[0]["area"], draft: Draft, placing = true) =>
    text(<ReliabilityGroup area={area} placing={placing} draft={draft} base={readDraft(robot)} units="metric" set={none} />);
  test("collapsed by default, counting what is set", () => {
    const html = renderToStaticMarkup(<ReliabilityGroup area="intake" placing draft={readDraft(robot)} base={readDraft(robot)} units="metric" set={none} />);
    expect(html).toMatch(/^<details class="fidelity"/);
    expect(html).not.toContain(" open");
    expect(groupOf("intake", readDraft(robot))).toContain("Reliability and variability none set");
    expect(groupOf("intake", setField(readDraft(robot), "reliability", "intake_success", 0.9))).toContain("Reliability and variability 1 set");
  });
  test("each tab lists only its own rows", () => {
    const rows: Record<string, string[]> = {
      intake: ["Pickup success", "Retry delay"],
      storage: ["Extra handoff time", "Recovery time"],
      shooter: ["Spin-up time", "Jam chance", "Jam duration", "Exit speed scatter", "Direction scatter"],
      arm: ["Placement success", "Extra arm time"],
      endgame: ["Climb success"],
    };
    const all = Object.values(rows).flat();
    for (const [area, mine] of Object.entries(rows)) {
      const page = groupOf(area as "intake", readDraft(robot));
      for (const r of mine) expect(page, `${area} has ${r}`).toContain(r);
      for (const r of all.filter((x) => !mine.includes(x))) expect(page, `${area} lacks ${r}`).not.toContain(r);
    }
    // The drive and driver tabs have no group.
    expect(renderToStaticMarkup(<ReliabilityGroup area="drive" placing draft={{}} base={{}} units="metric" set={none} />)).toBe("");
    // A climb-only season carries the extra arm time on the Endgame tab.
    expect(groupOf("endgame", readDraft(robot), false)).toContain("Extra arm time");
  });
  test("set values say what they mean; recovery time is pointed to from the other tabs", () => {
    let d = setField(readDraft(robot), "reliability", "intake_success", 0.9);
    d = setField(d, "reliability", "recovery_ticks", 50);
    const page = groupOf("intake", d);
    expect(page).toContain("90% of pickup attempts take a piece that is inside the intake");
    expect(page).toContain("Recovery after a failure: 0.50 s, set once on the Storage tab");
    expect(page).toContain("it never edits the score");
  });
  test("a variation states its kind, its named numbers in seconds and its nominal value", () => {
    const d = setField(readDraft(robot), "reliability", "jam_ticks", { Uniform: { min: 50, max: 150 } });
    const page = groupOf("shooter", d);
    expect(page).toContain("Jam duration");
    expect(page).toContain("min");
    expect(page).toContain("max");
    expect(page).toContain("nominal 1.00 s · any time from 0.50 s to 1.50 s, equally likely · stored in 0.01 s ticks");
    const html = renderToStaticMarkup(<ReliabilityGroup area="shooter" placing draft={d} base={readDraft(robot)} units="metric" set={none} />);
    expect(html).toContain('value="0.5"');
    expect(html).toContain('value="1.5"');
  });
  test("an impossible variation is refused in place with the reason", () => {
    const d = setField(readDraft(robot), "reliability", "transfer_delay", { Uniform: { min: 51, max: 50 } });
    expect(groupOf("storage", d)).toContain("Extra handoff time: the minimum (0.51 s) is above the maximum (0.50 s).");
  });
});

group("driver tab", () => {
  const panel = (draft: Draft) => text(<DriverPanel id="B1" draft={draft} base={readDraft(robot)} speed={4} units="metric" set={none} />);
  test("says it changes how the bot drives, never the score, and explains the role", () => {
    const page = panel(readDraft(robot));
    expect(page).toContain("These settings change how the bot drives and decides. They never change the score directly.");
    expect(page).toContain("Bot controlled in matches");
    expect(page).toContain("collects and scores for the whole match and never defends");
    expect(page).toContain("drives at up to 92% of top speed, 3.7 m/s");
    expect(page).toContain("decides every 0.10 s (10 ticks)");
    expect(page).toContain("the bot acts on every decision exactly as its policy says");
    expect(profileChoices(readDraft(robot))).toEqual({
      value: "none",
      options: [{ value: "none", label: "No driver profile (nominal)" }, ...presetFile.presets.map((p) => ({ value: p.id, label: p.label }))],
    });
    expect(page).toContain(`Presets are ${presetFile.provenance.toLowerCase()}. ${presetFile.note}`);
  });
  test("match pacing shows what comparisons run: on unless the robot switched it off", () => {
    const unset = panel(readDraft(robot));
    expect(unset).toContain("Paces the match");
    expect(unset).toContain("fills its hopper before shooting");
    expect(unset).toContain("never set for this robot: comparisons pace it anyway");
    const on = panel(setField(readDraft(robot), "driver", "pacing", true));
    expect(on).toContain("fills its hopper before shooting");
    expect(on).not.toContain("never set for this robot");
    const off = panel(setField(readDraft(robot), "driver", "pacing", false));
    expect(off).toContain("shoots each piece as it picks it up");
    expect(off).not.toContain("fills its hopper before shooting");
  });
  test("each role says what the engine does with it", () => {
    for (const [role, says] of [
      ["Hybrid", "shadows an opponent whenever it is not"],
      ["Defender", "shadows the opponent nearest its own end"],
    ] as const)
      expect(panel({ bot: { ...robot.bot!, role } }), role).toContain(says);
  });
  test("without a bot policy the driver profile is refused with the reason", () => {
    const page = panel(setBot(readDraft(robot), false));
    expect(page).toContain("without a policy the built-in autopilot still drives it");
    expect(page).toContain("a driver profile needs a bot policy: the engine rejects one on a robot without it");
    expect(page).not.toContain("Speed scale");
    expect(page).not.toContain("Aim error");
    const html = renderToStaticMarkup(<DriverPanel id="B1" draft={{}} base={{}} speed={4} units="metric" set={none} />);
    expect(html).toMatch(/aria-label="Driver profile"[^>]*disabled=""|disabled=""[^>]*aria-label="Driver profile"/);
  });
  test("a preset shows its uncalibrated label and every driver row", () => {
    for (const p of presetFile.presets) {
      const d = withPreset(readDraft(robot), p.id),
        page = panel(d);
      expect(profileChoices(d).value, p.id).toBe(p.id);
      expect(profileChoices(d).options.find((o) => o.value === p.id)!.label, p.id).toBe(p.label);
      expect(p.label, p.id).toContain("(uncalibrated)");
      expect(page, p.id).toContain(p.summary);
      for (const row of ["Reaction jitter", "Throttle variation", "Aim error", "Dwell before acting", "Execution", "Commitment", "Gives up after", "Hesitation", "Traffic awareness", "Risk"])
        expect(page, `${p.id} ${row}`).toContain(row);
      expect(page, p.id).not.toContain("edited");
    }
  });
  test("a profile that matches no preset is offered under its own label", () => {
    const d: Draft = { bot: robot.bot!, driver: { label: "Scouted", risk: 0.4 } };
    expect(profileChoices(d).value).toBe("custom");
    expect(profileChoices(d).options.at(-1)).toEqual({ value: "custom", label: "Scouted" });
    expect(panel(d)).toContain("values set by hand or by an imported season");
  });
  test("an edited preset keeps its label and is marked edited", () => {
    const d = setField(withPreset(readDraft(robot), "elite"), "driver", "risk", 0.9);
    const page = panel(d);
    expect(profileChoices(d).options.find((o) => o.value === "elite")!.label).toBe("Elite (uncalibrated) · edited");
    expect(d.driver!.label).toBe("Elite (uncalibrated) · edited");
    expect(page).toContain("was not set · 0.90 of 1");
    expect(page).toContain("edited: the values below no longer match the preset");
  });
});

group("provenance in the bumper band", () => {
  const band = (r: Pick<Robot, "reliability" | "driver" | "calibration">) => text(<Provenance robot={r} calibration={r.calibration} />);
  test("nominal and uncalibrated builder values for a plain robot", () => {
    expect(band(robot)).toBe(" NOMINAL UNCALIBRATED · BUILDER VALUES ");
  });
  test("uncertain with what is on, and the stored calibration status with its counts", () => {
    const page = band({
      reliability: { intake_success: 0.9 },
      driver: { risk: 0.5 },
      calibration: { id: "synthetic", hash: "a".repeat(64), fingerprint: "b".repeat(64), status: "Estimated", measured: 0, fitted: 0, estimated: 3, defaults: 1, synthetic: true },
    });
    expect(page).toContain("UNCERTAIN · MECHANISM RELIABILITY, DRIVER PROFILE");
    expect(page).toContain("ESTIMATED · 0 MEASURED, 0 FITTED, 3 ESTIMATED, 1 DEFAULT · SYNTHETIC");
    expect(page).not.toContain("CALIBRATED ·");
  });
});

group("the builder with the fidelity controls", () => {
  // A synthetic season with a placement station, so all six system tabs and the Driver tab show.
  const season = {
    id: "synthetic-place",
    field: [16.5, 8],
    robots: [robot],
    targets: [{ id: "hub", side: 0, center: [8, 4, 1.83], radius: 0.6, points: 1 }],
    stations: [{ id: "peg", kind: "Place", side: 0, center: [3, 2, 0.69], points: 5, phases: ["teleop"] }],
  } as unknown as Season;
  const page = (r: Robot) =>
    text(<Builder season={{ ...season, robots: [r] }} slot={0} select={none} locked={false} units="metric" setUnits={none} apply={none} dirty={none} />);
  test("an untouched legacy robot shows the Driver tab, the response model and nominal provenance, with nothing pending", () => {
    const html = renderToStaticMarkup(<Builder season={season} slot={0} select={none} locked={false} units="metric" setUnits={none} apply={none} dirty={none} />);
    expect(html).toContain('class="steps four"');
    expect(html.match(/role="tab"/g)).toHaveLength(8);
    const p = page(robot);
    expect(p).toContain("Driver Scorer bot");
    expect(p).toContain("Response model");
    expect(p).toContain("NOMINAL");
    expect(p).toContain("UNCALIBRATED · BUILDER VALUES");
    expect(p).not.toContain("CHANGE");
  });
  test("a force-limited robot shows its peak force and switches the Acceleration row off with the reason", () => {
    const html = renderToStaticMarkup(
      <Builder season={{ ...season, robots: [{ ...robot, drivetrain: { max_force: 378 } }] }} slot={0} select={none} locked={false} units="metric" setUnits={none} apply={none} dirty={none} />,
    );
    expect(html).toMatch(/aria-label="Acceleration"[^>]*disabled=""/);
    const p = page({ ...robot, drivetrain: { max_force: 378 } });
    expect(p).toContain("Peak force");
    expect(p).toContain("not used: the force-limited model takes acceleration from peak force and weight");
  });
  test("an uncertain robot says so in the band and the Driver tab names its profile", () => {
    const r = { ...robot, ...{ reliability: { climb_success: 0.8 }, driver: withPreset(readDraft(robot), "experienced").driver } };
    const p = page(r);
    expect(p).toContain("UNCERTAIN · MECHANISM RELIABILITY, DRIVER PROFILE");
    expect(p).toContain("Driver Experienced (uncalibrated)");
  });
});
