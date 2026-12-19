import { describe, expect, it, test } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { Bars, Modal, Switch, Tip } from "./ui";
import { assists, automated, automation } from "./robots";
import { stepErrors } from "./ExperimentWorkspace";
import type { Robot } from "./types";

// A synthetic robot for the assist rules; not an official build.
const robot = { id: "B1", side: 0, route: [], preload: 0, start: [1, 1, 0], profile: { size: [0.7, 0.7, 0.4] } } as unknown as Robot;

describe("driver assists", () => {
  it("are on by default and off only when the robot's data says false", () => {
    expect(assists.aim(robot)).toBe(true);
    expect(assists.aim({ ...robot, auto_aim: false })).toBe(false);
    expect(assists.aim({ ...robot, auto_aim: null })).toBe(true);
  });
  it("exist only with their mechanism, as the engine reads them", () => {
    const noShooter = { ...robot, equipment: { shooter: false } } as unknown as Robot;
    expect(assists.canAim(noShooter)).toBe(false);
    expect(assists.aim(noShooter)).toBe(false);
    // No arm: nothing to align.
    expect(assists.canAlign(robot)).toBe(false);
    const arm = { ...robot, arm: { reach: 0.7, height: 1, lift: 0.4, ticks: 100 } } as Robot;
    expect(assists.align(arm)).toBe(true);
    expect(assists.align({ ...arm, auto_align: false })).toBe(false);
    // An arm that only climbs has no slot to line up with.
    expect(assists.canAlign({ ...arm, equipment: { place: false } } as unknown as Robot)).toBe(false);
  });
});

describe("wizard steps", () => {
  it("send the question and seed problems to step 3 and everything else to step 2", () => {
    const e = stepErrors(["State the question this experiment answers.", "Choose 5, 10 or 30 seeds.", "Enter the value B runs.", "Choose the build B uses for B1."]);
    expect(e.question).toEqual(["State the question this experiment answers.", "Choose 5, 10 or 30 seeds."]);
    expect(e.setup).toEqual(["Enter the value B runs.", "Choose the build B uses for B1."]);
  });
});

describe("shared pieces", () => {
  it("a switch reads as a checked or unchecked switch with its name", () => {
    const on = renderToStaticMarkup(<Switch on label="On" name="Auto aim" set={() => {}} />);
    expect(on).toContain('role="switch"');
    expect(on).toContain('aria-checked="true"');
    expect(on).toContain('aria-label="Auto aim"');
    expect(renderToStaticMarkup(<Switch on={false} label="Auto align" set={() => {}} />)).toContain('aria-checked="false"');
  });
  it("bars start at zero and grow left of a zero line for negative values", () => {
    const html = renderToStaticMarkup(
      <Bars
        title="Margin"
        rows={[
          { label: "A", value: -5 },
          { label: "B", value: 15 },
        ]}
      />,
    );
    expect(html).toContain('aria-label="Margin: A -5, B 15"');
    expect(html).toContain("bar-zero");
    // Zero sits a quarter of the way in; A spans from 0% to the zero line, B from it for 75%.
    expect(html).toContain("left:25%");
    expect(html).toContain("left:0%;width:25%");
    expect(html).toContain("left:25%;width:75%");
    expect(renderToStaticMarkup(<Bars title="Points" rows={[{ label: "B1", value: 4 }]} />)).not.toContain("bar-zero");
  });
  it("a closed sheet and a tip keep their text in the page", () => {
    expect(renderToStaticMarkup(<Modal open={false} close={() => {}} title="Field state"><p>12 free</p></Modal>)).toContain("12 free");
    const tip = renderToStaticMarkup(<Tip label="About speed">crosses the field in 3.9 s</Tip>);
    expect(tip).toContain('role="tooltip"');
    expect(tip).toContain("crosses the field in 3.9 s");
  });
});

describe("robot automation switch", () => {
  const shooter = { id: "B1", equipment: { shooter: true } } as unknown as Parameters<typeof automated>[0];
  test("reads off only from a shooter's auto aim or a switched-off auto align", () => {
    expect(automated(shooter)).toBe(true);
    expect(automated({ ...shooter, auto_aim: false })).toBe(false);
    expect(automated({ ...shooter, auto_align: false })).toBe(false);
    // Removing a shooter writes auto_aim false; that is not the switch.
    expect(automated({ ...shooter, equipment: { shooter: false }, auto_aim: false } as typeof shooter)).toBe(true);
  });
  test("writes both fields off, and auto aim on only with a shooter", () => {
    expect(automation(false, true)).toEqual({ auto_aim: false, auto_align: false });
    expect(automation(true, true)).toEqual({ auto_aim: true, auto_align: undefined });
    expect(automation(true, false)).toEqual({ auto_aim: undefined, auto_align: undefined });
  });
});
