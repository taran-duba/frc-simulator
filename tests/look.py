"""Open one installed package in the isolated walkthrough window, run a look script and save its captures.

usage: look.py PACKAGE_DIR SCRIPT.js OUT_DIR   (needs cargo build --release -p desktop --features walkthrough)
The script reports with invoke("command",{op:"walkthrough",data}): a string is logged, {file,text} is saved
(a canvas data URL in NAME.png.txt becomes NAME.png). It must end by reporting "LOOK DONE".
"""
import base64, os, subprocess, sys, tempfile, time
from pathlib import Path

package, script, out = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve(), Path(sys.argv[3])
out.mkdir(parents=True, exist_ok=True)
with tempfile.TemporaryDirectory(dir="work") as root:
    home = Path(root).resolve()
    (home / ".walkthrough").touch()
    env = dict(os.environ, HOME=str(home), FIELDLAB_WALKTHROUGH=str(home), FIELDLAB_WALK_SCRIPT=str(script))
    subprocess.run(["target/release/frc-sim", "install-season", "--package", str(package)], env=env, check=True, stdout=subprocess.DEVNULL)
    log = home / "test.log"
    with log.open("w") as stream:
        child = subprocess.Popen(["target/release/desktop"], env=env, stdout=stream, stderr=stream)
        try:
            for _ in range(600):
                time.sleep(0.5)
                data = log.read_text(errors="replace")
                if child.poll() is not None or "LOOK DONE" in data or "LOOK FAIL" in data:
                    break
        finally:
            if child.poll() is None:
                child.terminate()
                child.wait(timeout=15)
    print("\n".join(l for l in data.splitlines() if l.startswith("WALK ")))
    for f in home.iterdir():
        if f.name.endswith(".png.txt"):
            (out / f.name[:-4]).write_bytes(base64.b64decode(f.read_text().split(",", 1)[1]))
        elif f.suffix == ".txt":
            (out / f.name).write_text(f.read_text())
    assert "LOOK DONE" in data, "look script did not finish"
