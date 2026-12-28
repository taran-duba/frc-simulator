// The in-app half of tests/cad_walkthrough.py: robot CAD, the bench and squishy pieces, through the
// real window. Only the walkthrough build runs it. Everything in it is made up.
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
  const near = (a, b, by, name) => check(Math.abs(a - b) <= by, `${name}: ${a} is not ${b}`);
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
    await sleep(120);
  }
  // Clicks the first button whose words start like this: cards carry a title and a description.
  async function press(start, r) {
    (await wait("button " + start, () => buttons(r).find((b) => text(b).startsWith(start)))).click();
    await sleep(120);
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
  /** `menu` finds the menu to open. */
  async function choose(menu, pick) {
    const options = () => all('[role="option"]');
    (await wait("menu for " + pick, () => menu() && !menu().disabled && menu())).click();
    const o = await wait("option " + pick, () => options().find((o) => o.dataset.value === pick || text(o) === pick));
    o.focus();
    o.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    await sleep(250);
    if (options().length) o.click();
    await sleep(250);
  }
  const info = () => invoke("info");
  const robotNow = async (slot) => (await info()).project.season.robots[slot];
  const still = { x: 0, y: 0, turn: 0, intake: false, fire: false, place: false, climb: false };
  // An epoch from the future, so this look never counts as the page's own input.
  const frame = async () => tauri("frame", { epoch: (await info()).epoch + 1e6, input: still, sample: null });
  const saved = async () => {
    await sleep(100);
    await wait("saved", () => text(one(".status [role=status]")) === "Saved");
  };
  // Asks the script outside for what a page cannot do, and waits until it is done.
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
  // Everything that changes the open game goes through the page, which would not see it otherwise.
  async function practice() {
    await nav("project");
    await nav("Overview");
    (await wait("the practice field", () => one('[data-game="range"]'))).click();
    await click("Open this game");
    await wait("the practice field open", async () => (await info()).project.season.id !== "synthetic-arena");
  }
  async function putOn() {
    await nav("build");
    await nav("Cad");
    await wait("the CAD page", () => page().includes("Which way round") || one(".cad-findings, .cad-done") || find("3. Put it on") || page().includes("Get the robot"));
    if (!find("Robot B2")) await press("3. Put it on");
    await click("Robot B2");
    await click("Put it on B2");
    await wait("done", () => one(".cad-done"));
  }
  // Answer yes to every confirmation sheet.
  setInterval(() => one('dialog[data-testid="confirm"][open] [data-testid="confirm-yes"]')?.click(), 50);

  try {
    await wait("the window", () => one("canvas") && one('[data-testid="nav-build"]'));
    // --- A game to put robots in: the made-up arena, opened as a project file.
    await nav("project");
    await click("Import or export");
    await click("Open file…");
    await wait("the arena", async () => (await info()).project.season.id === "synthetic-arena");
    find("Close sheet")?.click();
    const start = (await info()).project;

    // --- 1. Import.
    await nav("build");
    await nav("Cad");
    await drop("robot.step");
    const progress = await wait("progress", () => one(".cad-progress"));
    await wait("what it is doing", () => /STEP/.test(progress.textContent));
    await shot("01-import");
    await wait("the STEP robot", () => page().includes("Which way round"), 300);
    check((await invoke("cad_list")).length === 1, "one robot after the STEP import");
    await pass("a STEP file dropped on the window, with progress");

    await press("1. Get the robot");
    await drop("robot.fieldlab-robot");
    await click("Cancel", await wait("progress", () => one(".cad-progress")));
    await wait("cancelled", () => page().includes("Import cancelled. Nothing was changed."));
    check((await invoke("cad_list")).length === 1, "a cancelled import leaves nothing");
    await pass("an import cancelled");

    await drop("robot.fieldlab-robot");
    await wait("the SolidWorks robot", () => page().includes("Which way round") && text(one(".cad-work, main")).includes("SolidWorks"), 300);
    const entry = (await invoke("cad_list")).find((r) => r.kind === "SolidWorks");
    const cad = () => invoke("cad_open", { id: entry.id });
    let open = await cad();
    check(open.assembly.parts.length === 86 && open.setup.joints.length >= 13, "every part and joint");
    await pass("a SolidWorks bundle, with its joints");

    // --- 2. Check it.
    const sides = () => one('[aria-labelledby="cad-front"]');
    await click("Left side", sides());
    await saved();
    check((await cad()).setup.front === "YPlus", "the front went to the left side");
    // The names follow the robot, so the old front is on the right now.
    await click("Right side", sides());
    await saved();
    check((await cad()).setup.front === "XPlus", "the front came back");
    await box("Weighed mass", 120);
    await saved();
    await press("Elevator");
    await box("Highest", 24);
    await saved();
    open = await cad();
    near(open.setup.joints.find((j) => j.name === "Elevator").limits[1], 0.6096, 1e-3, "how high the elevator goes");
    // Switching robots once left the camera in the floor, which draws as plain bands from side to side.
    const shown = () => {
      const from = one(".viewport canvas"),
        to = Object.assign(document.createElement("canvas"), { width: 64, height: 48 }).getContext("2d");
      to.drawImage(from, 0, 0, 64, 48);
      const { data } = to.getImageData(0, 0, 64, 48);
      let odd = 0;
      for (let y = 0; y < 48; y++) for (let x = 1; x < 64; x++) odd += Math.abs(data[(y * 64 + x) * 4] - data[y * 64 * 4]) > 24;
      return odd > 100;
    };
    await wait("the robot in the picture", shown, 10);
    await shot("02-check");
    await pass("the front, a joint and the weight, kept on disk");

    // --- 3. Put it on B2 and see what changed.
    await click("Next: put it on a robot");
    await click("Robot B2");
    await wait("findings", () => one(".cad-findings"));
    check(all(".cad-findings li").length > 8 && page().includes("B2 has"), "findings with the value the robot has");
    await shot("03-findings");
    await click("Put it on B2");
    await wait("done", () => one(".cad-done"));
    let b2 = await robotNow(1);
    check(b2.cad?.solids.length > 4 && b2.profile.size[0] > start.season.robots[1].profile.size[0], "B2 has the CAD's shape and size");
    near(b2.profile.mass, 120 / 2.20462, 0.1, "B2 weighs what the scale said");
    await pass("the CAD on B2");

    // --- 4. Drive it, and what is locked meanwhile.
    await click("Drive it now");
    await wait("driving B2", async () => (await frame()).running && (await info()).project.human === 1);
    await choose(() => one('[aria-label="3D camera"]'), "follow1");
    const from = (await frame()).snap.robots[1].pose.pos;
    const key = (type, code) => document.body.dispatchEvent(new KeyboardEvent(type, { code, key: code.slice(3).toLowerCase(), bubbles: true }));
    let far = 0;
    for (const code of ["KeyW", "KeyS", "KeyD"]) {
      key("keydown", code);
      await sleep(1200);
      key("keyup", code);
      const at = (await frame()).snap.robots[1].pose.pos;
      far = Math.max(far, Math.hypot(at[0] - from[0], at[1] - from[1]));
    }
    check(far > 0.3, `B2 went only ${far} m`);
    await shot("04-drive-3d");
    await click("2D");
    await shot("05-drive-2d");
    await click("3D");
    for (const [op, data] of [["cad_apply", { id: entry.id, slot: 0, skip: [] }], ["cad_clear", { slot: 1 }], ["soft", { enabled: true }]]) {
      const said = await invoke(op, data).then(() => "done", String);
      check(/Pause first/.test(said), `${op} while a match runs: ${said}`);
    }
    check(one('[role="switch"][aria-label="Squishy pieces"]').disabled, "the squishy switch is locked");
    await nav("build");
    await nav("Cad");
    await wait("the CAD page", () => page().includes("Which way round") || page().includes("What the CAD says"));
    await press("3. Put it on");
    await wait("locked apply", () => page().includes("A match is running. Pause it to change a robot."));
    check(!buttons().some((b) => /^Put it on B/.test(text(b))), "no way to apply while it runs");
    await shot("06-locked");
    await click("Pause");
    await pass("driven in 3D and 2D, and locked while it runs");

    // --- 5. A whole match of bots.
    await nav("Home");
    await click("Run a full match");
    await wait("the match", async () => (await frame()).running);
    await choose(() => one('[role="combobox"][aria-label="Speed"]'), "2×");
    await wait("the end of the match", async () => (await frame()).snap.done, 600);
    const end = (await frame()).snap;
    check(!end.fault && end.tick === start.season.phases.reduce((t, p) => t + p.ticks, 0), "a full match without a fault");
    check(end.score[0] > 0 && end.score[1] > 0, "both alliances scored");
    await shot("07-match");
    await pass(`a full match, ${end.score.join(" to ")}`);

    // --- 6. The Builder, and back to the box.
    await nav("build");
    await nav("Robots");
    await click("B2");
    const block = await wait("the CAD block", () => one('[data-testid="from-cad"]'));
    check(text(block).includes("Made-up Robot"), "the block names the CAD");
    await shot("08-builder");
    await click("Use the plain box instead");
    await wait("the box", async () => !(await robotNow(1)).cad);
    check(!one('[data-testid="from-cad"]'), "the block is gone");
    near((await robotNow(1)).profile.mass, b2.profile.mass, 1e-3, "the weight stays");
    await putOn();
    check((await robotNow(1)).cad, "the CAD is back");
    await pass("the plain box, and the CAD again");

    // --- 7. Save, open again, and a project folder on a computer without this CAD.
    await nav("drive");
    await click("Save");
    await wait("quick save", () => page().includes("Quick saved"));
    const kept = JSON.stringify((await info()).project);
    await practice();
    await click("Open last quick save");
    await wait("opened again", async () => JSON.stringify((await info()).project) === kept);
    await click("Import or export");
    await click("Export folder…");
    await wait("written", () => page().includes("Saved locally"));
    find("Close sheet")?.click();
    await practice();
    await ask({ forget: true });
    check((await invoke("cad_list")).length === 0, "the robots are gone");
    await click("Import or export");
    await click("Open folder…");
    await wait("the folder", async () => JSON.stringify((await info()).project) === kept);
    check((await invoke("cad_list")).map((r) => r.id).join() === entry.id, "the robot's CAD came along");
    find("Close sheet")?.click();
    await nav("drive");
    await shot("09-folder");
    await pass("save, open, and a project folder with its CAD");

    // --- 8. The bench.
    await nav("prototype");
    await press("Belt indexer tunnel");
    await click("Run");
    await wait("the first frames", () => one('input[aria-label="Time"]'));
    await wait("the end of the try", () => find("Run again"), 180);
    check(text(one(".bench-ends")).includes("Got through"), "pieces got through");
    const time = one('input[aria-label="Time"]');
    type(time, Math.round(Number(time.max) / 2));
    await sleep(150);
    near(Number(time.value), Number(time.max) / 2, Number(time.max) * 0.3, "the slider");
    await click("3D");
    await shot("10-bench");
    await click("Back to sketch");
    async function tries() {
      await click("Test it");
      await click("10 tries");
      const go = all("button.primary").find((b) => seen(b) && text(b) === "Test it");
      go.click();
      await wait("the tries", () => one(".bench-job"));
      await wait("the report", () => !one(".bench-job") && one(".bench-report"), 300);
      await sleep(150);
      return text(one(".bench-report .headline"));
    }
    check((await tries()).includes("30 of 30 pieces"), "the example works every time");
    await click("Sketch");
    await press("roof");
    const thick = await wait("the plate's form", () => one('input[aria-label="Thickness"]'));
    type(thick, Number(thick.value) + 1.2);
    await sleep(200);
    await tries();
    const versus = await wait("A and B", () => one(".bench-compare"));
    check(/Changed: roof/.test(text(versus)), "what changed is named");
    await shot("11-compare");
    await click("Go back to design A");
    await sleep(200);
    await tries();
    await click("Send to robot");
    await wait("bench findings", () => one(".bench-findings"));
    await click("Feeder");
    await choose(() => one('[role="combobox"][aria-label="Robot"]'), "1");
    await sleep(500);
    const before = await robotNow(1);
    await click("Put on B2");
    await wait("sent", () => page().includes("B2 now uses these numbers"));
    b2 = await robotNow(1);
    check(b2.equipment.transfer_ticks > 40 && b2.equipment.transfer_ticks !== before.equipment.transfer_ticks && b2.reliability.jam_chance === 0, "the robot took the bench's numbers");
    check(b2.cad, "and kept its CAD");
    await shot("12-send");
    await click("Save");
    await wait("the saved bench", async () => (await invoke("bench_list")).length === 1);
    await pass("an example run, scrubbed, changed, compared, sent to B2 and saved");

    await click("Open");
    await click("From robot CAD");
    const modal = one('[data-testid="bench-cad"]');
    for (const name of ["Intake Roller", "Intake Roller 2", "Intake Ramp"]) (await wait(name, () => one(`input[aria-label="All of ${name}"]`, modal))).click();
    await shot("13-from-cad");
    await click("Make a sketch", modal);
    await wait("the CAD sketch", () => page().includes("Made-up Robot mechanism"));
    check(page().includes("What the CAD does not say") && page().includes("Intake roller 2 is."), "its guesses are named, roller by roller");
    await click("Run");
    await wait("the end of the try", () => find("Run again"), 180);
    check(!text(one(".bench-ends")).includes("Never reached"), "pieces reach the intake");
    await shot("14-cad-bench");
    await click("Open");
    await press("Belt indexer tunnel");
    await pass("a bench from the CAD");

    // --- 9. Squishy pieces.
    await nav("drive");
    const squishy = () => one('[role="switch"][aria-label="Squishy pieces"]');
    const rigid = (await info()).project.season;
    await wait("the switch", () => squishy() && !squishy().disabled);
    squishy().click();
    await wait("squishy on", async () => (await info()).project.season.soft_pieces === true && one("details.cad-notes"));
    one("details.cad-notes summary").click();
    check(/ball: it takes about \d+ N/.test(page()) && page().includes("estimate"), "the notes say what was guessed");
    await shot("15-squishy");
    const squash = (m) => Math.max(...[0, 1, 2].map((i) => Math.abs(Math.hypot(m[i], m[3 + i], m[6 + i]) - 1)));
    const run = find("Run bots") ?? find("Run");
    run.click();
    let deformed = null;
    await wait("a squeezed piece", async () => {
      deformed = (await frame()).snap.deformed?.find(([, m]) => squash(m) > 0.02);
      return deformed;
    }, 300);
    await click("Pause");
    for (let i = 0; i < 3000 && !(await frame()).snap.deformed?.some(([, m]) => squash(m) > 0.03); i++) await invoke("step");
    await shot("16-squeezed");
    await click("Reset");
    await wait("the switch again", () => squishy() && !squishy().disabled);

    // --- 10. An experiment: the CAD robot against another robot's build, with squishy pieces on.
    await nav("compare");
    await click("New experiment");
    const sheet = () => all("dialog[open]").at(-1);
    const menus = () => all('[role="combobox"]', sheet()).filter(seen);
    await click("Next", sheet());
    await choose(() => menus()[0], "B2");
    await choose(() => menus()[2], "B3's build");
    await choose(() => menus()[3], "Solo");
    await click("Next", sheet());
    const five = await wait("5 matches", () => all("label, button", sheet()).find((e) => seen(e) && /^5 ?quick look/.test(text(e))));
    (one("input", five) ?? five).click();
    await sleep(150);
    await click("Next", sheet());
    await click("Run in the background", sheet());
    await wait("the comparison", () => page().includes("Match by match"), 400);
    await shot("17-experiment");
    await pass("an experiment with a CAD robot and squishy pieces");

    await nav("drive");
    await wait("the switch", () => squishy() && !squishy().disabled);
    squishy().click();
    await wait("squishy off", async () => !(await info()).project.season.soft_pieces);
    const plain = (s) => JSON.stringify({ ...s, piece: { ...s.piece, soft: undefined } });
    check(plain((await info()).project.season) === plain(rigid), "off is what it was");
    await pass("squishy pieces on, squeezed, and off");

    // --- 11. Close the window while it works.
    await nav("prototype");
    await click("Test it");
    await click("50 tries");
    all("button.primary").find((b) => seen(b) && text(b) === "Test it").click();
    await wait("the tries", () => one(".bench-job"));
    await nav("build");
    await nav("Cad");
    await wait("the CAD page", () => page().includes("Which way round") || page().includes("What the CAD says"));
    await press("1. Get the robot");
    await drop("robot.step");
    await wait("progress", () => one(".cad-progress") && /STEP/.test(text(one(".cad-progress"))));
    check(!all(".alert:not(.success)").some(seen), "no error on the page");
    await report("CLOSE");
  } catch (e) {
    await ask({ shot: "failed" }).catch(() => null);
    await report("FAIL " + (e?.message ?? e));
  }
})();
