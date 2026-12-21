#!/usr/bin/env python3
"""Writes a SYNTHETIC stress probe shaped like FRC 2022 Rapid React, to test whether the season
vocabulary can express a game the engine was not built around.

This is not an official season. There is no CAD, no tag layout and no manual hash. Every
dimension is a rough figure for the probe (from public descriptions of the game, unchecked
against drawings) and every coverage entry says how the probe maps or fails to map the
mechanic. Use it to exercise the engine and the kit, never to draw conclusions about 2022.

    python3 tools/stress/rapid_react.py > work/stress/rapid-react-probe.json
"""
import json
import math
import pathlib

DEVELOPING = next(p["driver"] for p in json.loads(
    (pathlib.Path(__file__).resolve().parents[2] / "data" / "driver-presets.json").read_text())["presets"]
    if p["id"] == "developing")

L, W = 16.46, 8.23
CX, CY = L / 2, W / 2
CARGO_R = 0.1207  # 9.5 in ball


def mirror(p):
    """Rapid React is point symmetric about the field centre."""
    return [L - p[0], W - p[1]] + list(p[2:])


def cargo_spawns(side):
    # Eleven cargo of each colour start on the floor in a ring around the hub; rough positions.
    spots = []
    for i in range(6):
        a = math.radians(200 + i * 30 if side == 0 else 20 + i * 30)
        spots.append([round(CX + 3.2 * math.cos(a), 3), round(CY + 3.2 * math.sin(a), 3), CARGO_R + 0.001])
    return spots


def robot(rid, side, start, climber, role="Scorer"):
    x, y = start
    yaw = math.pi if side == 0 else 0.0
    r = {
        "id": rid,
        "side": side,
        "start": [x, y, yaw],
        "preload": 1,
        "route": [],
        "allowed_pieces": ["blue_cargo" if side == 0 else "red_cargo"],
        "preload_type": "blue_cargo" if side == 0 else "red_cargo",
        "profile": {
            "drive": "Swerve" if climber else "Differential",
            "size": [0.86, 0.86, 1.05],
            "mass": 62,
            "speed": 4.0,
            "accel": 5.5,
            "yaw_rate": 5.0,
            "grip": 1,
            "capacity": 2,
            "intake": 0.3,
            "pickup_ticks": 15,
            "outlet": [0.1, 0, 0.95],
            "launch": 8.0,
            "elevation": 1.1,
            "fire_ticks": 30,
        },
        "equipment": {
            "intake": True,
            "shooter": True,
            "place": False,
            "climb": climber,
            "intake_edge": "Front",
            "transfer_ticks": 20,
            "elevation_spread": 0.04,
        },
        "bot": {"role": role, "speed_scale": 0.9, "reaction_ticks": 8, "steering_noise": 0.02},
    }
    if climber:
        r["arm"] = {"reach": 0.9, "height": 1.3, "lift": 0.8, "ticks": 150, "stroke": 0.65}
    return r


def hangar(side):
    # Four rungs, rough heights from the public game description: 1.24, 1.53, 1.88 and 2.31 m,
    # worth 4, 6, 10 and 15, staggered about 0.6 m apart in plan. They share a `ladder`, so a
    # robot with arm.stroke climbs from one to the next and ends under the rung it is judged on.
    rungs = [("low", 1.24, 4), ("mid", 1.53, 6), ("high", 1.88, 10), ("traversal", 2.31, 15)]
    stations, blocks = [], []
    for i, (name, z, pts) in enumerate(rungs):
        p = [0.9 + i * 0.6, 7.0, z]
        if side == 1:
            p = mirror(p)
        sid = f"{name}_{'blue' if side == 0 else 'red'}"
        stations.append({
            "id": sid,
            "label": f"{name.capitalize()} rung",
            "side": side,
            "kind": "Climb",
            "center": [round(v, 3) for v in p],
            "tolerance": 0.6,
            # The robot's middle hangs 1.0 m below the bar it finishes on.
            "lift": round(max(0.05, z - 1.525), 3),
            "points": pts,
            "phases": ["endgame"],
            "group": "hangar_blue" if side == 0 else "hangar_red",
            "ladder": "hangar_blue" if side == 0 else "hangar_red",
            "assessment": {"phase": "settle", "clearance": 0.05, "slots": 3},
        })
        blocks.append({"id": f"bar_{sid}", "side": side, "center": [round(v, 3) for v in p],
                       "size": [0.06, 2.4, 0.06], "pitch": 0})
    return stations, blocks


def targets():
    out = []
    exits = []
    for dx, dy in [(1, 1), (1, -1), (-1, 1), (-1, -1)]:
        exits.append({"position": [round(CX + dx * 0.95, 3), round(CY + dy * 0.95, 3), 0.3],
                      "velocity": [round(dx * 1.2, 2), round(dy * 1.2, 2), 0.0]})
    for side, colour in [(0, "blue"), (1, "red")]:
        out.append({"id": f"upper_{colour}", "label": "Upper hub", "side": side,
                    "piece_type": f"{colour}_cargo", "center": [CX, CY, 2.64], "radius": 0.61,
                    "points": 2, "delay": 100, "sensor_ticks": 20, "outlets": exits})
        out.append({"id": f"lower_{colour}", "label": "Lower hub", "side": side,
                    "piece_type": f"{colour}_cargo", "center": [CX, CY, 1.04], "radius": 1.0,
                    "points": 1, "delay": 100, "sensor_ticks": 20, "outlets": exits})
    return out


def rules():
    r = []
    for side, colour in [(0, "blue"), (1, "red")]:
        r += [
            {"id": f"auto_upper_{colour}", "source": "Hub scoring", "on": "Entry",
             "when": {"All": ["Credited", {"Phase": "auto"}, {"Objective": f"upper_{colour}"}]},
             "effects": [{"Award": 2}]},
            {"id": f"auto_lower_{colour}", "source": "Hub scoring", "on": "Entry",
             "when": {"All": ["Credited", {"Phase": "auto"}, {"Objective": f"lower_{colour}"}]},
             "effects": [{"Award": 1}]},
        ]
    r.append({"id": "cargo_count", "source": "Cargo bonus", "on": "Entry", "when": "Credited",
              "effects": [{"Add": {"key": "cargo", "value": 1}}]})
    # Taxi: the robot first leaves its tarmac during auto. The real rule judges the bumpers at the
    # end of auto; this credits the first crossing of the tarmac edge.
    tarmac = {0: {"min": [5.3, 1.9, 0], "max": [8.23, 6.33, 3]}}
    tarmac[1] = {"min": [L - 8.23, W - 6.33, 0], "max": [L - 5.3, W - 1.9, 3]}
    for side in (0, 1):
        r.append({"id": f"taxi_{side}", "source": "Taxi", "on": "RobotEnter",
                  "when": {"All": [{"Phase": "auto"}, {"RobotSide": side},
                                   {"Not": {"Inside": tarmac[side]}}]},
                  "effects": [{"Award": 2}], "rearm": 6000})
    for side, colour in [(0, "blue"), (1, "red")]:
        for name, pts in [("low", 4), ("mid", 6), ("high", 10), ("traversal", 15)]:
            r.append({"id": f"hangar_{name}_{colour}", "source": "Hangar bonus", "on": "Climb",
                      "when": {"Objective": f"{name}_{colour}"},
                      "effects": [{"Add": {"key": "hangar", "value": pts}}]})
    r += [
        {"id": "rp_win", "source": "Ranking points", "on": "Finish", "when": "Winning", "effects": [{"Rank": 2}]},
        {"id": "rp_tie", "source": "Ranking points", "on": "Finish", "when": "Tied", "effects": [{"Rank": 1}]},
        {"id": "rp_cargo", "source": "Cargo bonus", "on": "Finish",
         "when": {"CounterAtLeast": {"key": "cargo", "value": 20}}, "effects": [{"Rank": 1}]},
        {"id": "rp_hangar", "source": "Hangar bonus", "on": "Finish",
         "when": {"CounterAtLeast": {"key": "hangar", "value": 16}}, "effects": [{"Rank": 1}]},
    ]
    return r


def season():
    hs_b, hb_b = hangar(0)
    hs_r, hb_r = hangar(1)
    blocks = [
        # Hub body under the upper opening; the lower opening is the ring around it.
        {"id": "hub", "center": [CX, CY, 1.7], "size": [1.2, 1.2, 1.2], "pitch": 0, "yaw": 0.785},
        *hb_b, *hb_r,
    ]
    starts_b = [(6.4, 3.1), (6.1, 4.1), (6.4, 5.1)]
    robots = [robot("B1", 0, starts_b[0], False), robot("B2", 0, starts_b[1], True, "Hybrid"),
              robot("B3", 0, starts_b[2], True)]
    robots += [robot(f"R{i+1}", 1, tuple(mirror(list(p))), c, role)
               for i, (p, c, role) in enumerate(zip(starts_b, [False, True, True], ["Scorer", "Hybrid", "Scorer"]))]
    piece = {"id": "blue_cargo", "radius": CARGO_R, "mass": 0.27, "friction": 0.7, "bounce": 0.35,
             "color": "#1f5fd6", "spawns": cargo_spawns(0)}
    red = dict(piece, id="red_cargo", color="#d62f2f", spawns=cargo_spawns(1))
    return {
        "version": 1,
        "id": "rapid-react-probe",
        "revision": "probe1",
        "manual": "SYNTHETIC stress probe shaped like FRC 2022 Rapid React. Not an official season; rough dimensions, no CAD.",
        "variant": "synthetic",
        "field": [L, W],
        "cad_offset": [0, 0, 0],
        "cad_rotation": [0, 0, 0],
        "blocks": blocks,
        "targets": targets(),
        "stations": hs_b + hs_r,
        "sources": [
            {"id": "terminal_blue", "label": "Terminal", "side": 0, "piece_type": "blue_cargo", "stock": 5,
             "outlet": [0.6, 0.6, 0.6], "velocity": [1.0, 1.0, 0], "interval": 400,
             "phases": ["teleop", "endgame"], "open": True},
            {"id": "terminal_red", "label": "Terminal", "side": 1, "piece_type": "red_cargo", "stock": 5,
             "outlet": [L - 0.6, W - 0.6, 0.6], "velocity": [-1.0, -1.0, 0], "interval": 400,
             "phases": ["teleop", "endgame"], "open": True},
        ],
        "phases": [
            {"id": "auto", "ticks": 1500, "control": "Auto", "active": "Both", "count_entries": True},
            {"id": "teleop", "ticks": 10500, "control": "Drive", "active": "Both", "count_entries": False},
            {"id": "endgame", "ticks": 3000, "control": "Drive", "active": "Both", "count_entries": False},
            {"id": "settle", "ticks": 500, "control": "Coast", "active": "Both", "count_entries": False},
        ],
        "robots": robots,
        "piece": piece,
        "extra_pieces": [red],
        "rules": rules(),
        "coverage": [
            {"source": "Field", "status": "Approximate", "required": True,
             "impact": "Probe field: 16.46 x 8.23 m with a hub box and hangar bars only. No CAD, guardrails, launch pads or terminals as structures."},
            {"source": "Hub scoring", "status": "Approximate", "required": True,
             "impact": "Upper hub is a 0.61 m disc at 2.64 m and lower hub a 1.0 m disc at 1.04 m around the hub body, so a ball must fall through the ring to count low. Credit goes by cargo colour through per-colour targets. Auto doubles each value through a rule. The real lower hub has four separate openings."},
            {"source": "Cargo", "status": "Approximate", "required": True,
             "impact": "Two ball types, one per alliance. Robots accept only their own colour; real robots could hold and eject the other colour."},
            {"source": "Cargo return", "status": "Approximate", "required": True,
             "impact": "Scored cargo leaves through four exits at random after 1 s. The real exits are fixed per hub quarter."},
            {"source": "Terminal", "status": "Approximate", "required": False,
             "impact": "Human player terminals release up to five cargo each at 4 s intervals in teleop. Real terminals are fed from returned cargo."},
            {"source": "Taxi", "status": "Approximate", "required": True,
             "impact": "Two points the first time a robot leaves its tarmac in auto, instead of judging the bumpers at the end of auto."},
            {"source": "Hangar bonus", "status": "Approximate", "required": True,
             "impact": "Four staggered rungs per hangar at the real heights, about 0.6 m apart, assessed in a 5 s settle phase. A robot climbs rung to rung along the ladder (arm.stroke within reach); the swing itself is a controlled pull, not a pendulum."},
            {"source": "Cargo bonus", "status": "Approximate", "required": False,
             "impact": "Ranking point at 20 credited cargo. The 18-cargo quintet variant is not modelled."},
            {"source": "Ranking points", "status": "Automatic", "required": True, "impact": "2 for a win, 1 for a tie."},
            {"source": "Fouls and protected zones", "status": "Unsupported", "required": False,
             "impact": "Launch pad and hangar protection, cargo limits and contact fouls are left out of the probe."},
            {"source": "Bot drivers", "status": "Approximate", "required": False,
             "impact": "Every bot drives with the uncalibrated Developing preset (bot_driver) so scores sit nearer a typical qualification match than idealised bots do. Not fitted to 2022 data; the probe robots' specs are idealised too, so totals still run high."},
        ],
        # The Developing preset's driver from data/driver-presets.json, for every bot.
        "bot_driver": DEVELOPING,
    }


if __name__ == "__main__":
    print(json.dumps(season(), indent=1))
