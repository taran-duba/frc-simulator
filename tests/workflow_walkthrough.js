// The in-app half of the second part of tests/cad_walkthrough.py: a team that draws in SolidWorks
// takes a robot from its exporter file to the cut list and onto the field of two games, through
// the real window. Only the walkthrough build runs it. The robot, its part numbers and the team
// catalog are made up (tests/workflow_robot.py).
(async () => {
  const tauri = window.__TAURI_INTERNALS__.invoke;
  const invoke = (op, data = null) => tauri("command", { op, data });
  const report = (data) => invoke("walkthrough", data);
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const one = (q, r = document) => r.querySelector(q);
  const all = (q, r = document) => Array.from(r.querySelectorAll(q));
  const seen = (e) => e.getClientRects().length > 0;
  const text = (e) => e?.textContent.replace(/\s+/g, " ").trim() ?? "";
  const page = () => document.body.innerText;
  const check = (value, name) => {
    if (!value) throw Error(name);
  };
  async function wait(name, f, seconds = 60) {
    const end = Date.now() + seconds * 1000;
    for (;;) {
      const v = await f();
      if (v) return v;
      if (Date.now() > end) throw Error(`${name} timed out. ${all(".alert:not(.success)").filter(seen).map(text).join(" ")}`);
      await sleep(50);
    }
  }
  const buttons = (r) => all("button", r).filter((b) => seen(b) && !b.disabled && !b.matches("fieldset:disabled *"));
  const find = (label, r) => buttons(r).find((b) => text(b) === label || b.getAttribute("aria-label") === label || text(one(":scope > b", b)) === label);
  async function click(label, r, seconds) {
    (await wait("button " + label, () => find(label, r), seconds)).click();
    await sleep(150);
  }
  async function press(start, r) {
    (await wait("button " + start, () => buttons(r).find((b) => text(b).startsWith(start)))).click();
    await sleep(150);
  }
  async function nav(id) {
    (await wait("nav " + id, () => one(`[data-testid="nav-${id}"]:enabled`))).click();
    await sleep(250);
  }
  function type(input, value) {
    input.focus();
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(input, String(value));
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.blur();
  }
  const box = async (label, value) => type(await wait("box " + label, () => one(`input[aria-label="${label}"]`)), value);
  async function choose(menu, pick) {
    const options = () => all('[role="option"]');
    (await wait("menu for " + pick, () => menu() && !menu().disabled && menu())).click();
    const o = await wait("option " + pick, () => options().find((o) => o.dataset.value === pick || text(o) === pick || text(o).startsWith(pick)));
    o.focus();
    o.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    await sleep(250);
    if (options().length) o.click();
    await sleep(250);
  }
  const info = () => invoke("info");
  const still = { x: 0, y: 0, turn: 0, intake: false, fire: false, place: false, climb: false };
  const frame = async () => tauri("frame", { epoch: (await info()).epoch + 1e6, input: still, sample: null });
  const saved = async () => {
    await sleep(100);
    await wait("saved", () => text(one(".status [role=status]")) === "Saved");
  };
  let asked = 0;
  async function ask(what) {
    const id = ++asked;
    await report({ file: "ask.json", text: JSON.stringify({ id, ...what }) });
    await wait("answer to " + JSON.stringify(what), () => window.walkAnswer === id);
  }
  const shot = async (name) => {
    await sleep(700);
    await ask({ shot: name });
  };
  const drop = (name) => ask({ drop: name });
  const pass = (what) => report("ok " + what);
  const card = (id) => one(`[data-testid="${id}"]`);
  const scroll = async (e) => {
    e.scrollIntoView({ block: "start" });
    await sleep(200);
  };
  async function cad(step) {
    await nav("build");
    await nav("Cad");
    await wait("the CAD page", () => find("1. Get it"));
    if (step) await press(step);
  }
  /** Opens another bundled game as a project file, the way the arena was opened. */
  async function game(id) {
    await ask({ game: id });
    await nav("project");
    await click("Import or export");
    await click("Open file…");
    await wait(id + " open", async () => (await info()).project.season.id === id);
    find("Close sheet")?.click();
  }
  /** Runs the tries on the Test tab and returns the headline. */
  async function tries() {
    await click("Test it");
    await click("10 tries");
    all("button.primary").find((b) => seen(b) && text(b) === "Test it").click();
    await wait("the tries", () => one(".bench-job"));
    await wait("the report", () => !one(".bench-job") && one(".bench-report"), 300);
    await sleep(200);
    return text(one(".bench-report .headline"));
  }
  /** Sweeps one setting on the Test tab and returns the newest result's text. */
  async function sweep(part, change, from, to, steps) {
    const panel = await wait("the sweep form", () => one(".bench-sweep"));
    await scroll(panel);
    await choose(() => one('[aria-label="Part to change"]', panel), part);
    await choose(() => one('[aria-label="What to change"]', panel), change);
    await box("Sweep from", from);
    await box("Sweep to", to);
    await choose(() => one('[aria-label="How many values"]', panel), `${steps} steps`);
    await click("Sweep it", panel);
    await wait("the sweep running", () => one(".bench-sweep .bench-job"));
    await wait("the sweep", () => !one(".bench-sweep .bench-job") && one(".sweep-result"), 600);
    await sleep(200);
    return one(".sweep-result");
  }
  /** Makes a sketch from the intake of the open robot's CAD. */
  async function fromCad(robot, piece) {
    await click("From robot CAD");
    const modal = await wait("the CAD sheet", () => one('[data-testid="bench-cad"]'));
    await choose(() => one('[aria-label="Robot CAD"]', modal), robot);
    await wait("its parts", () => one(".bench-tree", modal));
    check(text(one('[aria-label="Piece to test with"]', modal)).startsWith(piece), `the game's own piece is offered first: ${text(one('[aria-label="Piece to test with"]', modal))}`);
    type(one('input[aria-label="Find a part"]', modal), "Intake");
    await sleep(300);
    const boxes = all(".bench-tree label input", modal).filter((b) => /^Intake (Roller|Plate|Ramp|Motor)/.test(text(b.parentElement)));
    check(boxes.length >= 5, `intake parts in the list: ${boxes.length}`);
    for (const b of boxes) if (!b.checked) b.click();
    await sleep(200);
    return modal;
  }
  /** Step 1 of From CAD, wherever the page went after an import. */
  const go1 = async () => {
    if (!one('[aria-label="What the next import is"]')) await press("1. Get it");
    await wait("step 1", () => one('[aria-label="What the next import is"]'));
  };
  setInterval(() => one('dialog[data-testid="confirm"][open] [data-testid="confirm-yes"]')?.click(), 50);

  try {
    await wait("the window", () => one("canvas") && one('[data-testid="nav-build"]'));
    await nav("project");
    await click("Import or export");
    await click("Open file…");
    await wait("the arena", async () => (await info()).project.season.id === "synthetic-arena");
    find("Close sheet")?.click();

    // --- 1. What to do about SolidWorks on this computer, and the team's own parts.
    await cad();
    await press("Using SolidWorks? Keep your mates");
    const sw = await wait("the SolidWorks panel", () => card("cad-solidworks"));
    check(/has not been tried in a real SolidWorks yet/.test(text(sw)) && /fieldlab-export-log\.txt/.test(text(sw)), "it says it is untried and where its log goes");
    check(/runs on the Windows PC that has SolidWorks/.test(text(sw)), "it says where the exporter runs");
    const exporter = await invoke("cad_exporter");
    if (exporter.bundled) {
      await press("Save fieldlab-solidworks.exe", sw);
      await wait("the exporter saved", () => /Saved fieldlab-solidworks\.exe/.test(text(sw)));
    }
    await shot("w01-solidworks");
    await press("Using SolidWorks? Keep your mates");
    const team = () => card("cad-team");
    await scroll(await wait("the team card", team));
    check(/Load a team catalog/.test(text(team())), "no catalog yet");
    await press("Save an empty one to fill in", team());
    await wait("the template", () => /Saved team-template\.csv/.test(text(team())));
    await press("Load a team catalog", team());
    await wait("the catalog loaded", () => /team-parts, 10 rows/.test(text(team())));
    await shot("w02-team-catalog");
    await pass("the SolidWorks steps for this computer, and a team catalog loaded");

    // --- 2. Import revision A. The catalog is applied before anyone asks.
    await drop("a.fieldlab-robot");
    await wait("revision A", () => page().includes("Which way round"), 300);
    const robots = () => invoke("cad_list");
    const first = (await robots())[0];
    let open = await invoke("cad_open", { id: first.id });
    check(open.setup.parts.filter((p) => p.team).length === 23, "23 parts follow the team catalog");
    check(open.setup.joints.some((j) => j.name === "Intake Roller" && j.motor === "neo" && j.ratio === 3), "the team motor drives the intake at the mated ratio");
    await wait("the count on the weight card", () => /22 parts take their mass from your team catalog/.test(text(card("cad-teamed"))));
    check(!card("cad-guess"), "nothing is a guess");
    // What the exporter was unsure of came with the file and is shown open, not folded away.
    const unsure = await wait("the exporter's notes", () => card("cad-exporter-notes"));
    check(/No material in SolidWorks/.test(text(unsure)) && /Not connected to anything fixed by a mate/.test(text(unsure)) && !/part number/.test(text(unsure)), `what the exporter said: ${text(unsure).slice(0, 300)}`);
    await shot("w03-check-with-catalog");
    await scroll(unsure);
    await shot("w03b-exporter-notes");
    await scroll(one(".cad-steps") ?? document.body);
    // One of the parts the catalog set, opened: it says which row it follows.
    await scroll(await wait("the parts list", () => one(".cad-parts")));
    buttons().find((b) => b.matches(".cad-part") && /Team catalog/.test(text(b))).click();
    await wait("the row it follows", () => /From your team catalog:/.test(text(one(".cad-edit"))));
    await shot("w04-part-from-catalog");
    await pass("revision A imported with every team part mapped");

    // --- 3. The cut list before anything was tested.
    await press("4. Cut list");
    const cut = () => card("cut-list");
    await wait("the list", cut);
    check(/Not ready to cut/.test(text(cut())) && /Nothing was tested on this revision/.test(text(cut())), `nothing tested yet: ${text(cut())}`);
    check(/simulation result with a range, not a guarantee/.test(text(cut())), "it says what a pass is worth");
    check(/Not tested on this revision: .*Shooter Wheel/.test(page().replace(/\s+/g, " ")), "the moving mechanisms without a test are named");
    await shot("w05-cut-untested");

    // --- 4. The intake on the bench, with the arena's own ball.
    await nav("prototype");
    const modal = await fromCad("Team Robot rev A", "ball (synthetic-arena)");
    await shot("w06-from-cad");
    await click("Make a sketch", modal);
    await wait("the sketch", () => page().includes("Team Robot rev A mechanism"));
    check(!page().includes("does not say how soft"), "the roller hardness came from the team catalog");
    const before = await tries();
    check(/1[0-9] of 20 pieces/.test(before), `as drawn it loses some: ${before}`);
    // The app opens in inches, so the sweep is typed in inches: 0.4 in is close to 10 mm.
    let result = await sweep("Intake Roller", "Move it up and down", -1.6, 0.8, 7);
    check(/It feeds from/.test(text(result)) && /outside the range that feeds/.test(text(result)), `the sweep finds the range: ${text(result)}`);
    await scroll(one(".bench-sweep"));
    await shot("w07-sweep");
    // Take the value in the middle of the shaded rows.
    const rows = all("tr.works", result);
    check(rows.length >= 2, "a range of at least two values");
    const middle = rows.find((r) => /^-0\.8 in/.test(text(one("th", r))));
    check(middle, `0.8 in lower is in the range: ${rows.map((r) => text(one("th", r)))}`);
    find("Use", middle).click();
    await sleep(500);
    const after = await tries();
    check(/20 of 20 pieces/.test(after), `lower, it feeds every time: ${after}`);
    // Far enough up that a value plainly fails: an edge that the tries can tell from the middle.
    result = await sweep("Intake Roller", "Move it up and down", -0.8, 1.6, 7);
    check(/inside the range/.test(text(result)), `room to spare: ${text(result)}`);
    await scroll(one(".bench-sweep"));
    await shot("w08-margin");
    await click("Save");
    await wait("the saved mechanism", async () => (await invoke("bench_list")).some((b) => b.origin && b.report && b.stamp?.cad === first.id && b.sweeps?.length && b.sweeps.every((w) => w.stamp?.cad === first.id)));
    check(/>saved</.test(one(".bench-work .status").innerHTML), "the page says it is saved");
    await pass("the intake swept, moved and tested, and saved with its history");

    // --- 5. The cut list now names the change to make in CAD.
    await cad("4. Cut list");
    await wait("the list with the mechanism", () => /Passed on this revision: 20 of 20 of ball/.test(page().replace(/\s+/g, " ")));
    check(/1 change to make in CAD or its setup/.test(page().replace(/\s+/g, " ")), `one change to make: ${page().replace(/\s+/g, " ").slice(-900)}`);
    check(/Not ready to cut/.test(text(cut())), `not ready while the CAD is not the sketch: ${text(cut())}`);
    check(/Margin shown/.test(page().replace(/\s+/g, " ")), "the sweep shows the margin");
    check(/Move Intake Roller 0\.80? in down/.test(page().replace(/\s+/g, " ")), `the dimension to change: ${page().replace(/\s+/g, " ").slice(0, 900)}`);
    await scroll(all(".card").find((c) => /mechanism/.test(text(one("h3", c)))));
    await shot("w09-cut-change");
    await pass("the cut list says which dimension to change");

    // --- 6. Revision B: the same robot with the roller lower and a camera added.
    await press("1. Get it");
    await drop("b.fieldlab-robot");
    await wait("the offer", () => card("cad-earlier"), 300);
    check(/are also in Team Robot rev A/.test(text(card("cad-earlier"))), "it names the earlier revision");
    await shot("w10-revision-offer");
    await press("Carry the setup over");
    const rev = await wait("the revision card", () => card("cad-revision") && /Revision 2/.test(text(card("cad-revision"))) && card("cad-revision"), 60);
    check(/carried over from Team Robot rev A/.test(text(rev)) && /1 moved/.test(text(rev)) && /1 new/.test(text(rev)), `what changed: ${text(rev)}`);
    const second = (await robots()).find((r) => r.id !== first.id);
    open = await invoke("cad_open", { id: second.id });
    check(open.setup.joints.some((j) => j.name === "Intake Roller" && j.motor === "neo" && j.ratio === 3) && open.setup.revises?.number === 2, "the setup came over");
    await shot("w11-revision");
    // The camera has no row in the catalog: it shows as the one guess, with ways to fix it.
    await scroll(await wait("the guess", () => card("cad-guess")));
    await press("Save the guessed parts as a list to fill in");
    await wait("the list saved", () => /Saved unknown-parts\.csv/.test(text(card("cad-guess"))));
    await shot("w12-one-guess");
    await pass("revision B with the setup carried over and what changed");

    // --- 7. Until the saved mechanism is brought over, revision B's list has it as open. Brought
    // over, it has to be tested again: its test ran on revision A.
    await press("4. Cut list");
    await wait("the mechanism of the earlier revision", () => /Last worked on in an earlier revision, Team Robot rev A/.test(page().replace(/\s+/g, " ")));
    check(/Not ready to cut/.test(text(cut())), "revision B is not ready on revision A's test");
    await shot("w13a-cut-earlier-revision");
    // The list itself brings it to the revision it is on, whichever other revisions there are.
    await press("Bring it to this revision");
    await wait("brought over", () => page().includes("Brought up to Team Robot rev B"), 60);
    check(page().includes("Save it to keep it for this revision"), "it says it is not saved yet");
    check(page().includes("so the sketch was kept"), "the new CAD is the sketch that was tested");
    check(page().includes("Test it again on this one"), "and it says the test has to be run again");
    check(/unsaved changes/.test(text(one(".bench-work .status"))), "it is unsaved from the start");
    await shot("w13-followed");
    await click("Save");
    await wait("saved on B", async () => (await invoke("bench_list")).some((b) => b.origin?.cad === second.id));
    await cad("4. Cut list");
    await wait("the old test is out of date", () => /The test on file is out of date/.test(page().replace(/\s+/g, " ")));
    check(/It was run on another revision of the CAD/.test(page().replace(/\s+/g, " ")), "and it says why");
    check(/Not ready to cut/.test(text(cut())), "not ready on a test of the revision before");
    await scroll(all(".card").find((c) => /mechanism/.test(text(one("h3", c)))));
    await shot("w13b-cut-out-of-date");
    // Tested and swept again on revision B, and saved. The page lets it be saved.
    await nav("prototype");
    const onB = await tries();
    check(/20 of 20 pieces/.test(onB), `on revision B it feeds every time: ${onB}`);
    check(/unsaved changes/.test(text(one(".bench-work .status"))), "a test run after saving is an unsaved change");
    result = await sweep("Intake Roller", "Move it up and down", -0.8, 1.6, 7);
    check(/inside the range/.test(text(result)), `room to spare on B: ${text(result)}`);
    await click("Save");
    await wait("tested on B", async () => (await invoke("bench_list")).some((b) => b.origin?.cad === second.id && b.stamp?.cad === second.id && b.sweeps?.every((w) => w.stamp?.cad === second.id)));
    await cad("4. Cut list");
    const flat = () => page().replace(/\s+/g, " ");
    await wait("the test counts", () => /Passed on this revision: 20 of 20 of ball/.test(flat()));
    check(/The CAD and its setup are what was tested/.test(flat()), "the CAD matches the test");
    check(/Margin shown/.test(flat()), "the margin is shown");
    // Only the intake was tested. The robot has a shooter, a feeder and an elevator: it is not called ready.
    check(/Only part of the robot was tested\./.test(text(cut())), `the headline: ${text(cut())}`);
    check(!/ready to cut/i.test(text(cut())), `nothing says ready: ${text(cut())}`);
    check(/Tested and passing on this revision: Team Robot rev A mechanism \(ball/.test(text(cut())), "it names what was tested, with the piece");
    check(/Not tested: .*Shooter Wheel \(shooter\).*Feeder Roller \(feeder\)\. The bench cannot test: Elevator Carriage \(elevator\)\./.test(text(cut())), `it names what was not: ${text(cut())}`);
    check(/simulation result with a range, not a guarantee/.test(text(cut())), "and what a pass is worth");
    await scroll(cut());
    await shot("w14-cut-tested");
    await scroll(all(".card").find((c) => /mechanism/.test(text(one("h3", c)))));
    await shot("w14b-cut-mechanism");
    await click("Save as text");
    await wait("the text saved", () => /Saved cut-checklist\.txt/.test(flat()));
    await pass("the mechanism followed the revision, was tested again, and the list says what was and was not tested");

    // --- 8. On the field in the arena.
    await press("3. Put it on");
    await click("Robot B2");
    await click("Put it on B2");
    await wait("done", () => one(".cad-done"));
    check((await info()).project.season.robots[1].cad?.id === second.id, "B2 has revision B");
    await click("Drive it now");
    await wait("driving", async () => (await frame()).running);
    const key = (type, code) => document.body.dispatchEvent(new KeyboardEvent(type, { code, key: code.slice(3).toLowerCase(), bubbles: true }));
    const drive = async (slot) => {
      await wait("the driver's seat", async () => (await info()).project.human === slot);
      const from = (await frame()).snap.robots[slot].pose.pos;
      let far = 0;
      for (const code of ["KeyW", "KeyS", "KeyD"]) {
        key("keydown", code);
        await sleep(1200);
        key("keyup", code);
        const at = (await frame()).snap.robots[slot].pose.pos;
        far = Math.max(far, Math.hypot(at[0] - from[0], at[1] - from[1]));
      }
      return far;
    };
    check((await drive(1)) > 0.3, "it drives in the arena");
    await shot("w15-drive-arena");
    await click("Pause");
    await cad("4. Cut list");
    await wait("the robot on the list", () => /B2 drives this revision in synthetic-arena/.test(page().replace(/\s+/g, " ")));
    await pass("driven in the arena, and the list says which robot drives it");

    // --- 9. Another game with another piece: the same robot on its field, and its intake on its piece.
    await game("stack");
    await cad("3. Put it on");
    const only = (await info()).project.season.robots[0].id;
    await click(`Put it on ${only}`);
    await wait("done", () => one(".cad-done"));
    await click("Drive it now");
    await wait("driving", async () => (await frame()).running);
    check((await drive(0)) > 0.2, "it drives on the stack field");
    await shot("w16-drive-stack");
    await click("Pause");
    // In this game the intake's test was with another game's piece: it does not count here.
    await cad("4. Cut list");
    await wait("the piece is checked", () => /Tested with ball \(synthetic-arena\), which is not the size, shape and weight of any piece of the open game/.test(page().replace(/\s+/g, " ")));
    check(/Not ready to cut/.test(text(cut())), "not ready for this game on that game's piece");
    await shot("w16b-cut-other-game");
    await nav("prototype");
    await click("Open");
    const sheet = await fromCad("Team Robot rev B", "ring (stack)");
    await click("Make a sketch", sheet);
    await wait("the sketch", () => page().includes("Team Robot rev B mechanism"));
    const rings = await tries();
    check(/0 of 20 pieces/.test(rings), `the rings do not get through: ${rings}`);
    check(/Motor stalled/.test(text(one(".bench-report"))), "and it says the motor stalls");
    await shot("w17-stall-on-rings");
    await pass("the same robot on a second game, and a stall caught with that game's piece");

    // --- 10. "This is a new revision of X" is for one import that works. Used, it is back at
    // "a new robot", so the next file is not carried over from X without being asked.
    await cad();
    // The page opens the last robot by itself; step 1 comes after that.
    await wait("the robot open", () => page().includes("Which way round"), 60);
    await go1();
    const which = () => one('[aria-label="What the next import is"]');
    await choose(which, "a new revision of Team Robot rev A");
    check(/a new revision of Team Robot rev A/.test(text(which())), "the choice is made");
    // A file that cannot be read uses nothing up: the right file dropped next is still a revision.
    await drop("bad.fieldlab-robot");
    await wait("the unreadable file refused", () => all(".alert:not(.success)").some(seen), 60);
    check(/a new revision of Team Robot rev A/.test(text(which())), `the choice outlives an import that failed: ${text(which())}`);
    await drop("b.fieldlab-robot");
    // Revision B is here with its own setup, so carrying A's over to it is refused with the reason.
    await wait("the refusal", () => /already here with a setup of its own/.test(page().replace(/\s+/g, " ")), 120);
    await go1();
    check(/a new revision of Team Robot rev A/.test(text(which())), `nothing was carried over, so the choice stands: ${text(which())}`);
    // A file that takes the setup over uses it up.
    await drop("c.fieldlab-robot");
    await wait("revision C with the setup of A", () => /Revision 2/.test(text(card("cad-revision") ?? document.body)) && page().includes("Team Robot rev C"), 120);
    await go1();
    check(/a new robot/.test(text(which())), `the choice was for that one import: ${text(which())}`);
    await shot("w18-revision-choice-reset");
    // The same file again, with nothing chosen, simply opens it.
    await drop("b.fieldlab-robot");
    await wait("revision B open again", () => /Revision 2/.test(text(card("cad-revision") ?? document.body)), 120);
    await pass("the revision choice outlives a failed import, is used once and then reset");

    check(!all(".alert:not(.success)").some(seen), "no error on the page");
    await report("PASS");
  } catch (e) {
    await ask({ shot: "failed" }).catch(() => null);
    await report("FAIL " + (e?.message ?? e));
  }
})();
