// Look script for tests/look.py: runs the bots for a while and captures the field mid-match in 2D and 3D.
(async () => {
  const invoke = (op, data = null) => window.__TAURI_INTERNALS__.invoke("command", { op, data });
  const report = (data) => invoke("walkthrough", data);
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const button = (text) => Array.from(document.querySelectorAll("button")).find((b) => b.getClientRects().length && (b.textContent.trim() === text || b.querySelector(":scope > b")?.textContent.trim() === text));
  const shot = async (name) => {
    await sleep(500);
    await report({ file: name + ".png.txt", text: document.querySelector(".stage canvas").toDataURL("image/png") });
  };
  try {
    for (let i = 0; i < 150 && !button("Run a full match"); i++) await sleep(100);
    button("Run a full match").click();
    await sleep(1000);
    // Fixed waits: a hidden window has no visible tick to read and slow timers.
    for (const [name, wait] of [["auto", 12000], ["teleop", 30000]]) {
      await sleep(wait);
      button("Pause")?.click();
      await shot("2d-" + name);
      button("3D").click();
      await sleep(7000);
      await shot("3d-" + name);
      button("2D").click();
      await sleep(300);
      (button("Run bots") ?? button("Run") ?? button("Resume"))?.click();
    }
    await report({ file: "match.txt", text: document.body.innerText });
    await report("LOOK DONE");
  } catch (e) {
    await report("LOOK FAIL " + e.message);
  }
})();
