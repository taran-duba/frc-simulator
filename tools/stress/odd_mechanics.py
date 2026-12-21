#!/usr/bin/env python3
"""Writes a SYNTHETIC stress probe that puts unusual mechanics in one made-up game.

It is not a prediction of any real game and copies none. Every dimension and point value is
invented. It exists to show that the vocabulary can express these mechanics together and that
bots keep playing: egg-shaped pieces, a carry limit, a structure that grows and unlocks a climb,
a gate that opens mid-match, points per second for whoever leads, a seeded random bonus, one
award per robot, assists and a count of pieces lying in a zone.

    python3 tools/stress/odd_mechanics.py > tests/fixtures/stress/odd-mechanics-probe.json
"""
import json

L, W = 16.0, 8.0
SEED = [0.2, 0.14, 0.14]
GROW = 0.9  # how far the trunk rises, m


def at(side, x, y, *z):
    """A point for blue, or its half-turn image for red."""
    return [x, y, *z] if side == 0 else [round(L - x, 3), round(W - y, 3), *z]


def robot(name, side, x, y, climber):
    r = {
        "id": name, "side": side, "start": at(side, x, y, 0 if side == 0 else 3.1416),
        "preload": 1, "route": [],
        "profile": {"drive": "Swerve", "size": [0.8, 0.8, 0.5], "mass": 60, "speed": 4, "accel": 6,
                    "yaw_rate": 6, "grip": 1, "capacity": 3, "intake": 0.25, "pickup_ticks": 20,
                    "outlet": [0.2, 0, 0.5], "launch": 7.5, "elevation": 1.0, "fire_ticks": 30,
                    "com": [0, 0, -0.1]},
        "equipment": {"intake": True, "shooter": True, "place": False, "climb": climber,
                      "intake_edge": "Front", "transfer_ticks": 15, "elevation_spread": 0.02},
        "bot": {"role": "Scorer", "speed_scale": 0.9, "reaction_ticks": 8, "steering_noise": 0.02},
    }
    if climber:
        r["arm"] = {"reach": 0.9, "height": 1.2, "lift": 0.5, "ticks": 150}
    return r


def season():
    blocks, targets, stations, sources, robots, rules = [], [], [], [], [], []
    for side, c in ((0, "blue"), (1, "red")):
        blocks += [
            # Rises out of a planter once enough seeds are in: its top bar is then in reach.
            {"id": f"trunk_{c}", "side": side, "center": at(side, 3.0, 6.6, 0.45), "size": [0.3, 0.3, 0.9],
             "pitch": 0, "slide": {"travel": [0, 0, GROW], "ticks": 300}},
            {"id": f"branch_{c}", "side": side, "center": at(side, 3.0, 6.6, 0.87), "size": [0.06, 1.2, 0.06],
             "pitch": 0, "part_of": f"trunk_{c}"},
        ]
        for k, y in enumerate((2.2, 4.4)):
            targets.append({"id": f"pod{k}_{c}", "label": f"Pod {k + 1}", "side": side,
                            "center": at(side, 1.0, y, 1.3), "radius": 0.45, "points": 2, "delay": 150,
                            "return_to": at(side, 5.5, 1.0 + 0.6 * k, 0.6)})
        stations.append({"id": f"canopy_{c}", "label": "Canopy", "side": side, "kind": "Climb",
                         "center": at(side, 3.0, 6.6, 1.35), "tolerance": 0.6, "lift": 0.3, "points": 12,
                         "phases": ["endgame"],
                         "assessment": {"phase": "settle", "clearance": 0.05, "slots": 2}})
        sources.append({"id": f"nursery_{c}", "label": "Nursery", "side": side, "stock": 8,
                        "outlet": at(side, 15.4, 7.4, 0.5), "velocity": [-1, -0.5, 0] if side == 0 else [1, 0.5, 0],
                        "interval": 500, "phases": ["teleop", "endgame"], "open": True})
        robots += [robot(f"{c[0].upper()}{k + 1}", side, 4.2, y, k > 0) for k, y in enumerate((1.6, 3.2, 4.8))]
        # Loose seeds still lying in the other alliance's garden at the end.
        far = 1 - side
        lo, hi = ([0, 0, 0], [5, W, 1]) if far == 0 else ([L - 5, 0, 0], [L, W, 1])
        rules.append({"id": f"weeds_{c}", "source": "Garden", "on": "PhaseEnd",
                      "when": {"All": [{"Phase": "endgame"}, {"Side": side}]},
                      "effects": [{"PiecesIn": {"min": lo, "max": hi, "points": 1, "key": "weeds"}}]})
        for k in (0, 1):
            rules.append({"id": f"wind{k}_{c}", "source": "Wind", "on": "Entry",
                          "when": {"All": ["Credited", {"Objective": f"pod{k}_{c}"}, {"CounterAtLeast": {"key": "wind", "value": k}},
                                           *([{"Not": {"CounterAtLeast": {"key": "wind", "value": 1}}}] if k == 0 else [])]},
                          "effects": [{"Award": 1}]})
        rules += [
            {"id": f"dormant_{c}", "source": "Growth", "on": "PhaseStart",
             "when": {"All": [{"Phase": "auto"}, {"Side": side}]},
             "effects": [{"Transition": {"after": 0, "change": {"Station": {"id": f"canopy_{c}", "enabled": False}}}}]},
            {"id": f"grow_{c}", "source": "Growth", "on": "Entry",
             "when": {"All": [{"Side": side}, {"CounterAtLeast": {"key": "seeds", "value": 8}},
                              {"Not": {"CounterAtLeast": {"key": "grown", "value": 1}}}]},
             "effects": [{"Set": {"key": "grown", "value": 1}},
                         {"Transition": {"after": 0, "change": {"Block": {"id": f"trunk_{c}", "at": 1}}}},
                         {"Transition": {"after": 300, "change": {"Station": {"id": f"canopy_{c}", "enabled": True}}}}]},
        ]
    # A wall across the middle with a gate that lifts out of the way when teleop starts.
    blocks += [
        {"id": "hedge_low", "center": [L / 2, 1.3, 0.3], "size": [0.2, 2.6, 0.6], "pitch": 0},
        {"id": "hedge_high", "center": [L / 2, W - 1.3, 0.3], "size": [0.2, 2.6, 0.6], "pitch": 0},
        {"id": "gate", "center": [L / 2, W / 2, 0.61], "size": [0.12, 2.7, 0.6], "pitch": 0,
         "slide": {"travel": [0, 0, 1.2], "ticks": 150}},
    ]
    count = {"id": "count", "source": "Pods", "on": "Entry", "when": "Credited",
             "effects": [{"Add": {"key": "seeds", "value": 1}}]}
    rules = [count, *rules,
        {"id": "gate_open", "source": "Gate", "on": "PhaseStart", "when": {"Phase": "teleop"},
         "effects": [{"Transition": {"after": 0, "change": {"Block": {"id": "gate", "at": 1}}}}]},
        {"id": "wind", "source": "Wind", "on": "PhaseStart", "when": {"Phase": "teleop"},
         "effects": [{"Draw": {"key": "wind", "options": 2}}]},
        {"id": "lead", "source": "Lead", "on": "Interval", "every": 500,
         "when": {"All": [{"Phase": "teleop"}, {"CounterLeads": "seeds"}]}, "effects": [{"Award": 1}]},
        {"id": "assist", "source": "Assist", "on": "Entry",
         "when": {"All": ["Credited", {"HandledByAtLeast": 2}]}, "effects": [{"Award": 3}]},
        {"id": "rover", "source": "Rover", "on": "RobotEnter",
         "when": {"All": [{"Overlaps": {"min": [L / 2 - 0.1, 0, 0], "max": [L / 2 + 0.1, W, 2]}},
                          {"Not": {"RobotCounterAtLeast": {"key": "crossed", "value": 1}}}]},
         "effects": [{"RobotAdd": {"key": "crossed", "value": 1}}, {"Award": 2}]},
    ]
    spawns = [[round(6.4 + 0.8 * i, 3), round(1.0 + 1.0 * j, 3), 0.071] for i in (0, 1, 3, 4) for j in range(7)]
    say = lambda source, impact: {"source": source, "status": "Approximate", "required": True, "impact": impact}
    return {
        "version": 1, "id": "odd-mechanics-probe", "revision": "probe1",
        "manual": "SYNTHETIC stress probe of unusual mechanics. An invented game, not a prediction of any real one.",
        "variant": "synthetic", "field": [L, W], "cad_offset": [0, 0, 0], "cad_rotation": [0, 0, 0],
        "blocks": blocks, "targets": targets, "stations": stations, "sources": sources,
        "phases": [
            {"id": "auto", "ticks": 1500, "control": "Auto", "active": "Both", "count_entries": True},
            {"id": "teleop", "ticks": 10500, "control": "Drive", "active": "Both", "count_entries": False},
            {"id": "endgame", "ticks": 3000, "control": "Drive", "active": "Both", "count_entries": False},
            {"id": "settle", "ticks": 300, "control": "Coast", "active": "Both", "count_entries": False}],
        "robots": robots,
        "robot_limits": {"pieces": {"max": 3, "source": "Probe carry limit"}},
        "piece": {"id": "seed", "radius": 0.07, "mass": 0.15, "friction": 0.7, "bounce": 0.3,
                  "color": "#e0b030", "shape": {"Ellipsoid": {"size": SEED}}, "spawns": spawns},
        "rules": rules,
        "coverage": [
            say("Pods", "Invented goals. Each scored seed counts toward growth and returns to the field."),
            say("Growth", "At 8 seeds the trunk rises 0.9 m over 3 s and the canopy climb opens."),
            say("Gate", "The middle gate lifts when teleop starts; bots route through it once it is up."),
            say("Wind", "A seeded draw at teleop picks which pod pays one extra point, the same for both alliances."),
            say("Lead", "One point every 5 s of teleop to the alliance with more seeds scored."),
            say("Assist", "Three points when two robots of the alliance handled the seed. Bots do not pass on purpose."),
            say("Rover", "Two points the first time each robot touches the centre line."),
            say("Garden", "One point per loose seed on the opponents' end when the endgame ends."),
        ],
    }


if __name__ == "__main__":
    print(json.dumps(season(), indent=1))
