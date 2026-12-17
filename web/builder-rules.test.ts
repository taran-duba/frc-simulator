import { describe as group, expect, test } from "vitest";
import { settle } from "./Fields";
import { fit, guess, partById } from "./library";
import { build, fitWidth, fromSpec, intakeEdge, latching, presets, review, toSpec } from "./robots";
import { bps, mountParams, params, shooterParams, standoff, type Context } from "./units";
import type { Robot } from "./types";

// Synthetic robots for these tests. They are not taken from any official season.
const robot: Robot = {
  id: "B1",
  side: 0,
  profile: {
    drive: "Swerve", size: [0.75, 0.72, 0.45], mass: 52, speed: 3.5, accel: 6, yaw_rate: 5, grip: 1,
    capacity: 12, pickup_ticks: 15, intake: 0.28, outlet: [0.25, 0, 0.37], launch: 6.4, elevation: 0.85, fire_ticks: 25,
  },
  equipment: {
    intake: true, shooter: true, place: false, climb: false, intake_edge: "Front",
    transfer_ticks: 0, elevation_spread: 0,
  },
  route: [],
  start: [1, 1, 0],
  preload: 8,
};
const ctx: Context = { units: "metric", field: 16.5, targetZ: 1.83, outletZ: 0.225 + 0.37, outletX: 0.25, centerZ: 0.225, yawAccel: 12, botScale: 1 };
const row = (id: string) => [...shooterParams, ...Object.values(params).flat(), ...mountParams].find((p) => p.id === id)!;

group("number boxes (BLD-02)", () => {
  test("a box nobody typed in writes nothing on blur", () => {
    // 4 m/s shows as "13.1" ft/s; writing that text back would store 3.99288 m/s.
    expect(settle(false, "13.1", 1.6, 23)).toBeNull();
    // A stored value outside the box's limits is not pulled inside them either.
    expect(settle(false, "30", 1.6, 23)).toBeNull();
  });
  test("an edited box writes the typed number held inside the limits", () => {
    expect(settle(true, "12", 1.6, 23)).toEqual({ write: 12 });
    expect(settle(true, "99", 1.6, 23)).toEqual({ write: 23 });
    expect(settle(true, "0", 1.6, 23)).toEqual({ write: 1.6 });
    expect(settle(true, "", 1.6, 23)).toBe("restore");
    expect(settle(true, "abc", 1.6, 23)).toBe("restore");
  });
});

group("builder rows share the parameter conversions", () => {
  test("shot rate row is the total across lanes and writes whole ticks", () => {
    const wide = fit(toSpec(robot), partById("wide-drum-multilane")!);
    expect(wide).toMatchObject({ lanes: 3, fire_ticks: 12 });
    expect(row("rate").get(wide)).toBe(25);
    expect(bps(wide)).toBe(25);
    expect(row("rate").set(wide, 75)).toMatchObject({ lanes: 3, fire_ticks: 4 });
    // Widening keeps the total rate.
    expect(row("lanes").set(toSpec(robot), 3)).toMatchObject({ lanes: 3, fire_ticks: 75 });
  });
  test("intake rate row uses the smallest adequate batch (BLD-01)", () => {
    const s = toSpec(robot);
    // The old rule set 7 at a time every 2 s here.
    expect(row("pickup").set(s, 3.5)).toMatchObject({ pickup_batch: 1, pickup_ticks: 29 });
    expect(row("pickup").set(s, 30)).toMatchObject({ pickup_batch: 3, pickup_ticks: 10 });
    expect(row("pickup").get({ ...s, pickup_batch: 3, pickup_ticks: 10 })).toBe(30);
    expect(row("pickup").explain({ ...s, pickup_batch: 3, pickup_ticks: 10 }, ctx)).toBe(
      "3 at a time every 0.10 s · pieces met one at a time come in at 10/s",
    );
  });
  test("durations are edited in seconds and stored as whole ticks", () => {
    const s = toSpec(robot);
    expect(row("transfer_ticks").set(s, 0.357).transfer_ticks).toBe(36);
    expect(row("transfer_ticks").get({ ...s, transfer_ticks: 36 })).toBeCloseTo(0.36, 9);
    expect(row("arm_ticks").set(s, 1.5).arm_ticks).toBe(150);
  });
  test("every slider and number bound sits inside what the engine accepts", () => {
    const s = toSpec(robot);
    for (const p of [...shooterParams, ...Object.values(params).flat(), ...mountParams])
      for (const v of [p.min, p.max]) {
        const out = fromSpec({ ...robot, preload: 0 }, { ...p.set(s, v), arm: true, climb: true });
        const q = out.profile as unknown as Record<string, number>;
        expect(q.speed >= 0.1 && q.speed <= 12 && q.accel >= 0.1 && q.accel <= 30 && q.yaw_rate >= 0.1 && q.yaw_rate <= 20, p.id).toBe(true);
        expect(q.grip >= 0.1 && q.grip <= 3 && q.mass >= 1 && q.mass <= 200 && q.capacity >= 1 && q.capacity <= 200, p.id).toBe(true);
        expect(Number.isInteger(q.fire_ticks) && q.fire_ticks >= 1 && q.fire_ticks <= 6000, p.id).toBe(true);
        expect(Number.isInteger(q.pickup_ticks) && q.pickup_ticks >= 1 && q.pickup_ticks <= 6000, p.id).toBe(true);
        expect(q.launch >= 0.1 && q.launch <= 30 && q.elevation >= 0 && q.elevation <= 1.571, p.id).toBe(true);
        expect(out.equipment!.transfer_ticks <= 6000 && out.equipment!.elevation_spread <= 0.25, p.id).toBe(true);
        expect(out.arm!.ticks >= 1 && out.arm!.reach >= 0.1 && out.arm!.reach <= 3 && out.arm!.height <= 4 && out.arm!.lift <= 3, p.id).toBe(true);
      }
  });
});

group("what the rows say matches the engine", () => {
  test("bot stand-off uses the outlet height above the carpet and the fixed hood angle (BLD-05)", () => {
    const s = { ...toSpec(robot), rps: 80, wheel_d: 0.1016, transfer: 0.5, elevation: 1.0 };
    const at = standoff(s, ctx)!;
    // v = 12.77 m/s at 1.0 rad: far past 2.6 m, so the bot stands off at outlet x + 2.6.
    expect(at.range).toBeCloseTo(0.25 + 2.6, 9);
    expect(at.reach).toBeGreaterThan(at.range);
    expect(row("rps").explain(s, ctx)).toMatch(/bots shoot from 2\.9 m out \(full speed carries/);
    // A flat hood cannot lift the shot to the goal: the engine's disc is negative and bots never fire.
    const flat = { ...s, elevation: 0.3 };
    expect(standoff(flat, ctx)).toBeNull();
    expect(row("rps").explain(flat, ctx)).toContain("so bots do not shoot");
    expect(row("elevation").explain(flat, ctx)).toContain("below the goal, so bots do not shoot");
    // A turret bot solves its own angle, so the fixed-hood stand-off does not apply to it.
    expect(row("rps").explain({ ...flat, shoot_on_move: true }, ctx)).toContain("turret bots pick their own angle");
    // No goal on this side: nothing is claimed.
    expect(row("rps").explain(s, { ...ctx, targetZ: null })).not.toContain("bots");
  });
  test("turn time states the yaw acceleration limit (BLD-06)", () => {
    const s = toSpec(robot);
    expect(row("yaw_rate").explain(s, ctx)).toBe("half turn from rest in 0.84 s");
    // The old text said 0.16 s at the slider maximum; the engine cannot do better than 0.72 s.
    expect(row("yaw_rate").explain({ ...s, yaw_rate: 20 }, ctx)).toBe(
      "half turn from rest in 0.72 s · the sim spins up at 12 rad/s², so rates above 498 deg/s do not shorten it",
    );
  });
  test("top speed row states the bot's speed scale", () => {
    const s = toSpec(robot);
    expect(row("speed").explain(s, ctx)).not.toContain("bot");
    expect(row("speed").explain(s, { ...ctx, botScale: 0.92 })).toContain("its bot drives at 92% of this, 3.2 m/s");
  });
  test("spread distance follows the unit system", () => {
    const s = { ...toSpec(robot), elevation_spread: 0.05 };
    expect(row("elevation_spread").explain(s, ctx)).toContain("at 4.6 m");
    expect(row("elevation_spread").explain(s, { ...ctx, units: "imperial" })).toContain("at 15 ft");
  });
  test("emptying time uses the engine's lane schedule", () => {
    // 12 pieces, 25 ticks, one lane: the last leaves 11 × 25 ticks after the first.
    expect(row("capacity").explain(toSpec(robot), ctx)).toBe("empties in 2.8 s");
  });
});

group("apply (fromSpec and review)", () => {
  test("an unchanged robot applies cleanly and keeps fields the builder does not edit", () => {
    const r: Robot = { ...robot, equipment: { ...robot.equipment!, spinup_ticks: 40 }, drivetrain: { max_force: 400 }, reliability: { jam_chance: 0.01 } };
    const back = fromSpec(r, toSpec(r));
    expect(back.equipment).toMatchObject({ spinup_ticks: 40, intake: true, shooter: true });
    expect(back.profile).toMatchObject({ ...r.profile, launch: expect.closeTo(6.4, 5) });
    expect({ ...r, ...back }).toMatchObject({ drivetrain: { max_force: 400 }, reliability: { jam_chance: 0.01 } });
    expect(review(r, toSpec(r), "metric")).toEqual({ blocks: [], notices: [] });
  });
  test("dual intake wider than the chassis is held to the chassis edge with a notice (BLD-03)", () => {
    const s = fit(toSpec(robot), partById("dual-intake")!);
    expect(s.intake_width).toBe(0.762);
    expect(intakeEdge(robot.profile.size, "Front")).toBe(0.72);
    expect(intakeEdge(robot.profile.size, "Left")).toBe(0.75);
    expect(fromSpec(robot, s).equipment!.intake_width).toBe(0.72);
    expect(review(robot, s, "imperial").notices).toEqual([
      "The intake is 30 in wide but the front edge of this chassis is 28.3 in. Apply uses 28.3 in.",
    ]);
    // A width that fits, and a full-width intake, are left alone.
    expect(fitWidth({ ...s, intake_width: 0.5 }, robot.profile.size).intake_width).toBe(0.5);
    expect(fitWidth({ ...s, intake_width: null }, robot.profile.size).intake_width).toBeNull();
    // The two presets that use the part now produce a width the engine accepts.
    for (const p of presets.filter((x) => x.parts.intake === "dual-intake"))
      expect(fromSpec(robot, build(toSpec(robot), p.parts)).equipment!.intake_width, p.id).toBeLessThanOrEqual(0.72);
  });
  test("lowering capacity below the preload is announced (CAP-01)", () => {
    const s = fit(toSpec(robot), partById("single-piece-holder")!);
    expect(fromSpec(robot, s).preload).toBe(1);
    expect(review(robot, s, "metric").notices).toEqual([
      "Apply lowers B1's preload from 8 to 1 to fit the new capacity. Raising capacity later does not bring it back.",
    ]);
    expect(review(robot, { ...toSpec(robot), capacity: 8 }, "metric").notices).toEqual([]);
  });
  test("an explicit auto_aim false survives Apply, and losing the shooter still switches it off (BLD-08)", () => {
    const off: Robot = { ...robot, auto_aim: false };
    expect(fromSpec(off, { ...toSpec(off), mass: 60 }).auto_aim).toBe(false);
    expect(review(off, toSpec(off), "metric").notices).toEqual(["Auto aim is switched off for B1 in this season, and Apply keeps it off."]);
    const on: Robot = { ...robot, auto_aim: true };
    expect(fromSpec(on, toSpec(on)).auto_aim).toBe(true);
    const none = fit(toSpec(on), partById("no-shooter")!);
    expect(fromSpec(on, none).auto_aim).toBe(false);
    expect(review(on, none, "metric").notices).toEqual(["Apply switches auto aim off for B1 because the build has no shooter."]);
  });
  test("a shooter fitted again after one was removed gets auto aim back", () => {
    // Removing the shooter writes auto_aim false, because the engine forbids auto aim without one.
    const on: Robot = { ...robot, auto_aim: true };
    const removed: Robot = { ...on, ...fromSpec(on, fit(toSpec(on), partById("no-shooter")!)) };
    expect(removed).toMatchObject({ auto_aim: false, equipment: { shooter: false } });
    // That false is not the user's choice, so it must not outlive the missing shooter.
    const again = fit(toSpec(removed), partById("single-flywheel-adjustable-hood")!);
    expect(fromSpec(removed, again).auto_aim).toBe(true);
    expect(review(removed, again, "metric").notices).toEqual(["Apply switches auto aim on for B1, the default for a robot with a shooter."]);
    // While the robot stays without a shooter nothing is announced and it stays off.
    expect(fromSpec(removed, { ...toSpec(removed), mass: 60 }).auto_aim).toBe(false);
    expect(review(removed, { ...toSpec(removed), mass: 60 }, "metric").notices).toEqual([]);
  });
  test("a route the new build would break blocks Apply and names the waypoint (BLD-07)", () => {
    const routed: Robot = {
      ...robot,
      route: [
        { x: 2, y: 2, heading: 0, speed: 1.5, wait: 0, action: "Intake" },
        { x: 3, y: 2, heading: 0, speed: 3, wait: 0, action: "Fire" },
      ],
    };
    expect(review(routed, toSpec(routed), "metric").blocks).toEqual([]);
    expect(review(routed, { ...toSpec(routed), speed: 2 }, "metric").blocks).toEqual([
      "Waypoint 2 of B1's route drives at 3 m/s, above the new top speed of 2 m/s. Slow that waypoint in Auto path or keep top speed at or above it.",
    ]);
    expect(review(routed, fit(toSpec(routed), partById("no-shooter")!), "metric").blocks).toEqual([
      "Waypoint 2 of B1's route uses Fire, which needs a shooter. Change that waypoint in Auto path or keep the mechanism.",
    ]);
    expect(review(routed, fit(toSpec(routed), partById("no-intake")!), "metric").blocks[0]).toContain("Waypoint 1 of B1's route uses Intake, which needs an intake");
    const climbing: Robot = { ...routed, arm: { reach: 0.6, height: 1, lift: 0.4, ticks: 150 }, route: [{ x: 2, y: 2, heading: 0, speed: 1, wait: 0, action: "Climb" }] };
    expect(review(climbing, fit(toSpec(climbing), partById("no-climb")!), "metric").blocks[0]).toContain("uses Climb, which needs a climber");
  });
});

group("library matching and fitting", () => {
  test("a climber fitted to a robot that already has an arm keeps the arm's geometry (BLD-04)", () => {
    const armed: Robot = { ...robot, equipment: { ...robot.equipment!, place: true, climb: true }, arm: { reach: 0.9, height: 1.4, lift: 0.4, ticks: 180 } };
    // Removing the placement arm from a climbing robot used to replace its climbing geometry with 0.35 / 0.5 / 250.
    const s = fit(toSpec(armed), partById("no-arm")!);
    expect(s).toMatchObject({ arm: true, place: false, climb: true, arm_reach: 0.9, arm_height: 1.4, arm_ticks: 180 });
    // Swapping the climber on a robot with an arm leaves the arm alone.
    expect(fit(s, partById("traversal-rung-climber")!)).toMatchObject({ arm_reach: 0.9, arm_height: 1.4, arm_ticks: 180, lift: 1.524 });
    // A robot with no arm at all still gets the short mount, which the Endgame tab now lets the user change.
    expect(fit(toSpec(robot), partById("traversal-rung-climber")!)).toMatchObject({ arm: true, arm_reach: 0.35, arm_height: 0.5, arm_ticks: 250 });
    expect(mountParams.map((p) => p.id)).toEqual(["arm_reach", "arm_height", "arm_ticks"]);
  });
  test("the Endgame tab says which structures the mount can latch (BLD-04)", () => {
    // Synthetic rungs at three heights; the robot's middle rides 0.225 m up and bots stop 0.515 m out.
    const rungs = [0.69, 1.14, 1.6].map((z, i) => ({ id: "rung" + (i + 1), kind: "Climb", side: 0, center: [3, 2, z], lift: 0.1 + i * 0.4 }));
    const climber = fit(toSpec(robot), partById("traversal-rung-climber")!),
      short = { ...climber, stroke: null };
    const report = latching(robot, short, [...rungs, { id: "theirs", kind: "Climb", side: 1, center: [9, 2, 0.69], lift: 0.1 }, { id: "peg", kind: "Place", side: 0, center: [1, 1, 1] }], "metric");
    expect(report.map((t) => t.id)).toEqual(["rung1", "rung2", "rung3"]);
    expect(report[0].lacks).toEqual(["bots stop 51.5 cm from it and the hook reach is 35 cm"]);
    expect(report[1].lacks[0]).toBe("its bar is 91.5 cm from the robot's middle and the hook height is 50 cm");
    const long = { ...short, arm_reach: 0.6, arm_height: 1.4, lift: 0.5 };
    expect(latching(robot, long, rungs, "metric").map((t) => t.lacks)).toEqual([[], [], ["it asks for a 90 cm lift and this climber gives 50 cm"]]);
    // Going rung by rung, the same low hook cannot even start; a taller one spans 0.46 m gaps with a 0.5 m pull.
    expect(latching(robot, { ...climber, arm_height: 0.4, arm_reach: 0.6 }, rungs, "metric")[2].lacks[0]).toContain("the lowest bar is");
    expect(latching(robot, { ...climber, arm_height: 0.5, arm_reach: 0.6, height: 0.45 }, rungs.map((t, i) => ({ ...t, lift: 0.2 + i * 0.46 })), "metric").map((t) => t.lacks)).toEqual([[], [], []]);
    expect(latching(robot, { ...climber, arm_height: 0.5, arm_reach: 0.6, stroke: 0.4 }, rungs, "metric")[2].lacks[0]).toContain("one pull is");
  });
  test("a turret robot is recognised as the turret, not the identical fixed-hood part (LIB-02)", () => {
    const turret = fit(toSpec(robot), partById("turreted-shooter")!);
    expect(guess(turret, "shooter")?.id).toBe("turreted-shooter");
    expect(guess(fit(toSpec(robot), partById("single-flywheel-adjustable-hood")!), "shooter")?.id).toBe("single-flywheel-adjustable-hood");
  });
  test("a multi-lane robot is not named after a single-lane part (LIB-02)", () => {
    const wide = fit(toSpec(robot), partById("wide-drum-multilane")!);
    expect(guess(wide, "shooter")?.id).toBe("wide-drum-multilane");
    expect(guess({ ...fit(toSpec(robot), partById("single-flywheel-adjustable-hood")!), lanes: 4 }, "shooter")?.id).not.toBe("single-flywheel-adjustable-hood");
  });
  test("two researched parts with the same settings keep the earlier one, whatever their glyph", () => {
    // The traversal rung climber and the pyramid ladder climber both set a 1.524 m lift, and the
    // ladder climber carries the "none" glyph. Only the plain "No endgame" choice may win a tie.
    const [rung, ladder] = [partById("traversal-rung-climber")!, partById("pyramid-ladder-climber")!];
    expect(ladder.set).toEqual(rung.set);
    expect(ladder.glyph).toBe("none");
    expect(guess(fit(toSpec(robot), rung), "endgame")?.id).toBe("traversal-rung-climber");
    // Every preset's sourced parts are still recognised from the settings alone, or as an identical twin listed earlier.
    for (const p of presets) {
      const found = guess(build(toSpec(robot), p.parts), "endgame");
      expect(found && JSON.stringify(found.set), p.id).toBe(JSON.stringify(partById(p.parts.endgame!)!.set));
    }
  });
  test("a robot with no endgame is named None, not the balance platform (LIB-02)", () => {
    expect(guess(toSpec(robot), "endgame")?.id).toBe("no-climb");
    expect(guess(fit(toSpec(robot), partById("no-shooter")!), "shooter")?.id).toBe("no-shooter");
  });
});
