#!/usr/bin/env python3
"""Writes a SYNTHETIC stress probe shaped like FRC 2023 Charged Up, to test whether the season
vocabulary can express a game the engine was not built around.

Not an official season: no CAD, no tag layout, no manual hash, rough dimensions from public
descriptions of the game, unchecked against drawings. Never draw conclusions about 2023 from it.

Two outputs show the two ways a kickoff draft can go:

    python3 tools/stress/charged_up.py --strict  > work/stress/charged-up-strict.json
    python3 tools/stress/charged_up.py --sandbox > work/stress/charged-up-sandbox.json

--strict models the whole game with the general vocabulary: the charge station is a hinged
block (a seesaw robots tip by driving on), docked and engaged are rules on OnBlock and Level,
bots park on it with a Park station, and links are a Runs effect over each grid row. It
validates and plays. --sandbox is plan B from docs/KICKOFF_REVIEW.md, kept as the example of a
draft whose hard parts are scored by a person (Manual) and the station held level
(Approximate), clearly labeled.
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
    start = [1.95, y, 0.0]
    if side == 1:
        start = [round(L - 1.95, 3), y, 3.14159]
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
            # Most of the mass sits low (drivetrain, battery); a 0.9 m box with its centre of mass
            # at mid-height goes over backwards driving onto a ramp.
            "com": [0, 0, -0.25],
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
        if STRICT:
            # Charge station: a 1.2 m deck on a pivot along its long axis (y), 0.2 m up, tipping
            # up to 15 degrees either way, with a ramp flap pinned to each edge whose far end
            # rests on the carpet, so the ramps follow the deck. Rough sizes, not from drawings.
            blocks.append({"id": f"charge_{side}", "side": side, "center": place([3.9, 2.75, 0.2]),
                           "size": [1.2, 2.48, 0.04], "pitch": 0,
                           "hinge": {"limit": 0.26, "mass": 30, "damping": 400}})
            for dx in (-1, 1):
                # A thin plate from the deck's top edge down to the carpet: a thick plate's end
                # is a step a chassis cannot climb.
                pitch = 0.263 * dx  # rises toward the deck from either side
                pivot = -dx * 0.4
                if side == 1:
                    pitch, pivot = -pitch, -pivot
                blocks.append({"id": f"ramp_{side}_{'a' if dx < 0 else 'b'}", "side": side,
                               "center": place([round(3.9 + dx * 0.986, 3), 2.75, 0.11]),
                               "size": [0.8, 2.48, 0.012], "pitch": round(pitch, 3),
                               "hinge": {"limit": 0.7, "mass": 25, "damping": 20,
                                         "pivot": [pivot, 0, 0], "to": f"charge_{side}"}})
            # Bots park in auto (one robot, on the centre line) and at the end (two side by side
            # along the pivot).
            stations.append({
                "id": f"park_auto_{side}", "label": "Charge station", "side": side, "kind": "Park",
                "center": place([3.9, 2.75, 0.3]), "spots": [place([3.9, 2.75, 0])[:2]],
                "tolerance": 1.0, "lift": 0, "points": 0, "phases": ["auto"],
            })
            stations.append({
                "id": f"park_end_{side}", "label": "Charge station", "side": side, "kind": "Park",
                "center": place([3.9, 2.75, 0.3]),
                "spots": [place([3.9, 2.27, 0])[:2], place([3.9, 3.23, 0])[:2]],
                "tolerance": 1.0, "lift": 0, "points": 0, "phases": ["endgame"],
            })
            continue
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
        if STRICT:
            deck = f"charge_{side}"
            docked = {"OnBlock": deck}
            level = {"Level": {"block": deck, "within": 0.044}}  # about 2.5 degrees
            # Judged per robot once each phase is over: auto at the end of auto, the endgame
            # after the settle period, the way referees wait for the field to come to rest.
            # Only one robot per alliance scores the station in auto: a counter closes it.
            for phase, d_pts, e_pts in [("auto", 8, 12), ("settle", 6, 10)]:
                first = [{"Not": {"CounterAtLeast": {"key": "auto_dock", "value": 1}}}] if phase == "auto" else []
                count = [{"Add": {"key": "auto_dock", "value": 1}}] if phase == "auto" else []
                rules.append({"id": f"engaged_{phase}_{side}", "source": "Charge station", "on": "RobotPhaseEnd",
                              "when": {"All": [{"Phase": phase}, {"RobotSide": side}, docked, level] + first},
                              "effects": [{"Award": e_pts}, {"Add": {"key": "charge", "value": e_pts}}] + count})
                rules.append({"id": f"docked_{phase}_{side}", "source": "Charge station", "on": "RobotPhaseEnd",
                              "when": {"All": [{"Phase": phase}, {"RobotSide": side}, docked, {"Not": level}] + first},
                              "effects": [{"Award": d_pts}, {"Add": {"key": "charge", "value": d_pts}}] + count})
            # Links: three neighbouring filled nodes in a row of the alliance's own grid.
            rows = [[f"n{side}_{c}_{row}" for c in range(9)] for row in range(3)]
            rules.append({"id": f"links_{side}", "source": "Links", "on": "PhaseEnd",
                          "when": {"All": [{"Phase": "settle"}, {"Side": side}]},
                          "effects": [{"Runs": {"rows": rows, "length": 3, "points": 5, "key": "links"}}]})
    rules += [
        {"id": "rp_win", "source": "Ranking points", "on": "Finish", "when": "Winning", "effects": [{"Rank": 2}]},
        {"id": "rp_tie", "source": "Ranking points", "on": "Finish", "when": "Tied", "effects": [{"Rank": 1}]},
    ]
    if STRICT:
        rules += [
            {"id": "rp_sustain", "source": "Sustainability and activation bonuses", "on": "Finish",
             "when": {"CounterAtLeast": {"key": "links", "value": 4}}, "effects": [{"Rank": 1}]},
            {"id": "rp_activate", "source": "Sustainability and activation bonuses", "on": "Finish",
             "when": {"CounterAtLeast": {"key": "charge", "value": 26}}, "effects": [{"Rank": 1}]},
        ]
    coverage = [
        {"source": "Field", "status": "Approximate", "required": True,
         "impact": "Probe field 16.54 x 8.02 m: grid floor, charge station and nodes only. No CAD, barriers, cable protector or loading zone structures."},
        {"source": "Game pieces", "status": "Approximate", "required": True,
         "impact": ("Cones are 0.33 m frustums standing on a 0.21 m base, cubes 0.24 m boxes (soft in the game, rigid here). Upright versus tipped cone pickup is not modelled: an intake takes either."
                    if STRICT else
                    "Cones are hollow tubes 0.33 m long, so a tipped cone rolls like a pipe. Cubes are 0.12 m spheres. Upright versus tipped cone pickup is not modelled.")},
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
            {"source": "Charge station", "status": "Approximate", "required": True,
             "impact": "A hinged deck (15 degrees each way, 30 kg, damped) that robots tip by driving on, with a ramp flap pinned to each edge and resting on the carpet. Docked is resting on the deck off the carpet; engaged is docked with the deck within 2.5 degrees of level, judged per robot at the end of auto and after the settle period. Bots park from the low end and lean toward the high end to balance it. Only the first robot judged in auto scores (a counter). Disabled robots have no brake, so a deck left tipped at the buzzer sheds them during the settle period. Not modelled: that every robot touching the station must be docked for engagement."},
            {"source": "Links", "status": "Automatic", "required": True,
             "impact": "5 points for each run of three neighbouring filled nodes in a row of the alliance's grid, counted at the end of the match (Runs effect)."},
            {"source": "Sustainability and activation bonuses", "status": "Approximate", "required": True,
             "impact": "1 ranking point for 4 or more links and 1 for 26 or more charge station points. Coopertition lowering the link threshold is not modelled."},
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
        "revision": "strict3" if STRICT else "sandbox1",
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
        # Strict: a cone is a frustum standing on its base, a cube a box. The sandbox keeps the
        # first pass's tube and sphere stand-ins.
        "piece": {"id": "cone", "radius": 0.105, "mass": 0.65, "friction": 0.8, "bounce": 0.1,
                  "color": "#f2c200", "spawns": cones,
                  **({"shape": {"Frustum": {"height": 0.33, "top_radius": 0.025}}} if STRICT
                     else {"tube": {"length": 0.33, "bore": 0.03}})},
        "extra_pieces": [{"id": "cube", "radius": 0.12, "mass": 0.08, "friction": 0.9, "bounce": 0.2,
                          "color": "#7b3fbf", "spawns": cubes,
                          **({"shape": {"Box": {"size": [0.24, 0.24, 0.24]}}} if STRICT else {})}],
        "rules": rules,
        "coverage": coverage,
    }


if __name__ == "__main__":
    if not ("--strict" in sys.argv or "--sandbox" in sys.argv):
        sys.exit("pass --strict or --sandbox")
    print(json.dumps(season(), indent=1))
