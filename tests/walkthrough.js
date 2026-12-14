// Included only in the isolated native walkthrough build.
(async () => {
  const invoke = (op, data = null) =>
    window.__TAURI_INTERNALS__.invoke("command", { op, data });
  const report = (data) => invoke("walkthrough", data);
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const one = (q) => document.querySelector(q);
  const button = (text) =>
    Array.from(document.querySelectorAll("button")).find(
      (b) => b.textContent.trim() === text,
    );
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
  try {
    await wait("initial field", () => one("canvas"));
    const initial = await invoke("info");
    if (initial.project.season.id === "reefscape-study") {
      check(initial.tags.tags.length === 22, "welded layout");
      await click("Projects");
      await click("Refresh seasons");
      await click("Simulate");
      await click("Drive B1 now");
      await click("Pause");
      const select = Array.from(document.querySelectorAll("label"))
        .find((l) => l.textContent.trim().startsWith("Placement level"))
        ?.querySelector("select");
      check(select?.options.length === 5, "placement options");
      select.selectedIndex = 3;
      select.dispatchEvent(new Event("change", { bubbles: true }));
      await click("Step");
      check(
        select.selectedOptions[0].textContent.includes("L3"),
        "level selection",
      );
      await report("sandbox, four levels and L3 selection");
      // Controls menu: press-to-assign, save, then restore the prior bindings exactly.
      const stored = localStorage.getItem("fieldlab.controls.v1");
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
        JSON.parse(localStorage.getItem("fieldlab.controls.v1")).keys.fire ===
          "KeyU",
        "saved binding",
      );
      check((await invoke("info")).project.human === 0, "driver unchanged");
      if (stored === null) localStorage.removeItem("fieldlab.controls.v1");
      else localStorage.setItem("fieldlab.controls.v1", stored);
      await click("Close");
      check(!one("dialog.controls").open, "menu closed");
      await report("controls menu assigned, saved and restored a key");
      await overlay(false);
      await click("3D");
      await overlay(true);
      const camera = one('[aria-label="3D camera"]');
      check(camera.options.length === 19, "camera menu");
      for (const mode of ["follow0", "first5", "station3", "orbit"]) {
        camera.value = mode;
        camera.dispatchEvent(new Event("change", { bubbles: true }));
        await wait(mode, () => one("canvas")?.dataset.camera === mode);
        await report("camera " + mode);
      }
      const before = one("canvas").toDataURL();
      Array.from(document.querySelectorAll("label"))
        .find((l) => l.textContent.trim() === "STEP")
        .querySelector("input")
        .click();
      await wait("STEP", () => one("canvas")?.toDataURL() !== before, 250);
      check(!one(".alert:not(.success)"), "no runtime errors");
      await report("STEP toggle changed paused pixels");
      // Test-only: accept the restart prompt instead of opening a modal.
      window.confirm = () => true;
      await click("Home");
      await click("Run a match");
      const summary = () =>
        Array.from(document.querySelectorAll("summary")).find(
          (s) => s.textContent.trim() === "Dislodged piece",
        );
      await wait("seated piece", () => summary(), 600);
      await click("Pause");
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
      summary().click();
      const form = summary().parentElement.querySelector("form");
      const station = Number(form.querySelector("select").value);
      check(seated.removable.includes(station), "selected slot is seated");
      const name = initial.project.season.stations[station].id;
      const side = initial.project.season.stations[station].side;
      form.querySelector("button").click();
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
    await click("Test a robot");
    await wait("comparison", () => one('[aria-label="Variant value"]:enabled'));
    const variant = one('[aria-label="Variant value"]');
    Object.getOwnPropertyDescriptor(
      HTMLInputElement.prototype,
      "value",
    ).set.call(variant, "2");
    variant.dispatchEvent(new Event("input", { bubbles: true }));
    await click("Run and save both");
    await wait("saved", () => one('[data-testid="comparison"]'));
    await click("Return to project");
    await wait("restored", async () => !(await invoke("info")).lesson);
    check(
      JSON.stringify(initial.project) ===
        JSON.stringify((await invoke("info")).project),
      "restore",
    );
    await click("Test a robot");
    await wait("reopen comparison", () => one('[data-testid="comparison"]'));
    await report("range lesson, two runs saved and reopened, restored project");
    await click("Seasons");
    check(
      document.querySelectorAll("aside article").length ===
        initial.validation.coverage.length,
      "coverage rows",
    );
    await click("Check definition without applying");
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
    await click("Robots");
    let configured;
    const slots = initial.project.season.robots.length;
    check(slots === 6, "six slots");
    for (let i = slots - 1; i >= 0; --i) {
      const select = one("aside select");
      select.value = String(i);
      select.dispatchEvent(new Event("change", { bubbles: true }));
      await wait(
        "selected robot",
        () => one("aside select").value === String(i),
      );
      await sleep(80);
      one("input[name=mass]").value = String(53 + i);
      configured = await apply("Apply changes and restart");
      check(
        configured.project.season.robots[i].profile.mass === 53 + i,
        "mass edit " + i,
      );
    }
    await report("all six profiles configured");
    await click("Autos");
    const s = configured.project.season;
    const [x, y] = s.robots[0].start;
    const canvas = one("canvas");
    const rect = canvas.getBoundingClientRect();
    const scale = Math.min(
      (canvas.clientWidth - 44) / s.field[0],
      (canvas.clientHeight - 44) / s.field[1],
    );
    const point = {
      bubbles: true,
      clientX: rect.left + rect.width / 2 + (x - 0.65 - s.field[0] / 2) * scale,
      clientY: rect.top + rect.height / 2 + (s.field[1] / 2 - y) * scale,
    };
    canvas.dispatchEvent(
      new PointerEvent("pointerdown", { ...point, buttons: 1 }),
    );
    canvas.dispatchEvent(new PointerEvent("pointerup", point));
    await wait("point", () => one("aside article select"));
    const action = one("aside article select");
    action.value = "Fire";
    action.dispatchEvent(new Event("change", { bubbles: true }));
    const changed = await apply("Apply route & reset");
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
    await click("Projects");
    await saveFile("Save a copy…");
    await saveFile("Export portable folder…");
    for (const label of ["Open project file…", "Open project folder…"]) {
      await apply("Synthetic range");
      const copy = await apply(label);
      check(
        JSON.stringify(copy.project) === JSON.stringify(changed.project),
        label,
      );
      await report(label + " matched all settings");
    }
    await apply(initial.project.package);
    await click("Autos");
    const restored = await apply("Import & reset…");
    check(
      JSON.stringify(restored.project.season.robots[0].route) ===
        JSON.stringify(route),
      "route import",
    );
    await report("route file restored");
    await click("Projects");
    await apply("Open project file…");
    await click("Save project");
    await wait("project written", async () => (await invoke("info")).hasSave);
    await report("edited mass and saved route " + JSON.stringify(route));
    const speed = Array.from(document.querySelectorAll("select")).find((el) =>
      Array.from(el.options).some((o) => o.text === "2×"),
    );
    speed.value = "2";
    speed.dispatchEvent(new Event("change", { bubbles: true }));
    await wait("speed", () => speed.value === "2");
    await click("Run bots");
    let milestone = 0;
    await wait(
      "full match",
      async () => {
        const tick = Number(document.body.innerText.match(/Tick (\d+)/)?.[1]);
        if (tick >= milestone) {
          await report("match tick " + tick + " speed " + speed.value);
          milestone += 2000;
        }
        return one(".score").textContent.includes("FINAL");
      },
      3000,
    );
    await click("Results");
    await wait("final results", () =>
      one("aside h3")?.textContent.includes("Final results"),
    );
    await click("Export JSON…");
    await wait("result export", () =>
      one(".alert")?.textContent.includes("Results exported"),
    );
    await report("results written");
    await click("Projects");
    one('aside input[name="name"]').value = "walkthrough";
    await click("Save current setup");
    await wait("named project", () => button("Replace"));
    await apply("Synthetic range");
    const reopened = await apply("Load saved project");
    check(
      JSON.stringify(changed.project) === JSON.stringify(reopened.project),
      "reopen",
    );
    await report("project reloaded");
    await click("Delete");
    await click("Confirm delete");
    await wait("project removed", () => !button("Replace"));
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
    check(camera.options.length === 19, "camera menu");
    await wait("3D draw", () => one("canvas")?.dataset.rendered === "true");
    for (const choice of ["follow1", "first3", "station5", "orbit"]) {
      camera.value = choice;
      camera.dispatchEvent(new Event("change", { bubbles: true }));
      await wait(choice, () => one("canvas")?.dataset.camera === choice);
      await report("camera " + choice);
    }
    await click("2D");
    await click("Pause");
    await apply("Reset");
    await wait("reset", () => document.body.innerText.includes("Tick 0 "));
    await report("PASS");
  } catch (e) {
    await report("FAIL " + String(e));
  }
})();
