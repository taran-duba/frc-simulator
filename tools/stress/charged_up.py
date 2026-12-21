#!/usr/bin/env python3
"""Writes a SYNTHETIC stress probe shaped like FRC 2023 Charged Up, to test whether the season
vocabulary can express a game the engine was not built around.

Not an official season: no CAD, no tag layout, no manual hash, rough dimensions from public
descriptions of the game, unchecked against drawings. Never draw conclusions about 2023 from it.

Two outputs show the two ways a kickoff draft can go:

    python3 tools/stress/charged_up.py --strict  > work/stress/charged-up-strict.json
    python3 tools/stress/charged_up.py --sandbox > work/stress/charged-up-sandbox.json

--strict declares what the vocabulary cannot do (a tilting charge station, links of three
adjacent nodes) as required Unsupported, the way the kit tells an author to, so validation
refuses it. --sandbox is plan B from docs/KICKOFF_REVIEW.md: the same game with those rules
scored by a person (Manual) and the station held level (Approximate), clearly labeled.
"""
import json
import sys

L, W = 16.54, 8.02
STRICT = "--strict" in sys.argv


def mx(p):
    """Charged Up mirrors left to right across the centre line (x)."""
    return [round(L - p[0], 3)] + list(p[1:])


def nodes(side):
    """27 nodes per grid: 9 columns, rows low (hybrid), mid and high. Cone columns are 1, 3, 4,
    6, 7, 9 (counted from the wall); cube columns 2, 5, 8. Rough positions."""
    out = []
    for c in range(9):
        y = round(0.51 + c * 0.559, 3)
        cube = c in (1, 4, 7)
        for row, (x, z_cone, z_cube, auto, tele) in enumerate([
            (1.18, 0.10, 0.10, 3, 2),
            (0.80, 0.87, 0.60, 4, 3),
            (0.36, 1.17, 0.90, 6, 5),
        ]):
            kind = "cube" if cube else "cone"
            if row == 0:
                kind = "any"
            p = [x, y, z_cube if cube else z_cone]
            if side == 1:
                p = mx(p)
            node = {
                "id": f"n{side}_{c}_{row}",
                "label": ["Low node", "Mid node", "High node"][row],
                "side": side,
                "kind": "Place",
                "center": p,
                "tolerance": 0.5,
                "lift": 0,
                "points": tele,
                "phase_points": {"auto": auto},
                "phases": ["auto", "teleop", "endgame"],
            }
            if kind != "any":
                node["piece_type"] = kind
            else:
                # The vocabulary gives a station one piece type; hybrid nodes take both in the
                # game. Split them: even columns take cones, odd columns cubes.
                node["piece_type"] = "cone" if c % 2 == 0 else "cube"
            out.append(node)
    return out


def robot(rid, side, y, role):
    start = [2.2, y, 0.0]
    if side == 1:
        start = [round(L - 2.2, 3), y, 3.14159]
    return {
        "id": rid,
        "side": side,
        "start": start,
        "preload": 1,
        "preload_type": "cone",
        "route": [],
        "allowed_pieces": ["cone", "cube"],
        "profile": {
            "drive": "Swerve",
            "size": [0.84, 0.84, 0.9],
            "mass": 60,
            "speed": 4.2,
            "accel": 5.5,
            "yaw_rate": 5.0,
            "grip": 1,
            "capacity": 1,
            "intake": 0.3,
            "pickup_ticks": 30,
            "outlet": [0.3, 0, 0.6],
            "launch": 3.0,
            "elevation": 0.3,
            "fire_ticks": 40,
        },
        "equipment": {
            "intake": True,
            "shooter": False,
            "place": True,
            "climb": True,
            "intake_edge": "Front",
            "transfer_ticks": 30,
            "elevation_spread": 0.0,
        },
        "arm": {"reach": 1.6, "height": 1.0, "lift": 0.3, "ticks": 90},
        "bot": {"role": role, "speed_scale": 0.9, "reaction_ticks": 8, "steering_noise": 0.02},
    }


def season():
    stations = nodes(0) + nodes(1)
    blocks = []
    for side in (0, 1):
        def place(p):
            return p if side == 0 else mx(p)
        # Grid body in front of the alliance wall (the nodes sit on and above it).
        blocks.append({"id": f"grid_{side}", "side": side, "center": place([0.7, 2.75, 0.05]),
                       "size": [1.4, 5.5, 0.1], "pitch": 0})
        # Charge station, held level: a 0.23 m deck with a ramp on each long side.
        blocks.append({"id": f"deck_{side}", "side": side, "center": place([3.9, 2.75, 0.115]),
                       "size": [1.2, 2.48, 0.23], "pitch": 0})
        for dx, pitch in [(-0.85, 0.42), (0.85, -0.42)]:
            blocks.append({"id": f"ramp_{side}_{'a' if dx < 0 else 'b'}", "side": side,
                           "center": place([round(3.9 + dx, 3), 2.75, 0.06]),
                           "size": [0.55, 2.48, 0.04], "pitch": pitch})
        # Climb stations take no phase_points (Place only), so auto and end of match are two
        # stations at the same spot, each assessed at the end of its own phase.
        for sid, phases, pts, at in [("auto", ["auto"], 12, "auto"), ("end", ["endgame"], 10, "settle")]:
            stations.append({
                "id": f"charge_{sid}_{side}",
                "label": "Charge station",
                "side": side,
                "kind": "Climb",
                "center": place([3.9, 2.75, 0.6]),
                "tolerance": 1.0,
                "lift": 0.23,
                "points": pts,
                "phases": phases,
                "group": f"charge_{side}",
                "assessment": {"phase": at, "clearance": 0.2, "slots": 3},
            })
    cones = [[7.07, y, 0.165] for y in (0.92, 4.58)] + [[L - 7.07, y, 0.165] for y in (0.92, 4.58)]
    cubes = [[7.07, y, 0.121] for y in (2.14, 3.36)] + [[L - 7.07, y, 0.121] for y in (2.14, 3.36)]
    rules = []
    for side in (0, 1):
        community = {"min": [0, 0, 0], "max": [4.9, 5.5, 3]}
        if side == 1:
            community = {"min": [L - 4.9, 0, 0], "max": [L, 5.5, 3]}
        rules.append({"id": f"mobility_{side}", "source": "Mobility", "on": "RobotEnter",
                      "when": {"All": [{"Phase": "auto"}, {"RobotSide": side},
                                       {"Not": {"Inside": community}}]},
                      "effects": [{"Award": 3}], "rearm": 6000})
    rules += [
        {"id": "rp_win", "source": "Ranking points", "on": "Finish", "when": "Winning", "effects": [{"Rank": 2}]},
        {"id": "rp_tie", "source": "Ranking points", "on": "Finish", "when": "Tied", "effects": [{"Rank": 1}]},
    ]
    coverage = [
        {"source": "Field", "status": "Approximate", "required": True,
         "impact": "Probe field 16.54 x 8.02 m: grid floor, charge station and nodes only. No CAD, barriers, cable protector or loading zone structures."},
        {"source": "Game pieces", "status": "Approximate", "required": True,
         "impact": "Cones are hollow tubes 0.33 m long (the vocabulary has no cone shape, so a tipped cone rolls like a pipe). Cubes are 0.12 m spheres. Upright versus tipped cone pickup is not modelled."},
        {"source": "Nodes", "status": "Approximate", "required": True,
         "impact": "27 nodes per grid as Place stations with auto and teleop values. Hybrid nodes accept both pieces in the game; a station takes one type, so they alternate cone and cube."},
        {"source": "Mobility", "status": "Approximate", "required": True,
         "impact": "3 points the first time a robot leaves its community in auto, instead of judging the bumpers at the end of auto."},
        {"source": "Ranking points", "status": "Automatic", "required": True, "impact": "2 for a win, 1 for a tie."},
        {"source": "Fouls", "status": "Unsupported", "required": False,
         "impact": "Contact, zone and over-extension fouls are left out of the probe."},
    ]
    if STRICT:
        coverage += [
            {"source": "Charge station", "status": "Unsupported", "required": True,
             "impact": "The station is a seesaw: docked means touching it, engaged means level with every robot on it. The vocabulary has no hinged or tilting bodies, so engagement cannot be judged."},
            {"source": "Links", "status": "Unsupported", "required": True,
             "impact": "5 points for each run of three adjacent scored nodes in a row. Rules count entries but not adjacency, so links cannot be counted."},
            {"source": "Sustainability and activation bonuses", "status": "Unsupported", "required": True,
             "impact": "Both depend on links or engagement."},
        ]
    else:
        coverage += [
            {"source": "Charge station", "status": "Approximate", "required": True,
             "impact": "SANDBOX: the station is a fixed level deck. A robot that climbs onto it scores the engaged value (12 in auto, 10 at the end), so docked-but-not-level is never scored and tipping is never modelled."},
            {"source": "Links", "status": "Manual", "required": True,
             "impact": "SANDBOX: not counted by the engine. A referee adds 5 per link with Fix the score."},
            {"source": "Sustainability and activation bonuses", "status": "Manual", "required": True,
             "impact": "SANDBOX: judged by hand from links and the charge station."},
        ]
    return {
        "version": 1,
        "id": "charged-up-probe",
        "revision": "strict1" if STRICT else "sandbox1",
        "manual": "SYNTHETIC stress probe shaped like FRC 2023 Charged Up. Not an official season; rough dimensions, no CAD."
        + ("" if STRICT else " LIMITED SANDBOX: charge station and links are not modelled."),
        "variant": "synthetic",
        "field": [L, W],
        "cad_offset": [0, 0, 0],
        "cad_rotation": [0, 0, 0],
        "blocks": blocks,
        "targets": [],
        "stations": stations,
        "sources": [
            {"id": f"substation_{side}_{kind}", "label": "Substation", "side": side, "piece_type": kind,
             # One outlet per piece type: a shared outlet stays blocked by the first piece.
             "stock": 20,
             "outlet": [L - 1.6 if side == 0 else 1.6, 6.2 if kind == "cube" else 7.0, 0.4],
             "velocity": [-1.5, 0, 0] if side == 0 else [1.5, 0, 0], "interval": 600,
             "phases": ["teleop", "endgame"], "open": True}
            for side in (0, 1) for kind in ("cone", "cube")
        ],
        "phases": [
            {"id": "auto", "ticks": 1500, "control": "Auto", "active": "Both", "count_entries": True},
            {"id": "teleop", "ticks": 10500, "control": "Drive", "active": "Both", "count_entries": False},
            {"id": "endgame", "ticks": 3000, "control": "Drive", "active": "Both", "count_entries": False},
            {"id": "settle", "ticks": 300, "control": "Coast", "active": "Both", "count_entries": False},
        ],
        "robots": [robot(f"B{i+1}", 0, y, r) for i, (y, r) in enumerate([(0.9, "Scorer"), (2.75, "Hybrid"), (4.6, "Scorer")])]
        + [robot(f"R{i+1}", 1, y, r) for i, (y, r) in enumerate([(0.9, "Scorer"), (2.75, "Hybrid"), (4.6, "Scorer")])],
        "piece": {"id": "cone", "radius": 0.105, "mass": 0.65, "friction": 0.8, "bounce": 0.1,
                  "color": "#f2c200", "spawns": cones, "tube": {"length": 0.33, "bore": 0.03}},
        "extra_pieces": [{"id": "cube", "radius": 0.12, "mass": 0.08, "friction": 0.9, "bounce": 0.2,
                          "color": "#7b3fbf", "spawns": cubes}],
        "rules": rules,
        "coverage": coverage,
    }


if __name__ == "__main__":
    if not ("--strict" in sys.argv or "--sandbox" in sys.argv):
        sys.exit("pass --strict or --sandbox")
    print(json.dumps(season(), indent=1))
