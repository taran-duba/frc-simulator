// Click-through of the desktop app's extension screens (Compare workspace, builder, calibration
// panel) on the synthetic range season. Injected by tests/clickthrough.py through
// FIELDLAB_WALK_SCRIPT into a walkthrough build with an isolated HOME. Native file dialogs
// (export, import, calibration profiles) cannot be driven from a script and are left to a person.
const invoke = (op, data = null) => window.__TAURI_INTERNALS__.invoke("command", { op, data });
const report = (data) => invoke("walkthrough", data);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const visible = (el) => el.getClientRects().length > 0;
const label = (b) => (b.getAttribute("aria-label") || b.textContent || "").trim().replace(/\s+/g, " ");
const buttons = () => Array.from(document.querySelectorAll("button")).filter(visible);
const find = (text) => buttons().find((b) => label(b) === text) || buttons().find((b) => label(b).includes(text));
const until = async (name, fn, n = 150) => { for (let i = 0; i < n; i++) { const v = fn(); if (v) return v; await sleep(100); } throw Error(name + " timed out"); };
const click = async (text, wait = 500) => { const b = await until("button " + text, () => find(text)); if (b.disabled) throw Error("disabled " + text); b.click(); await sleep(wait); };
const dump = async (tag) => {
  await report(tag + " TEXT " + document.body.innerText.slice(0, 2000).replace(/\n+/g, " | "));
  await report(tag + " BUTTONS " + buttons().map(label).join(" ; ").slice(0, 2500));
  await report(tag + " INPUTS " + Array.from(document.querySelectorAll("input,select,textarea")).filter(visible).map(i => (i.closest("label")?.textContent || i.getAttribute("aria-label") || i.name || i.type).trim().replace(/\s+/g," ").slice(0,40) + "=" + i.type).join(" ; ").slice(0, 2000));
};
const radio = async (text) => { const i = await until("radio " + text, () => Array.from(document.querySelectorAll("input[type=radio],input[type=checkbox]")).filter(visible).find((r) => (r.closest("label")?.textContent || "").replace(/\s+/g, " ").includes(text))); i.click(); await sleep(400); };
const sheet = () => document.querySelector("[role=dialog]") || document.body;
const sheetText = () => sheet().innerText.replace(/\n+/g, " | ").slice(0, 2500);
const sheetDump = async (tag) => {
  await report(tag + " SHEET " + sheetText());
  await report(tag + " SB " + Array.from(sheet().querySelectorAll("button")).filter(visible).map(label).join(" ; ").slice(0, 1500));
  await report(tag + " SI " + Array.from(sheet().querySelectorAll("input,select,textarea")).filter(visible).map(i => (i.closest("label")?.textContent || i.getAttribute("aria-label") || i.name || i.type).trim().replace(/\s+/g," ").slice(0,50) + "=" + i.type + (i.type==="radio"||i.type==="checkbox" ? (i.checked?"*":"") : ":" + i.value)).join(" ; ").slice(0, 2000));
};
const field = (text) => Array.from(document.querySelectorAll("input,textarea,select")).filter(visible).find((i) => ((i.closest("label")?.textContent || "") + " " + (i.getAttribute("aria-label") || "")).replace(/\s+/g, " ").includes(text));
const type = async (text, value) => {
  const i = await until("field " + text, () => field(text));
  const proto = i.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : i.tagName === "SELECT" ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, "value").set.call(i, String(value));
  i.dispatchEvent(new Event("input", { bubbles: true }));
  i.dispatchEvent(new Event("change", { bubbles: true }));
  await sleep(300);
};
const compareRun = async (seedsButton, name) => {
  await click("Compare", 1000);
  await click("New experiment", 1000);
  await radio("One setting");
  await click("Next", 800);
  await type("New value for B", 9);
  await click("Next", 800);
  await click(seedsButton, 400);
  await type("Question", "Does a slower top speed cost points?");
  await type("Name", name);
  await click("Next", 3000);
  await click("Run in the background", 300);
};
const step = (name) => report("STEP " + name);
const check = (ok, what) => { if (!ok) throw Error("check failed: " + what); return report("OK " + what); };
const speed = async () => (await invoke("info")).project.season.robots[0].profile.speed;

(async () => {
  try {
    await until("app", () => find("Compare one change"));

    await step("compare: one-setting experiment through the wizard, in the background");
    await compareRun("5quick look", "Clickthrough speed check");
    await until("result", () => /They score|favors|Inconclusive|No difference/i.test(document.body.innerText), 900);
    await check(document.body.innerText.includes("Clickthrough speed check"), "result opens under its name");
    await check(/AVG ROBOT POINTS/i.test(document.body.innerText), "result leads with the robot's own points");
    await report("RECORD saved");

    await step("compare: history rename and delete");
    await click("History", 1000);
    await check(sheet().innerText.includes("Clickthrough speed check"), "history lists the run");
    await click("Rename", 600);
    await type("Name", "Renamed by clickthrough");
    await click("Save name", 1200);
    await check(sheet().innerText.includes("Renamed by clickthrough"), "rename shows in history");
    await report("RECORD renamed");
    await click("Delete…", 800);
    await check(sheet().innerText.includes("Delete this experiment?"), "delete asks first");
    await click("Delete", 1500);
    await check(!document.body.innerText.includes("Renamed by clickthrough"), "deleted run leaves history");
    await report("RECORD deleted");

    await step("compare: cancel a 30-seed run");
    await click("Close sheet", 400).catch(() => {});
    await compareRun("30steadiest", "Clickthrough cancel");
    const cancel = buttons().find((b) => label(b) === "Cancel");
    if (cancel) {
      cancel.click();
      await until("stopped", () => /Cancelled:|Finished:/.test(document.body.innerText), 900);
      await report("CANCEL " + (/Cancelled:/.test(document.body.innerText) ? "cancelled" : "finished before the click landed"));
    } else {
      await report("CANCEL finished before the button could be pressed");
    }

    await step("builder: edit, switch tabs, apply");
    const before = await speed();
    await click("Build", 1500);
    await type("Top speed", 9);
    await click("Auto path", 800);
    await click("Robot", 800);
    await check(field("Top speed")?.value === "9", "an unapplied edit survives a tab switch");
    await click("Apply to B1", 2000);
    const after = await speed();
    await check(Math.abs(after - 9 * 0.3048) < 0.001 && Math.abs(before - after) > 0.01, `apply reaches the engine (${before} -> ${after} m/s)`);
    await click("Response model", 600);
    await check(buttons().some((b) => label(b) === "Force limited") || document.body.innerText.includes("Force limited"), "response model offers Force limited");

    await step("calibration panel opens");
    await click("Calibrate", 1500);
    for (const t of ["Import profile…", "Save empty template…", "Choose dataset and validate…"]) await check(!!find(t), "calibration offers " + t);
    await check(sheet().innerText.includes("Uncalibrated"), "calibration says the robot is uncalibrated");

    await report("PASS");
  } catch (e) {
    await report("FAIL " + e.message);
    await report("BODY " + document.body.innerText.replace(/\n+/g, " | ").slice(-1500));
  }
})();
