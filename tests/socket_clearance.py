"""Find physical counterexamples in simultaneous tube placements in an event log.

Sample the wall interior of each seated tube in the coordinate frame of every
nearby seated tube. A witness is sufficient to reject the draft. Absence of
sampled intersections is not a proof of clearance.
"""
import json
import math
import sys
from pathlib import Path

def frame(station):
    socket = station["socket"]
    c, s = math.cos(socket["yaw"]), math.sin(socket["yaw"])
    t, u = math.cos(socket["tilt"]), math.sin(socket["tilt"])
    return ((c*t, s*t, -u), (-s, c, 0), (c*u, s*u, t))

def witness(a, b, pieces):
    p, q = (pieces[x.get("piece_type")] for x in (a,b))
    mid = (p["radius"] + p["tube"]["bore"]) / 2
    half = p["tube"]["length"] / 2
    origin = [x-y for x,y in zip(a["center"], b["center"])]
    if math.dist(a["center"], b["center"]) > (
        math.hypot(half, p["radius"]) + math.hypot(q["tube"]["length"]/2, q["radius"])
    ):
        return False
    left, right = frame(a), frame(b)
    for j in range(12):
        angle = math.tau*j/12
        for k in range(-19,20):
            local = (mid*math.cos(angle), mid*math.sin(angle), k*half/20)
            delta = [origin[i]+sum(v*axis[i] for v,axis in zip(local,left)) for i in range(3)]
            x,y,z = [sum(v*d for v,d in zip(axis,delta)) for axis in right]
            # Inside even the inscribed wall of the twelve tangent segments.
            if abs(z)<q["tube"]["length"]/2 and q["tube"]["bore"]/math.cos(math.pi/12)<math.hypot(x,y)<q["radius"]:
                return True
    return False

def audit(season, events):
    stations = {s["id"]:s for s in season.get("stations") or [] if s.get("socket")}
    pieces = {p["id"]:p for p in [season["piece"], *(season.get("extra_pieces") or [])]}
    pieces[None] = season["piece"]
    occupied = {}
    conflicts = []
    for event in events:
        op, _, name = event["kind"].partition(" ")
        if op in ("Dislodged", "Settle"):
            raise ValueError("Use an uninterrupted bot match without referee edits")
        if op != "Place" or name not in stations:
            continue
        a = stations[name]
        if not pieces[a.get("piece_type")].get("tube"):
            continue
        for b in occupied.values():
            if witness(a,b,pieces) or witness(b,a,pieces):
                conflicts.append((event["tick"],name,b["id"]))
        occupied[name] = a
    assert occupied, "no seated tubes observed"
    print(len(occupied), "occupied,", len(conflicts), "intersections", conflicts)
    return bool(conflicts)

if __name__ == "__main__":
    raise SystemExit(int(audit(*(json.loads(Path(f).read_text()) for f in sys.argv[1:]))))
