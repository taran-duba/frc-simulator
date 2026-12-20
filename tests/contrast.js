// Look script for tests/look.py: walks the main pages with the dark theme forced and lists text whose
// contrast with its effective background is below WCAG AA. Output: contrast-<page>.txt per page.
(async () => {
  const invoke = (op, data = null) => window.__TAURI_INTERNALS__.invoke("command", { op, data });
  const report = (data) => invoke("walkthrough", data);
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const one = (s) => document.querySelector(s);
  const THEME = window.__CONTRAST_THEME__ || "dark";
  const parse = (c) => {
    let m = c.match(/rgba?\(([^)]+)\)/);
    if (m) {
      const p = m[1].split(/[ ,/]+/).filter(Boolean).map(Number);
      return [p[0], p[1], p[2], p.length > 3 ? p[3] : 1];
    }
    m = c.match(/color\(srgb ([^)]+)\)/);
    if (m) {
      const p = m[1].split(/[ /]+/).filter(Boolean).map(Number);
      return [p[0] * 255, p[1] * 255, p[2] * 255, p.length > 3 ? p[3] : 1];
    }
    return null;
  };
  const over = (top, base) => {
    const a = top[3];
    return [0, 1, 2].map((i) => top[i] * a + base[i] * (1 - a)).concat(1);
  };
  const lum = ([r, g, b]) => {
    const f = (v) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
    return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
  };
  const ratio = (a, b) => {
    const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p);
    return (x + 0.05) / (y + 0.05);
  };
  // Effective background: stack opaque-ish layers up the tree; a gradient counts as its solid stop.
  const background = (el) => {
    const layers = [];
    for (let e = el; e; e = e.parentElement) {
      const cs = getComputedStyle(e);
      let c = parse(cs.backgroundColor);
      if (cs.backgroundImage !== "none") {
        const stops = [...cs.backgroundImage.matchAll(/rgba?\([^)]+\)|color\(srgb [^)]+\)/g)].map((m) => parse(m[0])).filter((s) => s && s[3] > 0.5);
        if (stops.length) c = over(stops[0], c || [0, 0, 0, 0]);
      }
      if (c && c[3] > 0) layers.push(c);
      if (c && c[3] >= 1) break;
    }
    let base = parse(getComputedStyle(document.documentElement).backgroundColor) || [20, 20, 22, 1];
    if (base[3] < 1) base = [20, 20, 22, 1];
    return layers.reduceRight((acc, l) => over(l, acc), base);
  };
  const hex = (c) => "#" + c.slice(0, 3).map((v) => Math.round(v).toString(16).padStart(2, "0")).join("");
  const path = (el) => {
    const parts = [];
    for (let e = el; e && e !== document.body && parts.length < 4; e = e.parentElement) {
      parts.push(e.tagName.toLowerCase() + (e.className && typeof e.className === "string" ? "." + e.className.trim().split(/\s+/).join(".") : ""));
    }
    return parts.join(" < ");
  };
  const audit = () => {
    const seen = new Map();
    for (const el of document.querySelectorAll("body *")) {
      if (!el.getClientRects().length || el.closest("svg, canvas, [aria-hidden=true]")) continue;
      const own = [...el.childNodes].filter((n) => n.nodeType === 3 && n.textContent.trim()).map((n) => n.textContent.trim()).join(" ");
      const value = el instanceof HTMLInputElement && !["checkbox", "radio", "range"].includes(el.type) ? el.value : "";
      const text = own || value;
      if (!text) continue;
      const cs = getComputedStyle(el);
      if (cs.visibility === "hidden" || cs.display === "none") continue;
      let fg = parse(cs.webkitTextFillColor) || parse(cs.color);
      if (!fg) continue;
      let op = 1;
      for (let e = el; e; e = e.parentElement) op *= Number(getComputedStyle(e).opacity);
      const bg = background(el);
      fg = over([fg[0], fg[1], fg[2], fg[3] * op], bg);
      const px = parseFloat(cs.fontSize);
      const large = px >= 24 || (px >= 18.66 && Number(cs.fontWeight) >= 700);
      const r = ratio(fg, bg);
      if (r >= (large ? 3 : 4.5)) continue;
      const key = path(el) + hex(fg) + hex(bg);
      const dis = el.matches(":disabled, [aria-disabled=true]") || !!el.closest(":disabled");
      if (!seen.has(key)) seen.set(key, `${r.toFixed(2)}${dis ? " (disabled)" : ""}  fg ${hex(fg)}  bg ${hex(bg)}  ${px}px  "${text.slice(0, 40)}"  ${path(el)}`);
    }
    return [...seen.values()].sort((a, b) => parseFloat(a) - parseFloat(b));
  };
  const scan = async (name) => {
    document.documentElement.dataset.theme = THEME;
    await sleep(300);
    const rows = audit();
    await report({ file: "contrast-" + name + ".txt", text: rows.join("\n") || "none" });
    await report(`${name}: ${rows.length} below AA`);
  };
  const nav = (id) => one(`[data-testid="nav-${id}"]`);
  const go = async (job, page) => {
    if (job && nav(job) && !nav(job).disabled) nav(job).click();
    await sleep(400);
    if (page && nav(page) && !nav(page).disabled) nav(page).click();
    await sleep(700);
  };
  const button = (text) => [...document.querySelectorAll("button")].find((b) => b.getClientRects().length && (b.textContent.trim() === text || b.getAttribute("aria-label") === text));
  try {
    for (let i = 0; i < 100 && !nav("Home") && !one(".brand"); i++) await sleep(100);
    await sleep(1500);
    document.documentElement.dataset.theme = THEME;
    await scan("home");
    button("Drive a robot")?.click();
    await sleep(800);
    await scan("setup");
    // Edited state: nudge every slider and number box on each Build step, then scan and dump a changed box.
    const set = (input, v) => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(input, String(v));
      input.dispatchEvent(new Event(input.type === "range" ? "change" : "input", { bubbles: true }));
      input.dispatchEvent(new Event("input", { bubbles: true }));
    };
    await go("build", "Robots");
    const steps = [...document.querySelectorAll(".steps button")];
    for (let i = 0; i < Math.max(steps.length, 1); i++) {
      document.querySelectorAll(".steps button")[i]?.click();
      await sleep(500);
      for (const r of document.querySelectorAll('.spec input[type="range"]')) set(r, Number(r.min) + (Number(r.max) - Number(r.min)) * 0.8);
      for (const n of document.querySelectorAll(".spec .numbox input:not(:disabled)")) set(n, Number(n.value || 1) * 1.37 + 0.1);
      await sleep(500);
      const ch = document.querySelector(".numbox.changed input");
      if (ch) {
        const c = getComputedStyle(ch);
        await report(`changed numbox: color ${c.color} fill ${c.webkitTextFillColor} bg ${c.backgroundImage.slice(0, 80)} opacity ${c.opacity} disabled ${ch.disabled}`);
      }
      await scan("edited-" + i);
    }
    for (const [job, page] of [["drive", "Simulator"], ["drive", "Results"], ["build", "Robots"], ["build", "Autos"], ["compare", "Test"], ["project", "Overview"], ["project", "Season"]]) {
      await go(job, page);
      await scan((page || job).toLowerCase());
    }
    // Library sheets and the add-a-game sheet.
    await go("project", "Overview");
    for (const label of ["Add a game", "Add game"]) {
      if (button(label)) {
        button(label).click();
        await sleep(600);
        await scan("add-game");
        document.querySelector("dialog[open] .close, dialog[open] button[aria-label=Close]")?.click();
        break;
      }
    }
    // Sheets and menus that only exist once opened: click every visible button that opens one, scan, close.
    await go("drive", "Simulator");
    const seenSheets = new Set();
    for (let round = 0; round < 40; round++) {
      const b = [...document.querySelectorAll("button, summary")].find((x) => x.getClientRects().length && !x.disabled && !x.closest("dialog") && !seenSheets.has(x.textContent.trim() || x.getAttribute("aria-label")) && /…|\.\.\.|settings|Referee|Field state|Run|History|Help|Keys|Calibrat|coverage|Rule|Tools|Options|Add/i.test(x.textContent + (x.getAttribute("aria-label") || "")));
      if (!b) break;
      seenSheets.add(b.textContent.trim() || b.getAttribute("aria-label"));
      b.click();
      await sleep(500);
      if (document.querySelector("dialog[open]")) {
        await scan("sheet-" + [...seenSheets].pop().replace(/\W+/g, "-").slice(0, 30));
        document.querySelector("dialog[open]")?.close?.();
        document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
        await sleep(300);
      }
    }
    await report("LOOK DONE");
  } catch (e) {
    await report("LOOK FAIL " + e);
  }
})();
