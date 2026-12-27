"""Writes the made-up robot tests/cad_walkthrough.py imports: DIR/robot.step and, with its joints and
masses, DIR/robot.fieldlab-robot, the file the SolidWorks exporter makes. Needs work/venv."""
import json
from pathlib import Path
import sys
import zipfile

import robot_step as r

NAME = 'Made-up Robot'
ALONG = {'X': ('Y', 90), 'Y': ('X', -90), 'Z': ('Z', 0)}


class Robot:
    """Parts in millimetres, X forward, Y left, Z up, the floor at 0."""
    def __init__(self):
        self.w, self.kinds, self.items, self.groups = r.Writer(), {}, [], {}
        self.count, self.mates, self.relations = {}, [], []

    def kind(self, name, solid, color, material):
        if name not in self.kinds:
            self.kinds[name] = self.w.part(name, solid, color, material)
        return self.kinds[name]

    def put(self, name, solid, at, color='#b8bcc4', material='6061 Alloy', group=None):
        self.count[name] = self.count.get(name, 0) + 1
        instance = f'{name}-{self.count[name]}'
        (self.groups.setdefault(group, []) if group else self.items).append(
            (instance, self.kind(name, solid, color, material), at))
        return (group and f'{group}-1', instance)

    def box(self, name, size, low, **k):
        return self.put(name, r.box(*size), r.place(low, 'Z', 0), **k)

    def disc(self, name, radius, length, start, axis, **k):
        return self.put(name, r.cylinder(radius, length), r.place(start, *ALONG[axis]), **k)

    def mate(self, name, kind, a, origin, axis, b=None, limits=None):
        self.mates.append((name, kind, a, b, origin, axis, limits))
        return len(self.mates) - 1

    def gear(self, a, b, ratio):
        self.relations.append(dict(name=f'Gear{len(self.relations) + 1}', kind='Gear', a=a, b=b, ratio=ratio))


def build():
    b = Robot()
    rail = '#aeb4bd'
    for y in (-350, 300):
        b.box('Side Rail', (700, 50, 25), (-350, y, 60), color=rail)
    for x in (-350, 300):
        b.box('Cross Rail', (50, 600, 25), (x, -300, 60), color=rail)
    base = b.box('Belly Pan', (600, 600, 3), (-300, -300, 57), color='#3f4650')
    b.box('Robot Battery', (181, 76, 168), (-250, -38, 61), color='#20242b', material=None)
    b.box('roboRIO', (143, 146, 25), (-20, -230, 61), color='#c9ced6', material=None)
    b.box('Power Distribution Hub', (120, 230, 35), (-20, 30, 61), color='#7a4fa3', material=None)
    for x in (-270, 230):
        for y in (-285, 247):
            wheel = b.disc('4in Wheel', 50.8, 38, (x, y, 50.8), 'Y', color='#2b2d31', material='Rubber')
            motor = b.disc('Kraken X60', 30, 110, (x, y + (45 if y < 0 else -117), 130), 'Y', color='#15171b', material=None)
            turn = b.mate('Drive wheel', 'Revolute', wheel, (x, y + 19, 50.8), 'Y')
            b.gear(b.mate('Motor shaft', 'Revolute', motor, (x, y, 130), 'Y'), turn, 1 / 6.75)
    for y in (-190, 165):
        b.box('Tower Post', (50, 25, 620), (-150, y, 85), color=rail)
    b.box('Tower Top', (50, 380, 25), (-150, -190, 705), color=rail)
    carriage = b.box('Elevator Carriage', (12, 320, 160), (-90, -160, 200), color='#d08a2c')
    b.mate('Elevator', 'Slider', carriage, (-84, 0, 200), 'Z', limits=[0, .4])
    shooter = b.disc('Shooter Wheel', 50.8, 50, (-40, -25, 560), 'Y', color='#2f9e5b', material='Rubber')
    b.mate('Shooter', 'Revolute', shooter, (-40, 0, 560), 'Y')
    # The intake swings on the frame and carries two rollers over a ramp.
    side = [b.box('Intake Plate', (240, 6, 150), (255, y, 150), color='#3c6fd1', group='Intake') for y in (-262, 256)]
    ramp = b.box('Intake Ramp', (200, 500, 6), (270, -250, 120), color='#8fb3f2', group='Intake')
    b.mate('Intake pivot', 'Revolute', side[0], (265, 0, 190), 'Y', limits=[-1.4, 0])
    b.mate('Lock1', 'Fastened', side[1], (0, 0, 0), 'Z', side[0])
    b.mate('Lock2', 'Fastened', ramp, (0, 0, 0), 'Z', side[0])
    for x, z in ((460, 285), (330, 290)):
        roller = b.disc('Intake Roller', 25, 500, (x, -250, z), 'Y', color='#e2574c', material='Polycarbonate', group='Intake')
        b.mate('Intake roller', 'Revolute', roller, (x, 0, z), 'Y', side[0])
    # Small parts, so the file takes a moment to read.
    for i in range(60):
        b.disc('Rivet', 2.4, 8, (-300 + 10 * i, -330 + 660 * (i % 2), 86), 'Z', color='#dfe3e8')
    for name, items in b.groups.items():
        b.items.append((f'{name}-1', b.w.group(name, items), r.place((0, 0, 0), 'Z', 0)))
    b.fixed = base
    return b, b.w.group(NAME, b.items)


DENSITY = {'6061 Alloy': 2700, 'Rubber': 1150, 'Polycarbonate': 1200}


def definition(b, root):
    """What the exporter would say about the same robot: real masses only where a material is set."""
    axes = dict(X=[1, 0, 0], Y=[0, 1, 0], Z=[0, 0, 1])
    components, at = [], {}
    for leaf in r.expected(root):
        path = tuple(leaf['path'])
        at[path] = len(components)
        c = dict(path=list(path), name=leaf['name'], fixed=path[-1] == b.fixed[1],
                 placement=dict(position=leaf['position'], rotation=leaf['rotation']))
        if leaf['material']:
            d = DENSITY[leaf['material']]
            c.update(material=leaf['material'], mass=leaf['volume'] * d, com=leaf['com'], inertia=[v * d for v in leaf['inertia']])
        components.append(c)
    key = lambda p: at[tuple(x for x in (p or b.fixed) if x)]
    mates = [dict(name=n, kind=k, a=key(a), b=key(o), origin=[v / 1000 for v in origin], axis=axes[axis],
                  **({'limits': limits} if limits else {})) for n, k, a, o, origin, axis, limits in b.mates]
    return dict(version=1, source=dict(kind='SolidWorks', name=NAME, exporter='tests/cad_walk_robot.py'),
                components=components, mates=mates, relations=b.relations)


def write(folder):
    b, root = build()
    b.w.write(folder / 'robot.step')
    with zipfile.ZipFile(folder / 'robot.fieldlab-robot', 'w', zipfile.ZIP_DEFLATED) as z:
        z.writestr('robot.json', json.dumps(definition(b, root)))
        z.write(folder / 'robot.step', 'robot.step')


if __name__ == '__main__':
    write(Path(sys.argv[1]))
