// Home's first steps and saved question in the real desktop app, on the synthetic range season.
// Injected by tests/getting_started.py, which launches the app twice with the same HOME: the
// first launch finishes the four steps, the second sets up the question the first one saved.
const invoke = (op, data = null) => window.__TAURI_INTERNALS__.invoke("command", { op, data });
const report = (data) => invoke("walkthrough", data);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const visible = (el) => el.getClientRects().length > 0;
const label = (b) => (b.getAttribute("aria-label") || b.textContent || "").trim().replace(/\s+/g, " ");
const find = (text) => { const all = Array.from(document.querySelectorAll("button")).filter(visible); return all.find((b) => label(b) === text) || all.find((b) => label(b).includes(text)); };
const until = async (name, fn, n = 300) => { for (let i = 0; i < n; i++) { const v = fn(); if (v) return v; await sleep(100); } throw Error(name + " timed out"); };
const click = async (text) => { const b = await until("button " + text, () => find(text)); if (b.disabled) throw Error("disabled " + text); b.click(); await sleep(500); };
const id = (x) => document.querySelector(`[data-testid="${x}"]`);
const press = async (x) => { const b = await until(x, () => id(x)); if (b.disabled) throw Error("disabled " + x); b.click(); await sleep(500); };
const type = async (name, value) => {
  const i = await until("field " + name, () => Array.from(document.querySelectorAll("input,textarea")).filter(visible).find((x) => ((x.closest("label")?.textContent || "") + (x.getAttribute("aria-label") || "")).includes(name)));
  Object.getOwnPropertyDescriptor(Object.getPrototypeOf(i), "value").set.call(i, String(value));
  i.dispatchEvent(new Event("input", { bubbles: true }));
  await sleep(300);
};
const check = (ok, what) => { if (!ok) throw Error("check failed: " + what); return report("OK " + what); };
// The runner takes a screenshot at each of these.
const shot = async (name) => { await report("SHOT " + name); await sleep(1500); };
const text = () => document.body.innerText;
const stored = () => JSON.parse(localStorage.getItem("fieldlab-start-v1"));
const robot = async () => (await invoke("info")).project.season.robots[0].profile;

async function first() {
  await until("steps", () => id("start"));
  await check(text().includes("0 of 4 done"), "a new user sees four open steps");
  await shot("1-first-launch");

  await press("start-score");
  await click("Drive B1 now");
  const hold = (code, on) => window.dispatchEvent(new KeyboardEvent(on ? "keydown" : "keyup", { code, bubbles: true }));
  window.dispatchEvent(new Event("focus"));
  // Right on the 2D field is straight ahead: over the one loose piece, then shoot at the basket behind it.
  hold("ShiftLeft", true);
  hold("KeyD", true);
  for (let i = 0; !(await invoke("events")).some((e) => e.kind === "Pickup"); i++) {
    if (i > 80) throw Error("no pickup");
    await sleep(50);
  }
  hold("KeyD", false);
  hold("KeyR", true);
  hold("KeyK", true);
  await until("score", () => stored().done.score, 300);
  for (const k of ["ShiftLeft", "KeyR", "KeyK"]) hold(k, false);
  await check(true, "scoring while driving finishes step one");
  await click("Pause");

  await press("nav-Home");
  await press("start-build");
  await click("Save as archetype");
  await type("Archetype name", "Our robot");
  // The top bar has a Save too.
  document.querySelector("form.save button.primary").click();
  await sleep(500);
  await check(stored().done.build, "saving a build finishes step two");
  await click("Apply to B1");

  await press("nav-Home");
  await press("start-compare");
  await check(text().includes("New value for B"), "step three opens on the value to type");
  await type("New value for B", 9);
  await shot("2-first-comparison");
  await click("Next");
  await click("Next");
  await until("plan", () => find("Run in the background") && !find("Run in the background").disabled);
  await click("Run in the background");
  await until("result", () => stored().done.compare, 600);
  await check(stored().last.verdict, "a finished comparison finishes step three: " + stored().last.verdict);
  await shot("3-result");
  await press("onward");
  await check(text().includes("3 of 4 done") && id("start-picker"), "the last step offers questions");
  await shot("4-pick");
  id("start-picker").querySelector("button").click();
  await sleep(500);
  await check(text().includes("Saved for next time"), "the question is saved");
  await press("usage");
  await shot("5-usage");
}

async function second() {
  await until("saved question", () => id("start-next"));
  // Pretend the question was saved a day earlier; the clock itself is not changed.
  if (!sessionStorage.getItem("aged")) {
    sessionStorage.setItem("aged", "1");
    const s = stored();
    const d = new Date(Date.now() - 864e5);
    const y = [d.getFullYear(), String(d.getMonth() + 1).padStart(2, "0"), String(d.getDate()).padStart(2, "0")].join("-");
    s.next.day = y;
    s.usage.days = [y, ...s.usage.days];
    // The first launch ran on this robot; give the saved setup a speed the default does not have.
    s.next.setup.project.season.robots[0].profile.speed = 2.25;
    window.addEventListener("pagehide", () => localStorage.setItem("fieldlab-start-v1", JSON.stringify(s)));
    location.reload();
    return false;
  }
  await check(text().includes("Pick up where you left off"), "a relaunch opens on the saved question");
  await shot("6-next-day");
  await check((await robot()).speed !== 2.25, "the app itself opened the default robot");
  await click("Set it up");
  // One loose piece scores the same at any intake speed, so the question is about another setting.
  await type("New value for B", 5);
  await click("Next");
  await click("Next");
  await until("plan", () => find("Run in the background") && !find("Run in the background").disabled);
  await check((await robot()).speed === 2.25, "setting it up brings back the robot it was asked about");
  await shot("7-ready");
  await click("Run in the background");
  await until("result", () => stored().usage.returned, 900);
  await check(stored().last.seeds === 10 && !stored().next && stored().usage.ran === 1, "the return counts once and clears the question");
  await press("onward");
  await check(text().includes("What do you want to test next?"), "Home asks for the next question");
  await shot("8-ask-again");
}

// The second launch loads the page twice; only the last load reports.
(stored()?.done.next ? second() : first())
  .then((done) => done !== false && report("PASS"))
  .catch((e) => report("FAIL " + e.message + " | " + text().slice(0, 600).replace(/\n+/g, " | ")));
