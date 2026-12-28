"""Finish Home's first steps in the real desktop app, relaunch it and resume the saved question.

Needs a walkthrough build: `cargo build --release -p desktop --features walkthrough`.
Runs in an isolated HOME on the synthetic range season. On Linux without a display it uses
xvfb-run. Pass a directory to save screenshots there (Linux, needs ImageMagick).
"""
import os
import platform
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

root = Path(__file__).resolve().parent.parent
app = root / "target/release/desktop"
assert app.exists(), "build the desktop app with --features walkthrough first"
if platform.system() == "Linux" and not os.environ.get("DISPLAY"):
    # One display for the app and the screenshots.
    os.execvp("xvfb-run", ["xvfb-run", "-a", "-s", "-screen 0 1440x900x24", sys.executable, *sys.argv])
out = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 and shutil.which("import") else None
if out:
    out.mkdir(parents=True, exist_ok=True)
with tempfile.TemporaryDirectory() as tmp:
    home = Path(tmp)
    (home / ".walkthrough").touch()
    env = dict(os.environ, HOME=str(home), FIELDLAB_WALKTHROUGH=str(home),
               FIELDLAB_WALK_SCRIPT=str(root / "tests/getting_started.js"))
    for launch in ("first", "second"):
        log = home / f"{launch}.log"
        shots = set()
        with log.open("w") as stream:
            child = subprocess.Popen([str(app)], env=env, stdout=stream, stderr=stream, cwd=root)
            try:
                for _ in range(480):
                    time.sleep(0.25)
                    data = log.read_text(errors="replace")
                    for line in data.splitlines():
                        if line.startswith("WALK SHOT ") and line not in shots:
                            shots.add(line)
                            if out:
                                time.sleep(0.4)
                                subprocess.run(["import", "-window", "root", str(out / (line[10:] + ".png"))], check=True)
                    if child.poll() is not None or "WALK FAIL" in data or "WALK PASS" in data:
                        break
            finally:
                if child.poll() is None:
                    child.terminate()
                    child.wait(timeout=15)
        data = log.read_text(errors="replace")
        print(f"{launch} launch\n" + "\n".join(l for l in data.splitlines() if l.startswith("WALK")))
        assert "WALK PASS" in data, f"{launch} launch failed"
print("Getting started passed")
