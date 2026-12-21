"""Click through Compare, the builder and the calibration panel in the real desktop app.

Needs a walkthrough build: `cargo build --release -p desktop --features walkthrough`.
Runs in an isolated HOME on the synthetic range season, so it touches no saves. On Linux
without a display it uses xvfb-run. Native file dialogs are not exercised; see
docs/KICKOFF_REVIEW.md for the hand checks that remain.
"""
import json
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
with tempfile.TemporaryDirectory() as tmp:
    home = Path(tmp)
    (home / ".walkthrough").touch()
    env = dict(os.environ, HOME=str(home), FIELDLAB_WALKTHROUGH=str(home),
               FIELDLAB_WALK_SCRIPT=str(root / "tests/clickthrough.js"))
    cmd = [str(app)]
    if platform.system() == "Linux" and not os.environ.get("DISPLAY") and shutil.which("xvfb-run"):
        cmd = ["xvfb-run", "-a", "-s", "-screen 0 1440x900x24"] + cmd
    log = home / "clickthrough.log"
    records = home / ".fieldlab-frc/experiments"
    seen = {}
    with log.open("w") as stream:
        child = subprocess.Popen(cmd, env=env, stdout=stream, stderr=stream, cwd=root)
        try:
            for _ in range(600):
                time.sleep(0.5)
                data = log.read_text(errors="replace")
                # Check the record files on disk at each stage the script announces.
                for stage in ("saved", "renamed", "deleted"):
                    if f"WALK RECORD {stage}" in data and stage not in seen:
                        files = sorted(records.glob("*")) if records.exists() else []
                        seen[stage] = [p.name for p in files]
                if child.poll() is not None or "WALK FAIL" in data or "WALK PASS" in data:
                    break
        finally:
            if child.poll() is None:
                child.terminate()
                child.wait(timeout=15)
    data = log.read_text(errors="replace")
    print("\n".join(l for l in data.splitlines() if l.startswith("WALK")))
    print("Experiment records on disk:", json.dumps(seen))
    assert "WALK PASS" in data, "click-through failed"
    assert seen.get("saved"), "no experiment record written"
    assert seen.get("renamed") == seen["saved"], "rename should keep the same record files"
    assert seen.get("deleted") == [], "delete should remove the record from disk"
    print("Click-through passed")
