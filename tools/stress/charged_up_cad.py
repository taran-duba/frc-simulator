#!/usr/bin/env python3
"""Puts the Charged Up strict probe on FIRST's official 2023 field CAD.

The rules stay the hand-written probe's (tools/stress/charged_up.py --strict), spot-checked
against the 2023 game manual's point table; geometry that the CAD gives is taken from the CAD
part boxes (frc-sim inspect-field), and the season carries the CAD transform and the
registration against FIRST's 2023 AprilTag layout. FIRST's CAD and manual are not in the
repository; the season this writes holds only measured numbers and the manual's hash, and is
the test fixture tests/fixtures/stress/charged-up-cad.json:

    python3 tools/stress/charged_up_cad.py \\
        --alignment tests/fixtures/stress/charged-up-cad-alignment.json \\
        --manual 2023FRCGameManual.pdf > tests/fixtures/stress/charged-up-cad.json

The alignment is the check-registration input (field, transform, registration). See
docs/STRESS_TESTS.md for the run and what it found.
"""
import argparse
import hashlib
import json
import math
import sys
from pathlib import Path

sys.argv.append("--strict")
sys.path.insert(0, str(Path(__file__).parent))
import charged_up as probe  # noqa: E402

args = argparse.ArgumentParser()
args.add_argument("--alignment", required=True)
args.add_argument("--manual", required=True)
opts, _ = args.parse_known_args()
alignment = json.loads(Path(opts.alignment).read_text())
L, W = alignment["field"]

s = probe.season()
s["id"] = "charged-up-2023-cad"
s["revision"] = "cad1"
s["manual"] = ("Charged Up probe on FIRST's official 2023 field CAD and AprilTag layout. Rules are "
               "the hand-written probe's, checked against the 2023 game manual's point table only.")
s["variant"] = alignment["variant"]
s["field"] = alignment["field"]
s["cad_offset"] = alignment["cad_offset"]
s["cad_rotation"] = alignment["cad_rotation"]


def mx(p, side):
    return p if side == 0 else [round(L - p[0], 4)] + list(p[1:])


# Charge station from the CAD (GE-233xx): the pivoting deck spans x 3.277 to 4.496 m and
# y 1.517 to 3.968 m, top 0.233 m (manual 5.4: 4 ft deep, 8 ft wide, 9 1/8 in up, +/- 15 degrees).
# Ramps are 39 cm long and sit at about 34.25 degrees while the deck is level, 11 and 71.5 on
# the low and high side of a fully tilted one (manual 5.4). With the feet on the carpet those
# three angles put the ramp hinges 0.219 m up and 0.56 to 0.58 m from the deck's axis, a little
# inside its edge.
DECK_X, DECK_Y, DECK_TOP = 3.8865, 2.7425, 0.23
RAMP, RAMP_THICK, RAMP_PITCH, RAMP_HINGE = 0.39, 0.012, math.radians(34.25), 0.58
blocks = []
for b in s["blocks"]:
    side = b["side"]
    if b["id"].startswith("charge_"):
        b["center"] = mx([DECK_X, DECK_Y, DECK_TOP - 0.02], side)
        # The deck block ends at the ramp hinges: its square edge past them (3 cm a side on the
        # 1.219 m deck) would stand 2 cm proud of the ramp, a step a chassis cannot climb.
        b["size"] = [2 * RAMP_HINGE, 2.44, 0.04]
    elif b["id"].startswith("ramp_"):
        dx = -1 if b["id"].endswith("_a") else 1
        run = RAMP * math.cos(RAMP_PITCH)
        pitch, pivot = RAMP_PITCH * dx, -dx * RAMP / 2
        if side == 1:
            pitch, pivot = -pitch, -pivot
        b["center"] = mx([round(DECK_X + dx * (RAMP_HINGE + run / 2), 4), DECK_Y,
                          round((RAMP * math.sin(RAMP_PITCH) + RAMP_THICK * math.cos(RAMP_PITCH)) / 2, 4)], side)
        b["size"] = [RAMP, 2.44, RAMP_THICK]
        b["pitch"] = round(pitch, 4)
        b["hinge"]["pivot"] = [pivot, 0, 0]
        # Relative to the deck a ramp turns 52 degrees; less travel holds its foot off the carpet.
        b["hinge"]["limit"] = 1.0
        # Polycarbonate, about 0.39 x 2.44 m x 1/4 in: some 7 kg. The probe's 25 kg flaps held
        # a real-size deck tipped (no robot engaged in auto over seeds 1-10).
        b["hinge"]["mass"] = 7
        # The manual's ramps pivot and slide (5.4). Friction is an estimate for polycarbonate;
        # at 71.5 degrees a foot locks above about 0.33, and at 0.3 this spring no longer levels
        # the empty deck. No damper: they hang on plain hinges.
        b["hinge"]["friction"] = 0.2
        b["hinge"].pop("damping", None)
    elif b["id"].startswith("grid_"):
        # Grid base plate from the CAD (GE-23001): 1.366 x 5.49 m, 0.122 m high.
        b["center"] = mx([0.683, 2.7465, 0.061], side)
        b["size"] = [1.366, 5.49, 0.122]
    blocks.append(b)
    if b["id"].startswith("grid_"):
        # The barrier between the community and the loading lane (GE-23402): a 0.313 m wall
        # along y 5.49 from the grid to x 3.36.
        blocks.append({"id": f"barrier_{side}", "side": side,
                       "center": mx([2.369, 5.4925, 0.1565], side), "size": [1.982, 0.02, 0.313],
                       "pitch": 0})
s["blocks"] = blocks
for st in s["stations"]:
    if st["kind"] == "Park":
        st["center"] = mx([DECK_X, DECK_Y, 0.3], st["side"])
        spots = [[DECK_X, DECK_Y]] if "auto" in st["id"] else [[DECK_X, DECK_Y - 0.48], [DECK_X, DECK_Y + 0.48]]
        st["spots"] = [mx(p + [0], st["side"])[:2] for p in spots]
# Double substation shelves sit at the far wall (GE-231xx, x within 0.36 m of it).
for src in s["sources"]:
    side = src["side"]
    src["outlet"][0] = round(L - 0.6, 3) if side == 0 else 0.6
# "A CHARGE STATION will naturally return to the middle of the LEVEL range" (manual 5.4). The
# spring rate is an estimate: about the least that brings the empty deck back within 2.5
# degrees in a few seconds, and well under what one robot near the edge pushes with.
for b in s["blocks"]:
    if b["id"] in ("charge_0", "charge_1"):
        b["hinge"]["stiffness"] = 300
# Staged pieces where the CAD has them: cones (GE-23700, 0.325 m tall) at y 2.14 and 3.36, cubes
# (GE-23701, 0.241 m) at 0.92 and 4.58, 7.07 m from each alliance wall. The probe has them the
# other way round. The CAD's own pieces (on the field and in the racks behind the walls) are
# props replaced by simulated pieces, so they are hidden.
s["piece"]["spawns"] = [[x, y, 0.165] for x in (7.07, round(L - 7.07, 3)) for y in (2.14, 3.36)]
s["extra_pieces"][0]["spawns"] = [[x, y, 0.121] for x in (7.07, round(L - 7.07, 3)) for y in (0.92, 4.58)]
s["hidden_parts"] = ["GE-23700", "GE-23701"]
# Force-model drivetrains (330 N, about 5.5 m/s² on 60 kg): a disabled force-model robot
# brakes, as FRC drivetrains left in brake mode do, so robots on the tipped charge station at
# the buzzer stay on it through the settle period. Legacy robots coast and slide off.
for r in s["robots"]:
    r["drivetrain"] = {"max_force": 330.0}
# PARK (manual table 6-2): 2 points for a robot in its community at the end that is not docked.
for side in (0, 1):
    community = {"min": [0, 0, 0], "max": [4.9, 5.5, 3]} if side == 0 else {"min": [L - 4.9, 0, 0], "max": [L, 5.5, 3]}
    s["rules"].append({"id": f"park_{side}", "source": "Park", "on": "RobotPhaseEnd",
                       "when": {"All": [{"Phase": "settle"}, {"RobotSide": side}, {"Inside": community},
                                        {"Not": {"OnBlock": f"charge_{side}"}}]},
                       "effects": [{"Award": 2}]})
s["coverage"] = [c for c in s["coverage"] if c["source"] != "Field"] + [
    {"source": "Field", "status": "Approximate", "required": True,
     "impact": "Official 2023 CAD drawn and registered to FIRST's tag layout. Colliders from CAD part boxes: grid base plate, charge station deck and ramps, community barrier. Grid shelves and node poles, cable protector and substations are not colliders; nodes are probe positions."},
    {"source": "Park", "status": "Automatic", "required": True,
     "impact": "2 points for each robot inside its community after the settle period that is not on its charge station."},
    {"source": "Supercharged nodes", "status": "Unsupported", "required": False,
     "impact": "Extra pieces on a filled node (manual 6.4.1) are not modelled."},
]
s["evidence"] = {
    "manual_sha256": hashlib.sha256(Path(opts.manual).read_bytes()).hexdigest(),
    "manual_ref": "2023 FRC Game Manual (FIRST, copy dated 2023-04-11): 5.4 charge station, table 6-2 points",
    "updates": [],
    "event_profile": "Qualification",
    "builtins": {},
    "registration": alignment["registration"],
}
print(json.dumps(s, indent=1))
