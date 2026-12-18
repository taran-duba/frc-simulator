// Look script for tests/look.py: captures the 2D and 3D field, the control bar and the side panel of the opened season.
(async () => {
  const invoke = (op, data = null) => window.__TAURI_INTERNALS__.invoke("command", { op, data });
  const report = (data) => invoke("walkthrough", data);
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const button = (text) => Array.from(document.querySelectorAll("button")).find((b) => b.getClientRects().length && (b.textContent.trim() === text || b.getAttribute("aria-label") === text || b.querySelector(":scope > b")?.textContent.trim() === text));
  const until = async (name, fn, n = 150) => {
    for (let i = 0; i < n; i++) {
      const v = fn();
      if (v) return v;
      await sleep(100);
    }
    throw Error(name + " timed out");
  };
  const shot = async (name) => {
    const c = await until("canvas", () => document.querySelector(".stage canvas"));
    await sleep(400);
    await report({ file: name + ".png.txt", text: c.toDataURL("image/png") });
  };
  const text = (name) => report({ file: name + ".txt", text: document.body.innerText });
  try {
    await until("app", () => button("Drive a robot"));
    button("Drive a robot").click();
    await sleep(600);
    await shot("2d-start");
    await text("setup");
    const label = (t) => Array.from(document.querySelectorAll("label")).find((l) => l.textContent.trim() === t)?.querySelector("input");
    (await until("3D", () => button("3D"))).click();
    await sleep(500);
    // The CAD arrives a moment after the view opens.
    await sleep(6000);
    await report("cad checked " + label("CAD")?.checked + " structures " + label("Structures")?.checked);
    await shot("3d-cad");
    if (label("CAD")?.checked) label("CAD").click();
    await shot("3d-colliders");
    button("2D").click();
    await sleep(300);
    const drive = Array.from(document.querySelectorAll("button")).find((b) => /^Drive .* now$/.test(b.textContent.trim()));
    if (drive) {
      drive.click();
      await sleep(1500);
      await report("controls: " + (document.querySelector(".keys-who")?.parentElement?.innerText ?? "").replace(/\s+/g, " "));
      await text("driving");
    }
    await report("LOOK DONE");
  } catch (e) {
    await text("failed").catch(() => {});
    await report("LOOK FAIL " + e.message);
  }
})();
