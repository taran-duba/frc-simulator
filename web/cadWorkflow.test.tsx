// The SolidWorks path on the From CAD page: getting the file, revisions, the team's own parts.
import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { ReactElement } from "react";
import type { Carried, Setup, TeamApplied } from "./cad";
import { GetRobot, SolidWorksPanel, TeamCard } from "./CadGet";
import type { Importing } from "./cadImport";
import { massLabel } from "./CadParts";
import { Earlier, Revision } from "./CadRevision";
import { override, partRows } from "./cadSetup";
import { appliedText } from "./CadWorkspace";
import type { Assembly } from "./cad";

const page = (el: ReactElement) =>
  renderToStaticMarkup(el)
    .replace(/<[^>]+>/g, " ")
    .replace(/&#x27;/g, "'")
    .replace(/&quot;/g, '"')
    .replace(/&amp;/g, "&")
    .replace(/\s+/g, " ");
const nothing = () => {};
const idle: Importing = { busy: false, progress: "", started: 0, trouble: null, done: null };
const none = async () => null;

describe("SolidWorks", () => {
  it("is one button on a Windows PC that carries the exporter", () => {
    const text = page(<SolidWorksPanel exporter={{ system: "windows", bundled: true }} start={nothing} saveExporter={none} />);
    expect(text).toContain("Read the open assembly");
    expect(text).toContain("Choose a .fieldlab-robot file");
    expect(text).not.toContain("USB stick");
  });
  it("says on a Mac that it takes a trip to the PC, and hands over the exporter", () => {
    const text = page(<SolidWorksPanel exporter={{ system: "mac", bundled: true }} start={nothing} saveExporter={none} />);
    expect(text).toContain("SolidWorks runs on Windows only");
    expect(text).toContain("Save fieldlab-solidworks.exe");
    expect(text).toContain("Choose the .fieldlab-robot file");
    expect(text).not.toContain("Read the open assembly");
    // Without the exporter in the app it says where to get it instead of offering a dead button.
    const bare = page(<SolidWorksPanel exporter={{ system: "mac", bundled: false }} start={nothing} saveExporter={none} />);
    expect(bare).toContain("from the Fieldlab release page");
    expect(bare).not.toContain("Save fieldlab-solidworks.exe");
  });
  it("always says the exporter is untried and where its log goes", () => {
    for (const system of ["windows", "mac", "other"] as const) {
      const text = page(<SolidWorksPanel exporter={{ system, bundled: true }} start={nothing} saveExporter={none} />);
      expect(text).toContain("has not been tried in a real SolidWorks yet");
      // Each route names the log it really writes: the app keeps its own copy for the one-button route.
      expect(text).toContain(system === "windows" ? "solidworks-export-log.txt" : "fieldlab-export-log.txt");
    }
  });
});

describe("what the exporter says", () => {
  // E1: the exporter's own notes are shown open, not folded away with the rest.
  it("shows what the exporter was unsure of openly, apart from what the import left out", async () => {
    const { ImportNotes } = await import("./CadWorkspace");
    const notes = ["The exporter says: The direction of these angle limits is a guess. Check it in Fieldlab: Shoulder", "2 parts have no solid."];
    const html = renderToStaticMarkup(<ImportNotes notes={notes} show={(n) => n} />);
    const open = html.slice(0, html.indexOf("<details"));
    expect(open).toContain("What the exporter was unsure of");
    expect(open).toContain("The direction of these angle limits is a guess. Check it in Fieldlab: Shoulder");
    expect(open).not.toContain("The exporter says:");
    expect(html.slice(html.indexOf("<details"))).toContain("2 parts have no solid.");
    expect(renderToStaticMarkup(<ImportNotes notes={["2 parts have no solid."]} show={(n) => n} />)).not.toContain("exporter");
  });
  // E3: the one-button route can be told where the team keeps its part numbers.
  it("asks for the team's part number property where the exporter runs from the app", () => {
    const here = page(<SolidWorksPanel exporter={{ system: "windows", bundled: true, numbers: ["FRC PN"] }} start={nothing} saveExporter={none} saveNumbers={async () => null} />);
    expect(here).toContain("Custom property with your part number");
    expect(renderToStaticMarkup(<SolidWorksPanel exporter={{ system: "windows", bundled: true, numbers: ["FRC PN"] }} start={nothing} saveExporter={none} saveNumbers={async () => null} />)).toContain('value="FRC PN"');
    expect(here).toContain("solidworks-export-log.txt");
    expect(page(<SolidWorksPanel exporter={{ system: "mac", bundled: true }} start={nothing} saveExporter={none} saveNumbers={async () => null} />)).not.toContain("Custom property with your part number");
  });
});

describe("a new revision", () => {
  const entries = [{ id: "a".repeat(16), name: "Robot v3", kind: "SolidWorks" as const, parts: 300, mass: 40, imported: "" }];
  const get = (p: Partial<Parameters<typeof GetRobot>[0]> = {}) => <GetRobot entries={entries} open={null} keys={null} importing={idle} units="metric" choose={nothing} remove={nothing} start={nothing} cancel={nothing} dismiss={nothing} saveKeys={async () => true} forgetKeys={nothing} {...p} />;
  it("is offered only when there is a robot to revise, and never chosen for the user", () => {
    const html = renderToStaticMarkup(get());
    expect(html).toContain('aria-label="What the next import is"');
    expect(html).toContain("About revisions");
    expect(renderToStaticMarkup(get({ entries: [] }))).not.toContain("What the next import is");
  });
  const carried: Carried = {
    from: "a".repeat(16), from_name: "Robot v3", to: "b".repeat(16), same: 296,
    moved: { count: 2, some: ["Upper roller (12.0 mm)", "Guard (3.0 mm)"] }, reshaped: { count: 0, some: [] }, renamed: { count: 0, some: [] },
    added: { count: 1, some: ["Camera"] }, removed: { count: 1, some: ["Tower"] },
    kept: ["Which way is the front and the top.", "3 joints with their role, motor and ratio."], new: ["Upper roller: its axis moved 12.0 mm in the CAD and was followed."],
    check: ["Front roller: the CAD's gear ratio changed, and the one you set was kept."], lost: ["Tower had its mass set to 4.200 kg. It is not in the new revision."],
  };
  it("says what was kept, what changed, what is new and what was lost", () => {
    const text = page(<Revision carried={carried} number={2} units="metric" />);
    expect(text).toContain("Revision 2");
    expect(text).toContain("carried over from Robot v3");
    expect(text).toContain("296 parts did not change");
    expect(text).toContain("2 things to look at");
    expect(text).toContain("the one you set was kept");
    expect(text).toContain("Tower had its mass set to 4.200 kg");
    expect(text).toContain("2 moved : Upper roller (12.0 mm), Guard (3.0 mm)");
    expect(text).toContain("1 new : Camera");
    expect(text).toContain("1 gone : Tower");
    expect(text).toContain("3 joints with their role, motor and ratio");
    // In inches for a team that works in them.
    expect(page(<Revision carried={carried} number={2} units="imperial" />)).toContain("Upper roller (0.47 in)");
  });
  it("is quiet when nothing needs a look", () => {
    const clean = { ...carried, check: [], lost: [] };
    const text = page(<Revision carried={clean} number={3} units="metric" />);
    expect(text).toContain("Nothing needs a second look");
    expect(text).not.toContain("Look at these");
  });
  it("offers to carry a setup over when a fresh import looks like a robot that is set up", () => {
    const text = page(<Earlier earlier={[{ id: "a".repeat(16), name: "Robot v3", share: 0.92 }, { id: "c".repeat(16), name: "Robot v2", share: 0.6 }]} carry={nothing} fresh={nothing} busy={false} />);
    expect(text).toContain("92% of these parts are also in Robot v3");
    expect(text).toContain("Carry the setup over");
    expect(text).toContain("No, start fresh");
    expect(text).toContain("Carry over from Robot v2 instead (60% the same)");
  });
});

describe("the team's own parts", () => {
  it("explains itself before a catalog is loaded and names it after", () => {
    const empty = page(<TeamCard team={null} load={nothing} forget={nothing} template={none} />);
    expect(empty).toContain("Load a team catalog");
    expect(empty).toContain("Save an empty one to fill in");
    const loaded = page(<TeamCard team={{ name: "Team 99999 library", rows: 212 }} load={nothing} forget={nothing} template={none} />);
    expect(loaded).toContain("Team 99999 library , 212 rows");
    expect(loaded).toContain("Load a newer file");
    expect(loaded).toContain("Stop using it");
    // A comment that looks like a row is named, so a part called "#10 spacer" is not lost quietly.
    const skipped = page(<TeamCard team={{ name: "lib", rows: 3, skipped: ["#10 spacer,50"] }} load={nothing} forget={nothing} template={none} />);
    expect(skipped).toContain("1 line that starts with # looked like a row and was skipped as a comment: #10 spacer,50.");
    expect(loaded).not.toContain("skipped as a comment");
  });
  const done: TeamApplied = { parts: 14, rows: 6, guessed_before: 9.4, guessed_after: 1.15, kept: 1, unclear: [{ part: "Side plate", rows: ["Any plate", "Side things"] }], hollow: [] };
  it("says what loading it did, and what it left alone", () => {
    const text = appliedText(done, "metric");
    expect(text).toContain("14 parts follow your team catalog.");
    expect(text).toContain("8.3 kg less is a guess now.");
    expect(text).toContain("1 kept the value you set by hand.");
    expect(text).toContain("two rows claim them: Side plate (Any plate and Side things)");
    expect(appliedText({ ...done, parts: 0, unclear: [] }, "metric")).toBe("No part of this robot is in your team catalog.");
  });
  // D6: a catalog with fewer rows takes figures away, and that is said.
  it("says when a newly loaded catalog leaves more of the robot a guess", () => {
    const text = appliedText({ ...done, parts: 1, guessed_before: 0.03, guessed_after: 2.27, kept: 0, unclear: [] }, "metric");
    expect(text).toContain("2.2 kg more is a guess now than before");
    expect(text).toContain("no row for parts the one before had");
  });
  it("says which parts stayed in, which joints got a motor and which differ", () => {
    const text = appliedText({ ...done, put_back: ["Shelf"], joints_set: ["Indexer roller"], joints_differ: ["Front roller: the joint has Kraken X60 at 20 : 1, and your catalog with the CAD's gearing gives NEO 550 at 60 : 1"] }, "metric");
    expect(text).toContain("Kept in the robot because you put it back, though a row leaves it out: Shelf.");
    expect(text).toContain("1 joint had no motor and got the one your catalog names: Indexer roller.");
    expect(text).toContain("Not changed, check in step 2: Front roller: the joint has Kraken X60 at 20 : 1");
  });
  // D9: a dropped file carries the revision choice like the button does.
  it("imports a dropped file as the revision that was chosen", async () => {
    const { droppedSource } = await import("./CadWorkspace");
    expect(droppedSource({ source: "solidworks", path: "/x/r.fieldlab-robot" }, "a".repeat(16))).toEqual({ source: "solidworks", paths: ["/x/r.fieldlab-robot"], revises: "a".repeat(16) });
    expect(droppedSource({ source: "step", path: "/x/r.step" }, "")).toEqual({ source: "step", paths: ["/x/r.step"] });
  });
  const box = [[0, 0, 0], [0.1, 0.1, 0.1]];
  const a = { parts: [{ id: 0, name: "TM-0420", path: ["R"], box, volume: 0.001, mass: 2.7, mass_from: "Assumed" }] } as unknown as Assembly;
  const setup = { version: 1, up: "ZPlus", front: "XPlus", bumper: 0, groups: [], joints: [], parts: [{ part: 0, mass: 0.31, catalog: "team:roller-1234abcd", team: "Roller 60 mm" }] } as Setup;
  it("shows a part set by the catalog as such, until the user sets it by hand", () => {
    const [row] = partRows(a, setup);
    expect(massLabel(row)).toEqual({ label: "Team catalog", says: "From your team catalog: Roller 60 mm.", guess: false });
    const mine = override(setup, [0], { mass: 0.4 });
    expect(mine.parts[0]).toEqual({ part: 0, mass: 0.4, catalog: "team:roller-1234abcd" });
    expect(massLabel(partRows(a, mine)[0]).label).toBe("You set it");
    // Leaving a part out is not a new mass: the catalog's stays.
    expect(override(setup, [0], { ignored: true }).parts[0].team).toBe("Roller 60 mm");
  });
});

// Item 2 of the review brief: the cut list never calls a partly tested robot ready.
describe("the cut list headline", () => {
  it("names what was tested and never says ready for part of a robot", async () => {
    const { headline, CAVEAT } = await import("./CadCut");
    const list = (over: Record<string, unknown>) => ({ robot: "R", revision: 1, ready: false, says: "", tested: [], untested: [], items: [], mechanisms: [], ...over }) as never;
    expect(headline(list({ tested: ["Intake (ball)"], untested: ["Shooter (shooter)"], says: "Tested and passing on this revision: Intake (ball). Not tested: Shooter (shooter)." }))).toBe("Only part of the robot was tested.");
    expect(headline(list({ says: "Not ready to cut: 1 still open.", tested: ["Intake (ball)"] }))).toBe("Not ready to cut.");
    expect(headline(list({ says: "Nothing was tested on this revision." }))).toBe("Not ready to cut.");
    expect(headline(list({ ready: true, tested: ["Intake (ball)"] }))).not.toMatch(/ready to cut/i);
    expect(CAVEAT).toContain("simulation result with a range, not a guarantee");
  });
});

// From the second check: rules of the page that no test needed.
describe("the cut list's way to another revision", () => {
  const earlier = { robot: "R", revision: 3, ready: false, says: "Not ready to cut: 1 still open.", tested: [], untested: [], items: [], mechanisms: [{ name: "Intake", earlier: true, items: [{ state: "Open", title: "Last worked on in an earlier revision, R rev A" }] }, { name: "Shooter", items: [] }] };
  it("offers to bring over a mechanism of an earlier revision, and only that one", async () => {
    const { CutList } = await import("./CadCut");
    const html = renderToStaticMarkup(<CutList id={"c".repeat(16)} version={0} units="metric" command={(async () => null) as never} initial={earlier as never} bring={async () => null} />);
    expect(html.split("Bring it to this revision").length - 1).toBe(1);
    expect(html.indexOf("Bring it to this revision")).toBeLessThan(html.indexOf("Shooter"));
    // Without a way to do it, there is no button.
    expect(renderToStaticMarkup(<CutList id={"c".repeat(16)} version={0} units="metric" command={(async () => null) as never} initial={earlier as never} />)).not.toContain("Bring it to this revision");
  });
  it("asks for the revision by name and refuses while Prototype holds unsaved work", async () => {
    const { Session, bringTo, bringGuard } = await import("./benchSession");
    const { intake, engine } = await import("./benchFixture");
    const asked: unknown[] = [];
    const s = new Session({ check: 0, frames: 0, report: 0 });
    let refuse = "";
    const command = (async (op: string, data?: unknown) => {
      if (op === "bench_follow") {
        asked.push(data);
        if (refuse) throw refuse;
        return { name: "Intake", bench: intake, unchanged: true, notes: ["kept"], robot: "R rev C" };
      }
      if (op === "bench_report_status") return { done: 10, total: 10, report: engine.good };
      return op === "bench_presets" ? engine.presets : op === "bench_list" ? [] : null;
    }) as never;
    const go = () => bringTo(s, command, "arena", "Intake", "c".repeat(16));
    // What the engine says when it cannot is said, and nothing is opened.
    refuse = "E_FOLLOW a record is missing";
    expect(await go()).toBe("A record is missing.");
    expect(s.now).toBeNull();
    refuse = "";
    asked.length = 0;
    expect(bringGuard(s)).toBe(null);
    expect(await go()).toBe(null);
    expect(asked).toEqual([{ name: "Intake", to: "c".repeat(16) }]);
    // Brought over and not saved yet: that is work to lose, and nothing more is asked for.
    expect(await go()).toContain("has work you have not saved");
    expect(asked.length).toBe(1);
    // A sketch that was never saved, once it has a test: the checker's case.
    s.begin(intake);
    expect(bringGuard(s)).toBe(null);
    await s.test();
    expect(s.dirty).toBe(false);
    expect(bringGuard(s)).toContain("has work you have not saved");
    // With a sweep and no test. Another design, because the test above is still remembered.
    s.begin({ ...intake, width: 0.33 });
    expect(bringGuard(s)).toBe(null);
    s.state.set({ ...s.state.get(), sweeps: [{ bench: s.now!, swept: { sweep: { part: "front", knob: "Volts", values: [4] }, trials: 10, points: [], noise: false, says: [] } as never }] });
    expect(bringGuard(s)).toContain("has work you have not saved");
    // And once it was edited.
    s.begin(intake);
    s.edit((b) => ({ ...b, width: 0.4 }));
    expect(bringGuard(s)).toContain("has work you have not saved");
  });
});
