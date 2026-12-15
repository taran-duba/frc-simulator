"""Evaluate sustained gameplay samples. Cold/cached imports are measured separately."""
import json
from pathlib import Path
import re
import sys


def assess(reports, peak_kib, refresh_hz=0):
    failures = []
    refresh = refresh_hz if refresh_hz and refresh_hz > 0 else 0
    # Owner amendment 2026-12-15: mean >= min(60, 0.99 x measured refresh); unknown refresh is strict 60.
    minimum = min(60, 0.99 * refresh) if refresh else 60
    if not reports or reports[-1]["total"] < 1800:
        failures.append("less than 30 minutes of completed matches")
    if not 0 < peak_kib * 1024 < 4_000_000_000:
        failures.append("missing peak RSS or at least 4 GB")
    if len({(r["ledger"], r["config"], r["seed"]) for r in reports}) != 1:
        failures.append("inconsistent configuration, seed or ledger")
    if [r["match"] for r in reports] != list(range(1, len(reports) + 1)):
        failures.append("missing or duplicated match reports")

    for view in ("2D", "3D"):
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
        for r in runs:
            sample=r["render"]
            label=f"{view} match {r['match']}"
            if sample.get("hidden") != 0 or sample.get("lost") != 0:
                failures.append(f"{label} hidden, lost or unknown samples")
            if sample.get("max_poll_ms",float("inf"))>1000 or sample["polls"]<sample["seconds"]:
                failures.append(f"{label} incomplete polling")
            if view=="3D" and sample.get("mesh_frames",0)<sample["frames"]*.95:
                failures.append(f"{label} insufficient STEP draws")
            if sample["seconds"]<=0 or abs(r["tick"]/100/sample["seconds"]-1)>.05:
                failures.append(f"{label} outside 5% of real time")
            if r.get("pieces")!=504 or r.get("robots")!=6:
                failures.append(f"{label} incomplete reference load")
        medians = [s.get("median_fps") for s in samples]
        lows = [s.get("p01_fps") for s in samples]
        if None in medians or None in lows:
            # A match with no frame intervals reports null; fail cleanly instead of crashing.
            failures.append(f"{view} missing median_fps or p01_fps")
        else:
            median = sorted(medians)[len(medians) // 2]
            print(f"{view} median_fps {median:.2f}, worst p01_fps {min(lows):.2f}, refresh_hz {refresh or 'unknown'}, threshold {minimum:.2f}")
            # Capped at 60: the app may pace at 60 on a faster panel, where the mean rule is strict 60 anyway.
            if refresh and median < 0.97 * min(60, refresh):
                failures.append(f"{view} median {median:.2f} FPS below 0.97 x refresh {refresh}")
        if fps < minimum:
            failures.append(f"{view} {fps:.3f} FPS below {minimum:.2f} sustained FPS")
        if hz < 60:
            failures.append(f"{view} below 60 ticks/s")
    if failures:
        raise ValueError(", ".join(failures))


def parse(log):
    """Return (reports, peak_kib, refresh_hz). Identical repeated METRIC lines (error tails) collapse."""
    reports = []
    for line in log.splitlines():
        if line.startswith("METRIC "):
            report = json.loads(line[7:])
            if report not in reports:  # compares parsed content, so reformatted JSON still dedupes
                reports.append(report)
    peaks = re.findall(r"peak_kib[= ](\d+)", log)
    refresh = re.findall(r"^refresh_hz=(\d+(?:\.\d+)?)\s*$", log, re.M)
    return reports, max(map(int, peaks), default=0), float(refresh[0]) if refresh else 0


if __name__ == "__main__":
    reports, peak, refresh = parse(Path(sys.argv[1]).read_text())
    try:
        assess(reports, peak, refresh)
    except ValueError as error:
        sys.exit(str(error))
