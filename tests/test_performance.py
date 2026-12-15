"""Unit tests for the G13 checker. Run: python3 tests/test_performance.py"""
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).parent))
from performance import assess, parse


def report(n, view, fps, median=60.0, seconds=150.0):
    return {"match": n, "ledger": "l", "config": "c", "seed": 42, "tick": round(seconds * 100), "total": seconds * n,
            "pieces": 504, "robots": 6, "render": {"view": view, "frames": fps * seconds, "seconds": seconds, "polls": 4000,
            "max_poll_ms": 50, "hidden": 0, "lost": 0, "mesh_frames": fps * seconds if view == "3D" else 0,
            "median_fps": median, "p01_fps": 50.0}}


def reports(fps2, fps3, median=60.0, count=12):
    return [report(i + 1, "2D" if i % 2 == 0 else "3D", fps2 if i % 2 == 0 else fps3, median) for i in range(count)]


def fails(rs, refresh=0, peak=1_000_000):
    try:
        assess(rs, peak, refresh)
    except ValueError as error:
        return str(error)


def test_strict_boundary():
    assert fails(reports(60, 60)) is None
    assert "2D" in fails(reports(59.99, 60))
    assert "3D" in fails(reports(60, 59.99))
    assert fails(reports(30, 30))  # old 3D minimum of 30 no longer passes


def test_refresh_relative():
    assert fails(reports(59.4, 59.4), refresh=60) is None
    assert "2D" in fails(reports(59.39, 60), refresh=60)
    assert "3D" in fails(reports(60, 59.39), refresh=60)
    assert fails(reports(60, 60, median=120), refresh=120) is None
    assert fails(reports(59.99, 60, median=120), refresh=120)  # capped at 60, not 0.99 x 120
    assert fails(reports(59.4, 59.4), refresh=0)  # missing refresh is strict 60
    assert fails(reports(55, 55), refresh=55) is None  # 0.99 x 55 = 54.45
    assert "median" in fails(reports(60, 60, median=50), refresh=60)  # refresh not what the panel paces at
    assert fails(reports(60, 60, median=60), refresh=120) is None  # app paced at 60 on a 120 Hz panel still passes
    assert "median" in fails(reports(60, 60, median=58), refresh=120)
    assert "median" in fails(reports(55, 55, median=53), refresh=55)  # 0.97 x 55 = 53.35


def test_structure():
    rs = reports(60, 60)
    assert "missing or duplicated" in fails(rs[:1] + rs[:1] + rs[2:])
    assert "missing or duplicated" in fails(rs[:5] + rs[6:])
    assert "30 minutes" in fails(reports(60, 60, count=11))


def test_parse():
    line = "METRIC " + json.dumps(report(1, "2D", 60))
    reports_, peak, refresh = parse("refresh_hz=120\n" + line + "\n" + line.replace(": ", ":") + "\npeak_kib=7\n")
    assert len(reports_) == 1 and peak == 7 and refresh == 120
    assert parse("peak_kib=1")[2] == 0
    twice = report(1, "2D", 60); twice["tick"] += 1  # same match number, different content stays a duplicate
    assert len(parse(line + "\nMETRIC " + json.dumps(twice))[0]) == 2


def test_saved_log_rejected():
    log = Path(__file__).parent.parent / "evidence/remediation/foreground14.log"
    reports_, peak, refresh = parse(log.read_text())
    assert [r["match"] for r in reports_] == [1, 2, 3, 4]
    assert "30 minutes" in fails(reports_, refresh, peak)


def test_missing_median_fails_cleanly():
    rs = reports(60, 60)
    rs[0]["render"]["median_fps"] = None
    assert "missing median_fps" in fails(rs, refresh=60)
    del rs[1]["render"]["p01_fps"]
    assert "3D missing median_fps" in fails(rs)
    old = Path(__file__).parent.parent / "evidence/desktop-benchmark.log"  # has matches with null median_fps
    reports_, peak, refresh = parse(old.read_text())
    assert "missing median_fps" in fails(reports_, refresh, peak)


for name, fn in list(globals().items()):
    if name.startswith("test_"):
        fn()
        print("ok", name)
