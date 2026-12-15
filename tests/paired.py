"""Matched B1 speed experiment, using the declared-delivery reference package."""
import json
from pathlib import Path
import subprocess
import tempfile

cli = Path("target/release/bundle/macos/Fieldlab FRC.app/Contents/Resources/frc-sim")
base = json.loads(Path("work/draft14/season.json").read_text())
assert base["robots"][0]["id"] == "B1"
assert base["robots"][0]["profile"]["speed"] == 4
with tempfile.TemporaryDirectory(dir="work") as d:
    for seed in (42, 43):
        for speed in (4, 3):
            season = json.loads(json.dumps(base))
            season["robots"][0]["profile"]["speed"] = speed
            definition = Path(d) / f"speed-{seed}-{speed}.json"
            definition.write_text(json.dumps(season))
            ledger = definition.with_suffix(".events")
            report = json.loads(subprocess.check_output([
                cli, "smoke", "--definition", definition, "--seed", str(seed), "--events", ledger
            ]))
            events = json.loads(ledger.read_text())
            assert report["completed"] and report["conserved"] and report["tick"] == 16600
            assert report["pieces"] == 504 and report["robots"] == 6
            assert report["score"] == [
                sum(e["delta"] for e in events if e["side"] == side) for side in (0, 1)
            ]
            points = sum(e["delta"] for e in events if e["robot"] == 0
                         and e["side"] == base["robots"][0]["side"] and e["delta"] > 0
                         and e["kind"].startswith(("Entry ", "Place ", "Climb ")))
            print(json.dumps({"seed": seed, "speed": speed, "points": points,
                              "score": report["score"], "config": report["config"],
                              "ledger": report["ledger"]}), flush=True)
