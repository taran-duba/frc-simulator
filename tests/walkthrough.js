// Included only in the isolated native walkthrough build.
(async () => {
  const invoke = (op, data = null) =>
    window.__TAURI_INTERNALS__.invoke("command", { op, data });
  const report = (data) => invoke("walkthrough", data);
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const one = (q) => document.querySelector(q);
  // Choice cards carry a bold title plus a description; match either form.
  // Prefers a visible match: the robot builder stays mounted, hidden, on the Auto path tab.
  const button = (text) => {
    const all = Array.from(document.querySelectorAll("button")).filter(
      (b) =>
        b.textContent.trim() === text ||
        b.getAttribute("aria-label") === text ||
        b.querySelector(":scope > b")?.textContent.trim() === text,
    );
    return all.find((b) => b.getClientRects().length) ?? all[0];
  };
  // The newest list only: closed ones can linger while the window is hidden.
  const options = () => Array.from((Array.from(document.querySelectorAll('[role="listbox"]')).at(-1) ?? document).querySelectorAll('[role="option"]'));
  async function choose(trigger, pick) {
    trigger.click();
    await wait("menu", () => options().length);
    const count = options().length;
    const item = options().find((o) => o.dataset.value === pick || o.textContent.trim() === pick);
    await wait("visible option " + pick, () => item.getBoundingClientRect().height > 0);
    item.focus();
    item.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    // Synthetic keys and clicks are each ignored in some menu states; a real pointer is not.
    // The trigger's state, not the list's presence: with the window hidden (a locked screen) the
    // exit animation never ends and the closed list stays mounted.
    const closed = () => trigger.getAttribute("aria-expanded") !== "true" || !document.querySelector('[role="listbox"]');
    try {
      await wait("menu closed", closed, 15);
    } catch {
      await report("menu " + pick + " ignored Enter, clicking");
      item.click();
      await wait("menu closed", closed);
    }
    return count;
  }
  async function wait(name, fn, attempts = 100) {
    for (let i = 0; i < attempts; i++) {
      if (await fn()) return;
      await sleep(80);
    }
    throw Error(name + " timed out " + (one(".alert")?.textContent ?? ""));
  }
  async function click(text) {
    await wait(text, () => button(text) && !button(text).disabled);
    button(text).click();
    await sleep(100);
  }
  const jobOf = {
    Home: "drive",
    Simulator: "drive",
    Results: "drive",
    Robots: "build",
    Autos: "build",
    Test: "compare",
    Overview: "project",
    Season: "project",
  };
  const nav = (id) => one(`[data-testid="nav-${id}"]`);
  async function open(page) {
    if (!nav(page)) {
      await wait(page, () => nav(jobOf[page]) && !nav(jobOf[page]).disabled);
      nav(jobOf[page]).click();
      await sleep(100);
    }
    if (jobOf[page] === "compare") return;
    await wait(page, () => nav(page) && !nav(page).disabled);
    nav(page).click();
    await sleep(100);
  }
  const typeInto = (input, value) => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  };
  async function apply(label) {
    const before = await invoke("info");
    const original = one("canvas");
    await click(label);
    await wait(
      label,
      async () =>
        (await invoke("info")).epoch > before.epoch &&
        one("canvas") &&
        one("canvas") !== original,
    );
    return invoke("info");
  }
  const check = (value, name) => {
    if (!value) throw Error(name);
  };
  // Test-only: answer yes to every in-app confirmation sheet.
  setInterval(() => one('dialog[data-testid="confirm"][open] [data-testid="confirm-yes"]')?.click(), 50);
  // Opens a game from the Library: pick its card, then its open button (older versions are folded).
  async function openGame(pkg) {
    await open("Overview");
    const id = pkg === "Practice field" ? "range" : pkg.split("@")[0];
    await wait("game card " + id, () => one(`[data-game="${id}"]`));
    one(`[data-game="${id}"]`).click();
    await sleep(100);
    const label = "Open game " + pkg;
    if (!button(label)) {
      one(".versions button.quiet")?.click();
      await sleep(100);
    }
    return apply(label);
  }
  try {
    await wait("initial field", () => one("canvas"));
    const initial = await invoke("info");
    if (initial.project.season.id === "reefscape-study") {
      check(initial.tags.tags.length === 22, "welded layout");
      await open("Overview");
      await open("Simulator");
      await click("Drive B1 now");
      await click("Pause");
      const select = Array.from(document.querySelectorAll("label"))
        .find((l) => l.textContent.trim().startsWith("Placement level"))
        ?.querySelector('[role="combobox"]');
      select.click();
      await wait("placement menu", () => options().length);
      check(options().length === 5, "placement options");
      options()[3].click();
      await wait("menu closed", () => !document.querySelector('[role="listbox"]'));
      await click("Step");
      check(select.textContent.includes("L3"), "level selection");
      await report("sandbox, four levels and L3 selection");
      // Controls menu: press-to-assign, save, then restore the prior bindings exactly.
      const stored = localStorage.getItem("fieldlab.controls.v2");
      await click("Controls");
      check(one("dialog.controls")?.open, "controls menu");
      one('[aria-label^="Shoot: K"]').click();
      await wait("listening", () => button("Press a key…"));
      document.body.dispatchEvent(
        new KeyboardEvent("keydown", { code: "KeyU", bubbles: true }),
      );
      await wait("assigned", () => one('[aria-label^="Shoot: U"]'));
      await click("Save controls");
      check(
        JSON.parse(localStorage.getItem("fieldlab.controls.v2")).keys.fire ===
          "KeyU",
        "saved binding",
      );
      check((await invoke("info")).project.human === 0, "driver unchanged");
      if (stored === null) localStorage.removeItem("fieldlab.controls.v2");
      else localStorage.setItem("fieldlab.controls.v2", stored);
      await click("Close");
      check(!one("dialog.controls").open, "menu closed");
      await report("controls menu assigned, saved and restored a key");
      await overlay(false);
      await click("3D");
      await overlay(true);
      const camera = one('[aria-label="3D camera"]');
      for (const mode of ["follow0", "first5", "station3", "top", "orbit"]) {
        check((await choose(camera, mode)) === 20, "camera menu");
        await wait(mode, () => one("canvas")?.dataset.camera === mode);
        await report("camera " + mode);
      }
      const before = one("canvas").toDataURL();
      Array.from(document.querySelectorAll("label"))
        .find((l) => l.textContent.trim() === "CAD")
        .querySelector("input")
        .click();
      await wait("STEP", () => one("canvas")?.toDataURL() !== before, 250);
      check(!one(".alert:not(.success)"), "no runtime errors");
      await report("STEP toggle changed paused pixels");
      await open("Home");
      await click("Run a full match");
      // The referee sheet offers "Return a piece" only once a piece is seated.
      const returnForm = () => one('[data-testid="ref-return"]');
      await wait("seated piece", () => returnForm(), 600);
      await click("Pause");
      // Returning a piece lives in Setup's referee tools sheet.
      await click("Referee tools");
      check(one('dialog.modal[open]'), "referee tools sheet");
      const snap = async () =>
        (
          await window.__TAURI_INTERNALS__.invoke("frame", {
            epoch: (await invoke("info")).epoch,
            input: {
              x: 0,
              y: 0,
              turn: 0,
              intake: false,
              fire: false,
              place: false,
              climb: false,
            },
            sample: null,
          })
        ).snap;
      const seated = await snap();
      await click("Return a piece");
      const form = returnForm();
      const station = Number(form.querySelector("select").value);
      check(seated.removable.includes(station), "selected slot is seated");
      const name = initial.project.season.stations[station].id;
      const side = initial.project.season.stations[station].side;
      await click("Return piece to field");
      await wait(
        "removed",
        async () => !(await snap()).removable.includes(station),
      );
      const after = await snap();
      const credit = after.score[side] - seated.score[side];
      check(credit < 0, "score debited");
      check(after.tick === seated.tick, "paused");
      check(!one(".alert:not(.success)"), "no removal error");
      await report(`dislodged ${name} ${credit} at tick ${after.tick}`);
      await report("PASS");
      return;
    }
    check(initial.tags.tags.length === 32, "tag count");
    await click("Learn the simulator");
    await wait("lesson", () => one('[data-testid="lesson"]'));
    await open("Test");
    await wait("comparison", () => one('[aria-label="Variant value"]:enabled'));
    const variant = one('[aria-label="Variant value"]');
    Object.getOwnPropertyDescriptor(
      HTMLInputElement.prototype,
      "value",
    ).set.call(variant, "2");
    variant.dispatchEvent(new Event("input", { bubbles: true }));
    await click("Run and save both");
    await wait("saved", () => one('[data-testid="comparison"]'));
    await click("Exit lesson");
    await wait("restored", async () => !(await invoke("info")).lesson);
    check(
      JSON.stringify(initial.project) ===
        JSON.stringify((await invoke("info")).project),
      "restore",
    );
    await open("Test");
    await wait("reopen comparison", () => one('[data-testid="new-experiment"]'));
    await report("range lesson, two runs saved and reopened, restored project");
    // One robot's points as designed and with each driver preset, through the same wizard.
    await click("New experiment");
    const wizard = one('dialog[data-testid="wizard"]');
    const next = async () => {
      const b = () => Array.from(wizard.querySelectorAll("button")).find((x) => x.textContent.trim() === "Next");
      await wait("next step", () => b() && !b().disabled);
      b().click();
      await sleep(100);
    };
    const kind = Array.from(wizard.querySelectorAll("label.kind")).find((l) => l.textContent.includes("Driver range"));
    kind.querySelector("input").click();
    await next();
    const labelled = (text) => Array.from(wizard.querySelectorAll("label")).find((l) => l.textContent.trim().startsWith(text));
    await choose(labelled("Play").querySelector('[role="combobox"]'), "Solo");
    await next();
    wizard.querySelector("button.seed-pick").click();
    typeInto(wizard.querySelector('[aria-label="Name"]'), "Walkthrough range");
    await next();
    await click("Run in the background");
    await wait("range running", () => one('[data-testid="job"]')?.textContent.includes("Walkthrough range"));
    await wait("range finished", () => one('[data-testid="result"][data-order="Single"]'), 6000);
    const saved = (await invoke("experiment_list")).find((r) => r.name === "Walkthrough range");
    const range = await invoke("experiment_open", { id: saved.id });
    check(saved.order === "Single" && range.verified && range.record.levels.length === 4, "stored range");
    const cells = Array.from(document.querySelectorAll(".range-levels tbody tr")).map((r) => Number(r.querySelector("td").textContent));
    check(JSON.stringify(cells) === JSON.stringify(range.record.levels.map((l) => Math.round(l.baseline.stats.mean))), "range shown as stored " + cells);
    await click("Back to field");
    await wait("history button", () => one('[data-testid="history"]'));
    one('[data-testid="history"]').click();
    await sleep(100);
    check(one('[data-testid="history-sheet"]').textContent.includes("Driver range"), "range in history");
    one('[data-testid="history-sheet"] [aria-label="Close sheet"]').click();
    await report("driver range " + cells.join(" ") + " saved and listed");
    await open("Season");
    check(
      document.querySelectorAll("aside article").length ===
        initial.validation.coverage.length,
      "coverage rows",
    );
    await click("Check edits without applying");
    await wait("preview", () =>
      document.body.innerText.includes("Preview · CAD aligned"),
    );
    const bad = structuredClone(initial.project.season);
    bad.cad_offset[0] += 0.1;
    const preview = await invoke("preview_registration", bad);
    check(
      preview.registration.state === "failed" && !preview.playable,
      "invalid preview",
    );
    check(
      (await invoke("info")).validation.registration.state === "aligned",
      "unchanged alignment",
    );
    await report(
      "32 tags aligned, rejected 100 mm preview, active project unchanged",
    );
    await click("Export validation report…");
    await wait("validation export", () =>
      one(".alert")?.textContent.includes("report exported"),
    );
    await report("coverage " + initial.validation.coverage.length);
    // The page shows the engine's advice on the open game, and the Library shows the same.
    const advice = initial.validation.advice;
    check(Array.isArray(advice), "validation carries advice");
    const shown = () => Array.from(document.querySelectorAll(".advice-groups > li")).filter((l) => l.closest("aside, .library") && l.isConnected);
    const whole = () => shown().map((l) => l.textContent).join(" ");
    check(advice.every((a) => whole().includes(a.text)), "every piece of advice on the Rules page");
    await open("Overview");
    await wait("advice in the library", () => one(".game-advice"));
    check(advice.every((a) => one(".game-advice").textContent.includes(a.text)), "every piece of advice in the Library");
    const read = await invoke("season_advice", initial.project.package);
    check(read.valid && JSON.stringify(read.advice) === JSON.stringify(advice), "advice read without opening the game");
    await report("advice " + advice.length + " on the Rules page and in the Library");
    await open("Robots");
    // Metric keeps the typed kilograms exact for the mass assertions.
    await click("m · cm · kg");
    let configured;
    const slots = initial.project.season.robots.length;
    check(slots === 6, "six slots");
    for (let i = slots - 1; i >= 0; --i) {
      const id = initial.project.season.robots[i].id;
      const chip = () => one(`[aria-label="Robot ${id}"]`);
      await wait("robot chip", () => chip() && !chip().disabled);
      chip().click();
      await wait("selected robot", () => chip().getAttribute("aria-pressed") === "true");
      await sleep(80);
      // Apply is disabled when nothing changed, so skip robots already at the target.
      if ((await invoke("info")).project.season.robots[i].profile.mass === 53 + i) {
        configured = await invoke("info");
        continue;
      }
      // The weight lives on the Frame tab, typed only once the parts estimate is switched off.
      await click("Frame");
      const estimate = one('[role="switch"][aria-label="Estimate weight"]');
      if (estimate?.getAttribute("aria-checked") === "true") estimate.click();
      await wait("mass field", () => one("input[name=mass]"));
      typeInto(one("input[name=mass]"), String(53 + i));
      configured = await apply("Apply to " + id);
      check(
        configured.project.season.robots[i].profile.mass === 53 + i,
        "mass edit " + i,
      );
    }
    // Units persist in the app's WebKit storage, which a temporary HOME does not isolate.
    await click("ft · in · lb");
    await report("all six profiles configured");
    await open("Autos");
    const s = configured.project.season;
    const [x, y] = s.robots[0].start;
    const canvas = one("canvas");
    // The pending-edit banner can resize the canvas after adding a point.
    const project = (px, py) => {
      const rect = canvas.getBoundingClientRect();
      const scale = Math.min(
        (canvas.clientWidth - 44) / s.field[0],
        (canvas.clientHeight - 44) / s.field[1],
      );
      return {
        bubbles: true,
        clientX: rect.left + rect.width / 2 + (px - s.field[0] / 2) * scale,
        clientY: rect.top + rect.height / 2 + (s.field[1] / 2 - py) * scale,
      };
    };
    const point = project(x - 0.65, y);
    canvas.dispatchEvent(
      new PointerEvent("pointerdown", { ...point, buttons: 1 }),
    );
    canvas.dispatchEvent(new PointerEvent("pointerup", point));
    await wait("point", () => one('[aria-label="Point 1 action"]'));
    const drag = (from,to) => {
      canvas.dispatchEvent(new PointerEvent("pointerdown", { ...from, buttons: 1 }));
      canvas.dispatchEvent(new PointerEvent("pointermove", { ...to, buttons: 1 }));
      canvas.dispatchEvent(new PointerEvent("pointerup", to));
    };
    const displaced = project(x - 0.65, y - 0.25);
    const pointY = () => Number(one('[aria-label="Point 1 y"]').value);
    drag(project(x - 0.65, y), displaced);
    await sleep(150);
    await report("drag y " + pointY() + " expected " + (y - 0.25));
    await wait("drag waypoint", () => Math.abs(pointY() - y + 0.25) < 0.05);
    drag(displaced, project(x - 0.65, y));
    await wait("restore waypoint", () => Math.abs(pointY() - y) < 0.05);
    await choose(one('[aria-label="Point 1 action"]'), "Fire");
    const changed = await apply("Apply auto & reset");
    const route = changed.project.season.robots[0].route;
    check(
      route.length === 1 &&
        route[0].action === "Fire" &&
        Math.abs(route[0].x - x + 0.65) < 0.05,
      "route edit",
    );
    async function saveFile(label) {
      await click(label);
      await wait(
        label,
        () => one(".alert")?.textContent.includes("Saved locally"),
        400,
      );
      one(".alert").click();
      await wait("message cleared", () => !one(".alert"));
    }
    await saveFile("Export…");
    await open("Overview");
    await saveFile("Export file…");
    await saveFile("Export folder…");
    for (const label of ["Open file…", "Open folder…"]) {
      await openGame("Practice field");
      const copy = await apply(label);
      check(
        JSON.stringify(copy.project) === JSON.stringify(changed.project),
        label,
      );
      await report(label + " matched all settings");
    }
    await openGame(initial.project.package);
    await open("Autos");
    const restored = await apply("Import & reset…");
    check(
      JSON.stringify(restored.project.season.robots[0].route) ===
        JSON.stringify(route),
      "route import",
    );
    await report("route file restored");
    await open("Overview");
    await apply("Open file…");
    await click("Save");
    await wait("project written", async () => (await invoke("info")).hasSave);
    await report("edited mass and saved route " + JSON.stringify(route));
    const speed = Array.from(document.querySelectorAll('[role="combobox"]')).find(
      (el) => el.textContent.trim() === "1×",
    );
    await choose(speed, "2×");
    await wait("speed", () => speed.textContent.trim() === "2×");
    await click("Run bots");
    let milestone = 0;
    await wait(
      "full match",
      async () => {
        const tick = Number(document.body.innerText.match(/tick (\d+)/)?.[1]);
        if (tick >= milestone) {
          await report("match tick " + tick + " speed " + speed.textContent.trim());
          milestone += 2000;
        }
        return one(".scoreboard").textContent.includes("FINAL");
      },
      3000,
    );
    await open("Results");
    await wait("final results", () =>
      one("aside h3")?.textContent.includes("Final"),
    );
    await click("Export JSON…");
    await wait("result export", () =>
      one(".alert")?.textContent.includes("Results exported"),
    );
    await report("results written");
    await open("Overview");
    one('aside input[name="name"]').value = "walkthrough";
    await click("Save under this name");
    await wait("named project", () => button("Save over"));
    await openGame("Practice field");
    const reopened = await apply("Open last quick save");
    check(
      JSON.stringify(changed.project) === JSON.stringify(reopened.project),
      "reopen",
    );
    await report("project reloaded");
    await click("Delete walkthrough");
    await wait("project removed", () => !button("Save over"));
    await report("named project created and removed");
    const plan = one("canvas");
    const pixels = plan
      .getContext("2d")
      .getImageData(0, 0, plan.width, plan.height).data;
    check(
      pixels.some((v, i) => i % 4 === 3 && v > 0),
      "plan blank",
    );
    async function overlay(three) {
      const toggle = Array.from(document.querySelectorAll("label"))
        .find((l) => l.textContent.trim() === "Tags")
        .querySelector("input");
      const ready = () =>
        one("canvas") && (!three || one("canvas").dataset.rendered === "true");
      if (!toggle.checked) {
        toggle.click();
        await sleep(250);
      }
      await wait("initial overlay", ready);
      await report("reading " + (three ? "3D" : "2D") + " buffer");
      const before = one("canvas").toDataURL();
      toggle.click();
      await wait(
        "overlay off",
        () =>
          ready() && !toggle.checked && one("canvas").toDataURL() !== before,
      );
      const off = one("canvas").toDataURL();
      toggle.click();
      await wait(
        "overlay on",
        () => ready() && toggle.checked && one("canvas").toDataURL() !== off,
      );
      await report((three ? "3D" : "2D") + " tag toggle changed paused pixels");
    }
    await overlay(false);
    await click("3D");
    await report("entered 3D");
    await overlay(true);
    await click("2D");
    await click("Run bots");
    await click("3D");
    await wait("camera", () => one('[aria-label="3D camera"]'));
    const camera = one('[aria-label="3D camera"]');
    await wait("3D draw", () => one("canvas")?.dataset.rendered === "true");
    for (const choice of ["follow1", "first3", "station5", "top", "orbit"]) {
      check((await choose(camera, choice)) === 20, "camera menu");
      await wait(choice, () => one("canvas")?.dataset.camera === choice);
      await report("camera " + choice);
    }
    await click("2D");
    await click("Pause");
    await apply("Reset");
    // The tick readout left the page; the engine's own snapshot says where the match is.
    await wait("reset", async () => {
      const input = { x: 0, y: 0, turn: 0, intake: false, fire: false, place: false, climb: false };
      const frame = await window.__TAURI_INTERNALS__.invoke("frame", { epoch: (await invoke("info")).epoch, input, sample: null });
      return frame.snap.tick === 0;
    });
    await report("PASS");
  } catch (e) {
    await report("FAIL " + String(e));
  }
})();
