import { renderToStaticMarkup } from "react-dom/server";
import { expect, test } from "vitest";
import { BatterySwitch, PowerControls } from "./Battery";
import { controllerLimits } from "./driving";
import { DriverOverlay, DriveSigns, DriveStrip } from "./DriveHud";
import { SummaryView } from "./RunSummary";
import type { Frame, Power, RunReport, Season } from "./types";
import arena from "../seasons/arena.json";
import sorting from "../seasons/sorting.json";

const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/\s+/g, " ");
const power: Power = {
  battery: { charge: "Used" },
  drive: { motor: "neo", count: 4, ratio: 6.12, wheel_diameter: 0.1016, stator_limit: 80 },
  intake: { motor: "neo-550", count: 1, load: 20 },
  guessed: ["battery", "intake"],
};
function frame(s: Season, view: Partial<NonNullable<Frame["view"]>>, body: object = {}): Frame {
  return {
    running: true,
    view: { phase: "Auto", held: 1, capacity: 4, counts: [{ kind: 0, scored: 3 }], cycles: 0, sensors: [], ...view },
    snap: { tick: 500, score: [7, 9], done: false, robots: s.robots.map(() => ({ pose: { vel: [3, 4, 0] }, ...body })) },
  } as unknown as Frame;
}
const common = { human: 0, units: "metric" as const, device: "Keyboard", lost: null };

test("the strip names the season's own pieces and leaves out what is not there", () => {
  const s = sorting as unknown as Season;
  const bare = text(renderToStaticMarkup(<DriveStrip {...common} s={s} frame={frame(s, { counts: [{ kind: 1, scored: 3 }] })} full />));
  expect(bare).toContain("Pearl scored 3");
  expect(bare).toContain("Speed 5 m/s");
  // No battery model, no goal, no shooter, no sensors: no entry for them either.
  for (const absent of ["Battery", "Current", "Aim", "Sensors", "Goal"]) expect(bare).not.toContain(absent);
  const on = { power: { volts: 7.1, lowest: 6.9, amps: 210, brownout: false, brownouts: 0, charge: 1, limited: true, slipping: false } };
  const a = arena as unknown as Season;
  const f = frame(a, { goal: { open: false, changes_in: 1800 }, aim: { state: "Lined up", in_range: true }, sensors: [{ label: "Piece loaded", on: true }, { label: "Piece at intake", on: false }] }, on);
  const full = text(renderToStaticMarkup(<DriveStrip {...common} s={a} frame={f} full />));
  expect(full).toContain("Ball scored 3");
  expect(full).toContain("Battery 7.1 V lowest 6.9 V");
  expect(full).toContain("Current 210 A");
  expect(full).toContain("at current limit");
  expect(full).toContain("Sensors triggered Piece loaded Driving with");
  expect(text(renderToStaticMarkup(<DriveStrip {...common} s={a} frame={f} full={false} />))).toContain("Goal Closed opens in 18 s");
  const over = text(renderToStaticMarkup(<DriverOverlay {...common} s={a} frame={f} camera="top" setCamera={() => {}} toggle={() => {}} reset={() => {}} leave={() => {}} />));
  expect(over).toContain("Auto · Goal closed, opens in 18 s");
});

test("a brownout and lost controls are said in words", () => {
  const s = arena as unknown as Season;
  const f = frame(s, {}, { power: { volts: 6, lowest: 6.1, brownout: true } });
  const signs = text(renderToStaticMarkup(<DriveSigns human={0} frame={f} lost="Gamepad disconnected." />));
  expect(signs).toContain("Brownout Motors cut out. The battery fell to 6.1 V");
  expect(signs).toContain("Gamepad disconnected.");
});

test("the battery switch and the builder say what is a guess", () => {
  const r = { ...(arena as unknown as Season).robots[0], power };
  expect(text(renderToStaticMarkup(<BatterySwitch r={r} locked={false} set={() => {}} />))).toContain("Typical values, not measured on this robot: battery and intake motors.");
  const off = renderToStaticMarkup(<BatterySwitch r={{ ...r, power: { ...power, off: true } }} locked={false} set={() => {}} />);
  expect(off).toContain('aria-checked="false"');
  expect(text(off)).not.toContain("Fresh");
  const rows = renderToStaticMarkup(<PowerControls power={power} was={power} speed={9} units="metric" set={() => {}} />);
  expect(text(rows)).toContain("so the robot never reaches it");
  // A limit that is not set reads as one that can be added, never as a number.
  expect(text(rows)).toContain("Limit supply current");
  expect(rows).not.toContain('aria-label="shooter motor"');
  const cad = { ...r, power: { ...power, guessed: ["battery", "limits"] } };
  expect(text(renderToStaticMarkup(<BatterySwitch r={cad} locked={false} set={() => {}} />))).toContain("drive current limits");
});

test("code without current limits still gets the motor controller's own", () => {
  expect(controllerLimits("kraken-x60-foc")).toEqual({ stator_limit: 120, supply_limit: 70, sustained_limit: 40 });
  expect(controllerLimits("neo-vortex")).toEqual({ stator_limit: 80, supply_limit: undefined, sustained_limit: undefined });
  expect(controllerLimits("cim").stator_limit).toBeUndefined();
  const rows = (p: Power) => text(renderToStaticMarkup(<PowerControls power={p} was={p} speed={4} units="metric" set={() => {}} />));
  const kraken = (more: object, guessed: string[] = []) => ({ ...power, guessed, drive: { ...power.drive, motor: "kraken-x60", ...more } }) as Power;
  expect(rows(kraken({ stator_limit: 120, supply_limit: 40 }))).toContain("My code sets no limits");
  // Nothing left to press once it has them, unless they are still a guess.
  expect(rows(kraken(controllerLimits("kraken-x60")))).not.toContain("My code sets no limits");
  expect(rows(kraken(controllerLimits("kraken-x60"), ["limits"]))).toContain("My code sets no limits");
});

test("the summary draws a voltage line only for a robot with a battery", () => {
  const s = arena as unknown as Season;
  const r: RunReport = { robot: "B1", ticks: 100, counts: [{ kind: 0, scored: 2 }], cycles: [[400, 500]] };
  const plain = renderToStaticMarkup(<SummaryView r={r} s={s} units="metric" cut={6.75} />);
  expect(plain).not.toContain("<svg");
  expect(text(plain)).toContain("ran without the battery model");
  const p = { lowest: 7, lowest_tick: 40, brownouts: 0, brownout_ticks: 0, peak: 200, energy: [4000, 10], charge: 0.4, limited_ticks: 0, slip_ticks: 0, ticks: 100, trace: [[0.25, 12, 5, 0], [0.5, 7, 200, 2]] as [number, number, number, number][] };
  const drawn = text(renderToStaticMarkup(<SummaryView r={{ ...r, mechanisms: ["Drive", "Shooter"], power: p }} s={s} units="metric" cut={6.75} />));
  expect(drawn).toContain("7.0 V lowest, at 0:01");
  expect(drawn).toContain("Drive 4.0 kJ");
  expect(drawn).not.toContain("Shooter");
});
