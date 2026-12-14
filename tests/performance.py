"""Evaluate sustained gameplay samples. Cold/cached imports are measured separately."""
import json
from pathlib import Path
import re
import sys


def assess(reports, peak_kib):
    failures = []
    if not reports or reports[-1]["total"] < 1800:
        failures.append("less than 30 minutes of completed matches")
    if not 0 < peak_kib * 1024 < 4_000_000_000:
        failures.append("missing peak RSS or at least 4 GB")
    if len({(r["ledger"], r["config"], r["seed"]) for r in reports}) != 1:
        failures.append("inconsistent configuration, seed or ledger")
    if [r["match"] for r in reports] != list(range(1, len(reports) + 1)):
        failures.append("missing or duplicated match reports")

    for view, minimum in (("2D", 60), ("3D", 30)):
        runs = [r for r in reports if r["render"]["view"] == view]
        if not runs:
            failures.append(f"no {view} matches")
            continue
        samples = [r["render"] for r in runs]
        seconds = sum(s["seconds"] for s in samples)
        if seconds <= 0:
            failures.append(f"invalid {view} timing")
            continue
        # Include stalls and periods with no callbacks in the denominator.
        fps = sum(s["frames"] for s in samples) / seconds
        hz = sum(r["tick"] for r in runs) / seconds
        print(f"{view} {len(runs)} matches, {seconds:.2f} s, {fps:.3f} FPS, {hz:.3f} ticks/s")
        if any(not s["frames"] or not s["polls"] for s in samples):
            failures.append(f"{view} missing rendering samples")
        if fps < minimum:
            failures.append(f"{view} below {minimum} sustained FPS")
        if hz < 60:
            failures.append(f"{view} below 60 ticks/s")
    if failures:
        raise ValueError(", ".join(failures))


if __name__ == "__main__":
    log = Path(sys.argv[1]).read_text()
    reports = [json.loads(line[7:]) for line in log.splitlines() if line.startswith("METRIC ")]
    peaks = re.findall(r"peak_kib[= ](\d+)", log)
    try:
        assess(reports, max(map(int, peaks), default=0))
    except ValueError as error:
        sys.exit(str(error))
