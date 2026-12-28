"""A made-up robot as a team that draws in SolidWorks would have it: its own part numbers in its
own custom property, several mechanisms, and two revisions that differ where a bench said to.

usage: workflow_robot.py DIR
Writes a.step and b.step, the description of each that the stand-in for the SolidWorks API is
built from (a.spec.json, b.spec.json), and the team's parts catalog (team-parts.csv). Needs
work/venv. The spec files in tests/fixtures/workflow are these, committed; tests/workflow.rs fails
when they differ. Nothing here is a real robot or a real team's library."""
import json
from pathlib import Path
import sys

import cad_walk_robot as walk
import robot_step as r

NAME = 'Team Robot'
# The property the team keeps its part numbers in. Not one of the names the exporter knows.
PROPERTY = 'FRC PN'
NUMBERS = {
    'Drive Motor': 'TM-0001', 'Intake Motor': 'TM-0002', 'Shooter Motor': 'TM-0001', 'Feeder Motor': 'TM-0003',
    'Drive Wheel': 'TM-0100', 'Intake Roller': 'TM-0420', 'Feeder Roller': 'TM-0420', 'Shooter Wheel': 'TM-0500',
    'Main Battery': 'TM-9001', 'Controller': 'TM-9002', 'Side Rail': 'TM-1001', 'Cross Rail': 'TM-1002',
}
CATALOG = """\
# Made-up team library for tests/workflow.rs. Not a real team's parts.
label,part_number,name,catalog,kind,mass_g,material,ratio,wheel_diameter_mm,hardness_shore_a,leave_out
Drive and shooter motor,TM-0001,,kraken-x60,,,,,,,
Intake motor,TM-0002,,neo,,,,,,,
Feeder motor,TM-0003,,neo-550,,,,,,,
Drive wheel 4 in,TM-0100,,,Wheel,290,,,101.6,60,
Intake roller 60 mm,TM-0420,,,Wheel,310,,,60,35,
Shooter wheel 4 in,TM-0500,,,Wheel,450,,,101.6,60,
Battery,TM-9001,,battery-frc,,,,,,,
Controller,TM-9002,,roborio,,,,,,,
Polycarbonate plate,,Intake Plate|Intake Ramp|Hood Plate|Feeder Tray,,Structure,,polycarbonate,,,,
Drawn game piece,,Game Piece*,,,,,,,,yes
"""
# Where the intake rollers are in the side view, mm (X forward, Z up). The front one as first
# drawn, and after the bench said to bring it down.
FRONT = {'a': (600, 196), 'b': (600, 176)}
UPPER = (480, 370)
# The feeder roller's middle, and the gap under it.
FEEDER = (90, 420, 128)


def build(revision):
    b = walk.Robot()
    rail = '#aeb4bd'
    for y in (-350, 300):
        b.box('Side Rail', (700, 50, 25), (-350, y, 60), color=rail)
    for x in (-350, 300):
        b.box('Cross Rail', (50, 600, 25), (x, -300, 60), color=rail)
    base = b.box('Belly Pan', (600, 600, 3), (-300, -300, 57), color='#3f4650')
    # Bought parts and the team's own stock carry no material in this library.
    b.box('Main Battery', (181, 76, 168), (-250, -38, 61), color='#20242b', material=None)
    b.box('Controller', (143, 146, 25), (-20, -230, 61), color='#c9ced6', material=None)
    for x in (-270, 230):
        for y in (-285, 247):
            wheel = b.disc('Drive Wheel', 50.8, 38, (x, y, 50.8), 'Y', color='#2b2d31', material=None)
            motor = b.disc('Drive Motor', 30, 110, (x, y + (45 if y < 0 else -117), 130), 'Y', color='#15171b', material=None)
            turn = b.mate('Drive wheel', 'Revolute', wheel, (x, y + 19, 50.8), 'Y')
            b.gear(b.mate('Drive motor shaft', 'Revolute', motor, (x, y, 130), 'Y'), turn, 1 / 6.75)
    for y in (-190, 165):
        b.box('Tower Post', (50, 25, 620), (-150, y, 85), color=rail)
    b.box('Tower Top', (50, 380, 25), (-150, -190, 705), color=rail)
    carriage = b.box('Elevator Carriage', (12, 320, 160), (-90, -160, 200), color='#d08a2c')
    b.mate('Elevator', 'Slider', carriage, (-84, 0, 200), 'Z', limits=[0, .4])
    # A shooter: one wheel under a hood, with its motor beside it.
    shooter = b.disc('Shooter Wheel', 50.8, 50, (-40, -25, 560), 'Y', color='#2f9e5b', material=None)
    spin = b.mate('Shooter', 'Revolute', shooter, (-40, 0, 560), 'Y')
    shooter_motor = b.disc('Shooter Motor', 30, 110, (-40, 40, 560), 'Y', color='#15171b', material=None)
    b.gear(b.mate('Shooter motor shaft', 'Revolute', shooter_motor, (-40, 95, 560), 'Y'), spin, 1.)
    b.box('Hood Plate', (140, 300, 4), (-110, -150, 640), color='#8fb3f2', material=None)
    # The intake reaches over the front bumper: a front roller that takes the piece off the floor,
    # an upper roller that passes it on over a shelf, two side plates, and a motor on one of them.
    side = [b.box('Intake Plate', (400, 6, 360), (250, y, 90), color='#3c6fd1', material=None, group='Intake') for y in (-256, 250)]
    ramp = b.box('Intake Ramp', (140, 490, 6), (210, -245, 159), color='#8fb3f2', material=None, group='Intake')
    b.mate('Lock1', 'Fastened', side[1], (0, 0, 0), 'Z', side[0])
    b.mate('Lock2', 'Fastened', ramp, (0, 0, 0), 'Z', side[0])
    b.mate('Intake mount', 'Fastened', side[0], (0, 0, 0), 'Z')
    intake_motor = b.disc('Intake Motor', 30, 80, (560, 256, 400), 'Y', color='#15171b', material=None, group='Intake')
    shaft = b.mate('Intake motor shaft', 'Revolute', intake_motor, (560, 296, 400), 'Y', side[0])
    for x, z in (FRONT[revision], UPPER):
        roller = b.disc('Intake Roller', 30, 480, (x, -240, z), 'Y', color='#e2574c', material=None, group='Intake')
        b.gear(shaft, b.mate('Intake roller', 'Revolute', roller, (x, 0, z), 'Y', side[0]), 1 / 3)
    # A feeder behind the intake: one roller over a tray, driven straight off a small motor.
    tray = b.box('Feeder Tray', (300, 480, 6), (-60, -240, FEEDER[1] - 30 - FEEDER[2] - 6), color='#8fb3f2', material=None, group='Feeder')
    b.mate('Feeder mount', 'Fastened', tray, (0, 0, 0), 'Z')
    feeder_motor = b.disc('Feeder Motor', 20, 60, (FEEDER[0], 250, FEEDER[1]), 'Y', color='#15171b', material=None, group='Feeder')
    feeder = b.disc('Feeder Roller', 30, 480, (FEEDER[0], -240, FEEDER[1]), 'Y', color='#e2574c', material=None, group='Feeder')
    b.gear(b.mate('Feeder motor shaft', 'Revolute', feeder_motor, (FEEDER[0], 280, FEEDER[1]), 'Y', tray),
           b.mate('Feeder roller', 'Revolute', feeder, (FEEDER[0], 0, FEEDER[1]), 'Y', tray), 1.)
    # A piece somebody left in the drawing, well clear of the robot.
    b.disc('Game Piece', 75, 150, (900, 0, 75), 'Z', color='#f5d63d', material=None)
    if revision == 'b':
        b.box('Camera', (30, 80, 30), (-150, -40, 730), color='#101114', material=None)
    for i in range(24):
        b.disc('Rivet', 2.4, 8, (-300 + 25 * i, -330 + 660 * (i % 2), 86), 'Z', color='#dfe3e8')
    for name, items in b.groups.items():
        b.items.append((f'{name}-1', b.w.group(name, items), r.place((0, 0, 0), 'Z', 0)))
    b.fixed = base
    return b, b.w.group(f'{NAME} rev {revision.upper()}', b.items)


def spec(b, root, revision):
    """What SolidWorks would hold about the robot, for the stand-in to be built from: every part
    with its file's material, mass and part number property, and the mates as SolidWorks has them."""
    d = walk.definition(b, root)
    for c in d['components']:
        c['number'] = NUMBERS.get(c['name'])
        c['position'] = c['placement']['position']
        c['rotation'] = c['placement']['rotation']
        del c['placement']
    paths = [c['path'] for c in d['components']]
    # SolidWorks numbers features of one kind, so no two mates share a name.
    seen = {}
    for m in d['mates']:
        seen[m['name']] = seen.get(m['name'], 0) + 1
        m['name'] = f"{m['name']}{seen[m['name']]}" 
    return dict(name=f'{NAME} rev {revision.upper()}', property=PROPERTY, flexible=sorted(f'{g}-1' for g in b.groups),
                components=d['components'],
                mates=[dict(m, a=paths[m['a']], b=paths[m['b']]) for m in d['mates']],
                relations=d['relations'])


def write(folder):
    for revision in 'ab':
        b, root = build(revision)
        b.w.write(folder / f'{revision}.step')
        (folder / f'{revision}.spec.json').write_text(json.dumps(spec(b, root, revision), indent=1, sort_keys=True) + '\n')
    (folder / 'team-parts.csv').write_text(CATALOG)


if __name__ == '__main__':
    write(Path(sys.argv[1]))
