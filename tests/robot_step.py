"""Checks tools/robot.py on a generated STEP assembly against closed-form masses.

`--write DIR` only writes the assembly and what it should give, for tests/robot_cad.rs.
"""
import json
import math
import os
from pathlib import Path
import re
import select
import signal
import subprocess
import sys
import tempfile
import time

import numpy as np
from OCP.BRep import BRep_Builder
from OCP.BRepBuilderAPI import BRepBuilderAPI_MakeFace
from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox, BRepPrimAPI_MakeCylinder
from OCP.gp import gp_Ax1, gp_Ax2, gp_Dir, gp_Pln, gp_Pnt, gp_Trsf, gp_Vec
from OCP.IFSelect import IFSelect_RetDone
from OCP.Interface import Interface_Static
from OCP.Quantity import Quantity_Color, Quantity_TOC_sRGB
from OCP.STEPCAFControl import STEPCAFControl_Writer
from OCP.STEPControl import STEPControl_AsIs
from OCP.TCollection import TCollection_ExtendedString, TCollection_HAsciiString
from OCP.TDataStd import TDataStd_Name
from OCP.TDocStd import TDocStd_Document
from OCP.TopLoc import TopLoc_Location
from OCP.TopoDS import TopoDS_Compound
from OCP.XCAFDoc import XCAFDoc_ColorGen, XCAFDoc_DocumentTool

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'tools'))


def box(x, y, z):
    """A box at the origin: shape, volume, centroid and inertia about it, unit density, mm."""
    v = x * y * z
    return (BRepPrimAPI_MakeBox(float(x), float(y), float(z)).Shape(), v, np.array([x, y, z]) / 2,
            np.diag([y * y + z * z, x * x + z * z, x * x + y * y]) * v / 12)


def cylinder(r, h):
    v = math.pi * r * r * h
    side = v * (3 * r * r + h * h) / 12
    return (BRepPrimAPI_MakeCylinder(float(r), float(h)).Shape(), v, np.array([0, 0, h / 2]),
            np.diag([side, side, v * r * r / 2]))


def pair():
    """One part made of two separate blocks: its inertia needs the parallel axis theorem."""
    a, b = box(10, 20, 30), box(40, 10, 10)
    move = np.array([100., 0, 0])
    both = TopoDS_Compound()
    build = BRep_Builder()
    build.MakeCompound(both)
    build.Add(both, a[0])
    build.Add(both, b[0].Moved(TopLoc_Location(place(move, 'Z', 0))))
    v, coms = a[1] + b[1], (a[2], b[2] + move)
    com = (a[1] * coms[0] + b[1] * coms[1]) / v
    tensor = np.zeros((3, 3))
    for one, c in zip((a, b), coms):
        d = c - com
        tensor += one[3] + one[1] * (d @ d * np.eye(3) - np.outer(d, d))
    return both, v, com, tensor


def place(at, axis, degrees):
    turn, move = gp_Trsf(), gp_Trsf()
    d = dict(X=(1., 0., 0.), Y=(0., 1., 0.), Z=(0., 0., 1.))[axis]
    turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(*d)), math.radians(degrees))
    move.SetTranslation(gp_Vec(*map(float, at)))
    return move.Multiplied(turn)


def matrix(t):
    return np.array([[t.Value(r, c) for c in (1, 2, 3, 4)] for r in (1, 2, 3)])


class Writer:
    def __init__(self):
        self.doc = TDocStd_Document(TCollection_ExtendedString('BinXCAF'))
        XCAFDoc_DocumentTool.Set_s(self.doc.Main(), False)
        self.shapes = XCAFDoc_DocumentTool.ShapeTool_s(self.doc.Main())
        self.colors = XCAFDoc_DocumentTool.ColorTool_s(self.doc.Main())
        self.materials = XCAFDoc_DocumentTool.MaterialTool_s(self.doc.Main())
        self.solids = {}

    def name(self, label, text):
        TDataStd_Name.Set_s(label, TCollection_ExtendedString(text, True))

    def part(self, name, solid, color=None, material=None):
        label = self.shapes.AddShape(solid[0], False)
        self.name(label, name)
        if color:
            c = Quantity_Color(*(int(color[i:i + 2], 16) / 255 for i in (1, 3, 5)), Quantity_TOC_sRGB)
            self.colors.SetColor(label, c, XCAFDoc_ColorGen)
        if material:
            text = TCollection_HAsciiString
            self.materials.SetMaterial(label, text(material), text(material), 2.7, text('density'), text('POSITIVE_RATIO_MEASURE'))
        return dict(label=label, name=name, solid=solid, color=color, material=material)

    def group(self, name, items):
        """An assembly of (instance name, part or group, placement)."""
        label = self.shapes.NewShape()
        self.name(label, name)
        for instance, item, at in items:
            self.name(self.shapes.AddComponent(label, item['label'], TopLoc_Location(at)), instance)
        return dict(label=label, name=name, items=items)

    def write(self, path):
        self.shapes.UpdateAssemblies()
        writer = STEPCAFControl_Writer()
        writer.SetColorMode(True)
        writer.SetNameMode(True)
        assert writer.Transfer(self.doc, STEPControl_AsIs)
        assert writer.Write(str(path)) == IFSelect_RetDone


def expected(item, at=None, path=()):
    """What the converter should say about every leaf, in SI units."""
    at = at or gp_Trsf()
    if 'items' in item:
        for instance, child, t in item['items']:
            yield from expected(child, at.Multiplied(t), (*path, instance))
        return
    m, q = matrix(at), at.GetRotation()
    _, volume, com, tensor = item['solid']
    tensor = m[:, :3] @ tensor @ m[:, :3].T * 1e-15
    yield dict(name=item['name'], path=list(path), color=item['color'], material=item['material'],
               position=(m[:, 3] / 1000).tolist(), rotation=[q.X(), q.Y(), q.Z(), q.W()],
               volume=volume * 1e-9, com=((m[:, :3] @ com + m[:, 3]) / 1000).tolist(),
               inertia=[tensor[i][j] for i, j in ((0, 0), (1, 1), (2, 2), (0, 1), (0, 2), (1, 2))])


def robot():
    w = Writer()
    rail = w.part('Rail', box(600, 50, 25), '#c0c0c8', 'Aluminum 6061')
    plate = w.part('Plate é', box(200, 6, 120), '#2050d0')
    roller = w.part('Roller', cylinder(25, 500))
    # Two different parts that share a name, both in one subassembly.
    bracket = w.part('Bracket', box(40, 40, 5))
    other = w.part('Bracket', cylinder(12, 30))
    # Turned about one shared point: only the rotation tells the four apart.
    spoke = w.part('Spoke', box(90, 8, 4))
    double = w.part('Clamp', pair())
    face = BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 0., 80., 0., 60.).Shape()
    decal = w.part('Decal', (face, 0, np.array([40, 30, 0]), np.zeros((3, 3))))
    side = w.group('Side', [
        ('Plate-1', plate, place((0, 0, 0), 'Z', 0)),
        ('Bracket-1', bracket, place((20, 6, 10), 'X', 90)),
        ('Bracket-2', other, place((150, 6, 60), 'X', -90)),
        ('Clamp-1', double, place((10, 20, 80), 'Y', 33))])
    intake = w.group('Intake', [
        ('Side-1', side, place((0, 0, 0), 'Y', 0)),
        ('Side-2', side, place((0, 500, 0), 'Y', 0)),
        ('Roller-1', roller, place((180, 0, 60), 'X', -90))])
    return w, w.group('Test Robot', [
        ('Rail-1', rail, place((-300, 280, 50), 'Z', 0)),
        ('Rail-2', rail, place((-300, -330, 50), 'Z', 0)),
        ('Rail-3', rail, place((-280, -300, 75), 'Z', 90)),
        ('Intake-1', intake, place((250, -250, 200), 'Y', -35)),
        *((f'Spoke-{i + 1}', spoke, place((0, 0, 400), 'Z', 90 * i)) for i in range(4)),
        ('Decal-1', decal, place((0, 100, 90), 'Z', 15))])


def write(folder):
    w, root = robot()
    leaves = list(expected(root))
    w.write(folder / 'robot.step')
    (folder / 'expected.json').write_text(json.dumps(leaves), encoding='utf-8')
    return leaves


def convert(step, out):
    out.mkdir()
    subprocess.run([sys.executable, '-I', str(ROOT / 'tools/cad.py'), '--robot', str(step), str(out)],
                   check=True)
    return json.loads((out / 'geometry.json').read_text(encoding='utf-8'))


def check(folder):
    want = write(folder)
    got = convert(folder / 'robot.step', folder / 'out')
    assert got['name'] == 'Test Robot', got['name']
    xyz = np.fromfile(folder / 'out/positions.bin', '<f4').reshape(-1, 3)
    tri = np.fromfile(folder / 'out/indices.bin', '<u4').reshape(-1, 3)
    assert len(xyz) == got['vertices'] and len(tri) == got['triangles'] and tri.max() < len(xyz)
    assert len(got['parts']) == len(want) == 17
    first = 0
    for g, e in zip(got['parts'], want):
        where = '/'.join(g['path'])
        assert g['name'] == e['name'] and g['path'] == e['path'], (g['name'], where, e)
        assert g.get('color') == e['color'], (where, g.get('color'))
        assert g.get('material') == e['material'], (where, g.get('material'))
        assert np.allclose(g['position'], e['position'], atol=1e-7), where
        assert abs(np.dot(g['rotation'], e['rotation'])) > 1 - 1e-9, where
        assert np.isclose(g['volume'], e['volume'], rtol=1e-6, atol=0), (where, g['volume'], e['volume'])
        assert np.allclose(g['com'], e['com'], atol=1e-7), (where, g['com'], e['com'])
        assert np.allclose(g['inertia'], e['inertia'], atol=1e-6 * max(map(abs, e['inertia']))), where
        # The drawn mesh is the same solid in the same place, facets aside.
        assert g['first'] == first
        first += g['count']
        mine = xyz[tri[g['first']:first]].astype(float)
        low, high = mine.min((0, 1)), mine.max((0, 1))
        assert np.allclose([low, high], g['box'], atol=1e-6), where
        volume = np.einsum('ij,ij->i', mine[:, 0], np.cross(mine[:, 1], mine[:, 2])).sum() / 6
        if e['volume']:
            assert .93 < volume / e['volume'] < 1.0001, (where, volume, e['volume'])
    assert first == got['triangles']
    assert len(got['notes']) == 1 and 'Decal' in got['notes'][0], got['notes']
    print('17 parts match their closed-form volume, centre and inertia')


def unnamed(folder):
    """SolidWorks writes occurrences without names. Each still gets one, unique in its parent."""
    text = (folder / 'robot.step').read_text(encoding='utf-8')
    text, n = re.subn(r"(NEXT_ASSEMBLY_USAGE_OCCURRENCE\()'(\d+)','[^']*','[^']*'", r"\1'NAUO\2',' ',' '", text)
    assert n == 16, n
    (folder / 'unnamed.step').write_text(text, encoding='utf-8')
    got = convert(folder / 'unnamed.step', folder / 'unnamed')
    paths = ['/'.join(p['path']) for p in got['parts']]
    assert len(set(paths)) == 17 and paths[1] == 'Rail <2>' and paths[7] == 'Intake <1>/Side <2>/Plate é <1>', paths
    print('Occurrences without names are numbered')


def same(got, want):
    """Whether the parts have the solids and places they should."""
    assert len(got) == len(want), (len(got), len(want))
    for g, e in zip(got, want):
        where = '/'.join(g['path'])
        assert np.isclose(g['volume'], e['volume'], rtol=1e-6, atol=0), (where, g['volume'], e['volume'])
        assert np.allclose([g['position'], g['com']], [e['position'], e['com']], atol=1e-7), where
        assert np.allclose(g['inertia'], e['inertia'], atol=1e-6 * max(map(abs, e['inertia']))), where


def units(folder):
    """The same robot from files in inches and in metres (Onshape's exports are in metres)."""
    for unit, text in (('INCH', "CONVERSION_BASED_UNIT('INCH'"), ('M', 'SI_UNIT($,.METRE.)')):
        Interface_Static.SetCVal_s('write.step.unit', unit)
        w, root = robot()
        step = folder / f'{unit}.step'
        w.write(step)
        assert text in step.read_text(encoding='utf-8'), unit
        same(convert(step, folder / unit)['parts'], list(expected(root)))
    Interface_Static.SetCVal_s('write.step.unit', 'MM')
    print('Inches and metres give the same robot')


def names(folder):
    """A vendor part whose name has no letters keeps it, and Onshape's "0" does not."""
    def name_of(product, instance, group):
        w = Writer()
        part = w.part(product, box(10, 20, 30))
        inner = w.group(group, [(instance, part, place((0, 0, 0), 'Z', 0))])
        w.group('Robot', [('Gearbox <1>', inner, place((0, 0, 0), 'Z', 0))])
        w.write(folder / 'name.step')
        # Numbered, because Windows takes no < or > in a folder's name.
        out = folder / f'name {len(list(folder.glob("name *")))}'
        return convert(folder / 'name.step', out)['parts'][0]['name']
    assert name_of('217-2600', '217-2600-1', 'Gearbox') == '217-2600'
    assert name_of('0', '217-2600 <1>', '0') == '217-2600'
    assert name_of('0', 'Shaft <2>', '0') == 'Shaft'
    w = Writer()
    w.part('Plate', box(10, 20, 30))
    w.part('Plate', box(10, 20, 40))
    w.write(folder / 'roots.step')
    paths = [p['path'] for p in convert(folder / 'roots.step', folder / 'roots')['parts']]
    assert paths == [['Plate'], ['Plate <2>']], paths
    print('Part numbers are names, and loose parts are numbered')


def mirrored(folder):
    """A placement that mirrors and scales, which some writers use for left and right parts."""
    import robot as r
    turn, grow = gp_Trsf(), gp_Trsf()
    turn.SetMirror(gp_Ax2(gp_Pnt(1, 2, 3), gp_Dir(1, 2, .5)))
    grow.SetScale(gp_Pnt(4, 5, 6), 2.5)
    w = Writer()
    w.group('R', [('Clamp-1', w.part('Clamp', pair()), place((10, 20, 30), 'Y', 33))])
    w.write(folder / 'clamp.step')
    walk = r.walk

    def moved(root, _, top):
        r.walk = walk  # it calls itself
        return walk(root, TopLoc_Location(turn.Multiplied(grow)), top)
    r.walk = moved
    out = folder / 'mirrored'
    out.mkdir()
    r.convert(folder / 'clamp.step', out)
    part, = json.loads((out / 'geometry.json').read_text(encoding='utf-8'))['parts']
    xyz = np.fromfile(out / 'positions.bin', '<f4').reshape(-1, 3).astype(float)
    tri = np.fromfile(out / 'indices.bin', '<u4').reshape(-1, 3)
    corners = xyz[tri]
    signed = np.einsum('ij,ij->i', corners[:, 0], np.cross(corners[:, 1], corners[:, 2])).sum() / 6
    volume, com, tensor = r.mesh_solid(xyz, tri)
    assert np.isclose(signed, volume), 'the mesh is inside out'
    assert np.isclose(part['volume'], volume) and np.isclose(volume, pair()[1] * 2.5 ** 3 * 1e-9)
    assert np.allclose(part['com'], com, atol=1e-6)
    tensor = [tensor[i][j] for i, j in ((0, 0), (1, 1), (2, 2), (0, 1), (0, 2), (1, 2))]
    assert np.allclose(part['inertia'], tensor, atol=1e-4 * max(tensor))
    print('A mirrored and scaled part has the right mesh and inertia')


def damaged(folder):
    """A part with impossible numbers is left out and named. The rest of the robot still imports."""
    import robot as r
    w = Writer()
    good, bad = w.part('Good', box(10, 20, 30)), w.part('Bad', box(11, 20, 30))
    w.group('R', [('Good-1', good, place((0, 0, 0), 'Z', 0)), ('Bad-1', bad, place((0, 0, 0), 'Z', 0)),
                  ('Good-2', good, place((2e9, 0, 0), 'Z', 0))])
    w.write(folder / 'damaged.step')
    mesh = r.mesh
    for number in (np.nan, np.inf, 1e12):
        def broken(shape, *rest):
            xyz, tri, missing = mesh(shape, *rest)
            if xyz.max(0)[0] == 11:
                xyz[0, 0] = number
            return xyz, tri, missing
        r.mesh = broken
        out = folder / f'damaged {number}'
        out.mkdir()
        r.convert(folder / 'damaged.step', out)
        got = json.loads((out / 'geometry.json').read_text(encoding='utf-8'))
        assert [p['path'] for p in got['parts']] == [['Good-1']], got['parts']
        assert '2 parts are left out' in got['notes'][0] and 'Bad' in got['notes'][0], got['notes']
    r.mesh = mesh
    volume, com, tensor = 6000., np.array([5., 10, 15]), np.eye(3)
    low, high = np.zeros(3), np.array([10., 20, 30])
    assert r.sane((volume, com, tensor), low, high, 0)
    assert not r.sane((volume, com, tensor * np.nan), low, high, 0)
    print('Parts with impossible numbers are left out')


def crew(folder):
    """Every way of sharing the work gives the same robot, and a part that Open CASCADE crashes on
    or never finishes costs that part alone."""
    import robot as r
    if not hasattr(os, 'fork'):
        return print('NOT TESTED on Windows: sharing the work')
    keep = r.mesh, r.Crew.__init__, r.PATIENCE
    names = 'geometry.json', 'positions.bin', 'indices.bin'
    size, alone = 3, False

    def staffed(self, parts, *rest):
        keep[1](self, parts, *rest)
        self.size, self.alone = size, alone
    r.Crew.__init__ = staffed

    def run(name):
        out = folder / f'crew {name}'
        out.mkdir()
        r.convert(folder / 'robot.step', out)
        return [(out / n).read_bytes() for n in names]
    shared = run('shared')
    assert 1 <= r.room(folder / 'robot.step') and r.room(folder / 'robot.step') >= r.CREW, 'a small file needs little memory'
    alone = True
    assert run('alone') == shared, 'other processes give another robot'
    alone = False

    def heavy(shape):
        return sum(1 for _ in r.faces(shape)) == 12  # only the part made of two blocks

    tries = folder / 'tries'

    def falls(shape, *rest):
        """Dies the first time, as when the system runs out of memory."""
        if heavy(shape) and not tries.exists():
            tries.touch()
            os.kill(os.getpid(), signal.SIGKILL)
        return keep[0](shape, *rest)
    r.mesh = falls
    assert run('killed once') == shared and tries.exists()

    def crashes(shape, *rest):
        if heavy(shape):
            os.kill(os.getpid(), signal.SIGSEGV)
        return keep[0](shape, *rest)

    def hangs(shape, *rest):
        while heavy(shape):
            pass
        return keep[0](shape, *rest)
    full = json.loads(shared[0])
    for name, way in (('crash', crashes), ('hang', hangs)):
        r.mesh, r.PATIENCE = way, 1 if way is hangs else keep[2]
        got = json.loads(run(name)[0])
        assert len(got['parts']) == len(full['parts'])
        other = [p['name'] for p, f in zip(got['parts'], full['parts']) if p['volume'] != f['volume']]
        assert other and len(set(other)) == 1, other
        assert any('drawn as a box' in n and other[0] in n for n in got['notes']), got['notes']
        solid = next(p for p in got['parts'] if p['name'] == other[0])
        assert solid['count'] == 12 and solid['volume'] > 0

    # Where no fork survives, this process does the work itself.
    me, mesh_part = os.getpid(), r.Parts.mesh
    r.Parts.mesh = lambda self, *a: mesh_part(self, *a) if os.getpid() == me else os._exit(1)
    r.mesh, r.PATIENCE = keep[0], keep[2]
    assert run('no forks') == shared
    r.Parts.mesh = mesh_part
    # Nor where one hangs without using the processor, as can happen on macOS.
    probe, answer, began = r.Parts.probe, r.ANSWER, time.monotonic()
    r.Parts.probe, r.ANSWER = lambda *_: time.sleep(1000), .5
    assert run('forks hang') == shared and time.monotonic() - began < 60
    r.Parts.probe, r.ANSWER = probe, answer
    r.mesh, r.Crew.__init__, r.PATIENCE = keep
    print('Shared work gives the same robot, and a part that crashes the reader costs only itself')


def orphan(folder):
    """Killing the loader of a one-file build stops the converter, even inside Open CASCADE, and
    removes what the loader unpacked."""
    if sys.platform == 'win32':
        return print('NOT TESTED on Windows: stopping with the loader')
    tools, unpacked = str(ROOT / 'tools'), folder / '_MEI test'
    (unpacked / 'lib').mkdir(parents=True)
    # PyDLL keeps the interpreter lock, as the STEP reader does.
    child = f'import ctypes, sys; sys.path.insert(0, {tools!r}); from follow import follow; ' \
            f'sys._MEIPASS = {str(unpacked)!r}; follow(); ' \
            'print("up", flush=True); ctypes.PyDLL(None).sleep(20)'
    loader = subprocess.Popen(
        [sys.executable, '-c', 'import subprocess, sys; p = subprocess.Popen([sys.executable, "-c", '
         f'{child!r}]); p.wait()'], stdout=subprocess.PIPE, text=True)
    assert loader.stdout.readline() == 'up\n'
    loader.kill()
    loader.wait()
    began = time.monotonic()
    loader.stdout.read()  # ends when the converter's copy of the pipe closes
    while unpacked.exists() and time.monotonic() - began < 5:
        time.sleep(.05)
    assert time.monotonic() - began < 5, 'the converter outlived its loader'
    # The processes that share the work go with it, also when a damaged part never lets go of them.
    w = Writer()
    w.group('R', [(f'P{i}-1', w.part(f'P{i}', box(10 + i, 20, 30)), place((50 * i, 0, 0), 'Z', 0)) for i in range(4)])
    w.write(folder / 'four.step')
    (folder / 'four').mkdir()
    child = f"""import os, sys; sys.path.insert(0, {tools!r}); from follow import follow; follow()
import pathlib, robot
def stuck(*_):
    os.write(1, b'%d ' % os.getpid())
    while True:
        pass
def staffed(self, *a, plain=robot.Crew.__init__):
    plain(self, *a)
    self.size, self.alone = 2, False
robot.mesh, robot.Crew.__init__ = stuck, staffed
robot.convert({str(folder / 'four.step')!r}, pathlib.Path({str(folder / 'four')!r}))"""
    main = subprocess.Popen([sys.executable, '-c', child], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    pipe, stuck = main.stdout.fileno(), []
    while len(stuck) < 2:
        text = os.read(pipe, 64)
        assert text, 'the converter ended by itself'
        stuck += [int(n) for n in text.split()]
    main.kill()
    main.wait()
    # The pipe ends with the last process that holds it.
    gone = select.select([pipe], [], [], 10)[0]
    if not gone:
        for n in stuck:
            os.kill(n, signal.SIGKILL)
    assert gone and not os.read(pipe, 1), 'processes that share the work outlived the converter'
    main.stdout.close()
    print('The converter stops with its loader')


def budget(folder):
    """Over the triangle budget the heavy parts are drawn coarser, and past the limit it fails."""
    import robot as r
    keep = r.BUDGET, r.LIMIT
    full = json.loads((folder / 'out/geometry.json').read_text(encoding='utf-8'))
    r.BUDGET = full['triangles'] - 1
    (folder / 'coarse').mkdir()
    r.convert(folder / 'robot.step', folder / 'coarse')
    got = json.loads((folder / 'coarse/geometry.json').read_text(encoding='utf-8'))
    assert got['triangles'] <= r.BUDGET and any('coarsely' in n for n in got['notes']), got['notes']
    assert [p['volume'] for p in got['parts']] == [p['volume'] for p in full['parts']]
    r.LIMIT = 100
    (folder / 'over').mkdir()
    try:
        r.convert(folder / 'robot.step', folder / 'over')
        raise SystemExit('the limit did not hold')
    except ValueError:
        assert 'limit is 100' in (folder / 'over/error.txt').read_text(encoding='utf-8')
    r.BUDGET, r.LIMIT = keep
    print('Triangle budget and limit hold')


def fields(folder):
    """The packaged entry point must convert a field exactly as convert.py does."""
    outs = []
    for script in ('convert.py', 'cad.py'):
        outs.append(folder / script)
        outs[-1].mkdir()
        subprocess.run([sys.executable, '-I', str(ROOT / 'tools' / script), str(folder / 'robot.step'),
                        str(outs[-1])], check=True)
    for name in ('geometry.json', 'positions.bin', 'indices.bin'):
        assert (outs[0] / name).read_bytes() == (outs[1] / name).read_bytes(), name
    print('Field conversion is the same through both entry points')


def links(folder):
    """A STEP file can name other files as the home of its parts. None of them is ever opened."""
    away = folder / 'links'
    away.mkdir()
    w = Writer()
    w.group('R', [('Near-1', w.part('Near', box(10, 20, 30)), place((0, 0, 0), 'Z', 0)),
                  ('Far-1', w.part('Far', box(10, 20, 40)), place((50, 0, 0), 'Z', 0))])
    w.write(away / 'whole.step')
    # The form that keeps each part in a file of its own, written beside the assembly.
    w.shapes.UpdateAssemblies()
    writer, back = STEPCAFControl_Writer(), os.getcwd()
    os.chdir(away)
    try:
        assert writer.Transfer(w.doc, STEPControl_AsIs, 'part_')
        assert writer.Write('split.step') == IFSelect_RetDone
    finally:
        os.chdir(back)
    split = (away / 'split.step').read_text(encoding='utf-8')
    assert (away / 'part_Near.stp').exists() and "'part_Near.stp'" in split

    def run(step, *form):
        out = away / f'out {step.stem} {len(form)}'
        out.mkdir()
        done = subprocess.run([sys.executable, '-I', str(ROOT / 'tools/cad.py'), *form, str(step), str(out)],
                              capture_output=True)
        why = out / 'error.txt'
        return done.returncode, why.read_text(encoding='utf-8') if why.exists() else ''
    for form in ((), ('--robot',)):
        code, why = run(away / 'split.step', *form)
        assert code and why.startswith('E_CAD this STEP file keeps 2 of its parts in other files'), why
    # The same link under a whole robot's part: a drawing is passed over, a part is not. A pipe
    # that nobody writes to would hold up anything that opened it.
    whole = (away / 'whole.step').read_text(encoding='utf-8')
    near = re.search(r"#(\d+) = PRODUCT_DEFINITION\('design','',#\d+,#\d+\);", whole[whole.index("PRODUCT('Near'") - 400:])
    links = split[split.index('= DOCUMENT_PRODUCT_EQUIVALENCE') - 5:split.index('ENDSEC', split.index('DATA;'))]
    links = re.sub(r'#(\d+)', lambda m: f'#{int(m[1]) + 100000}', links[links.index('#'):])
    links = re.sub(r"(APPLIED_DOCUMENT_REFERENCE\(#\d+,'',\()#\d+", rf'\1#{near[1]}', links)
    for name, fine in (('drawing.pdf', True), ('private.stp', False), ('PRIVATE.STEP ', False), ('private', False)):
        pipe = away / name
        if hasattr(os, 'mkfifo'):
            os.mkfifo(pipe)
        named = links.replace('part_Near.stp', str(pipe).replace('\\', '\\\\')).replace('part_Far.stp', str(pipe).replace('\\', '\\\\'))
        step = away / f'to {name.strip()}.step'
        step.write_text(whole.replace('ENDSEC;\nEND-ISO', named + 'ENDSEC;\nEND-ISO'), encoding='utf-8')
        code, why = run(step, '--robot')
        assert (code == 0) == fine and (fine or 'in other files' in why), (name, code, why)
        if fine:
            got = json.loads((away / f'out {step.stem} 1' / 'geometry.json').read_text(encoding='utf-8'))
            assert [p['name'] for p in got['parts']] == ['Near', 'Far'], got['parts']
    print('A STEP file opens no other file')


def pieces():
    """The fallbacks a clean assembly never reaches."""
    import robot as r
    for shape, volume, com, tensor in (box(10, 20, 30), pair()):
        xyz, tri, bad = r.mesh(shape, 40, 0)
        v, c, i = r.mesh_solid(xyz, tri)
        assert not bad and np.isclose(v, volume) and np.allclose(c, com) and np.allclose(i, tensor, atol=1e-6 * tensor.max())
        v, c, i = r.solid(shape.Reversed())
        assert np.isclose(v, volume) and np.allclose(c, com) and np.allclose(i, tensor, atol=1e-6 * tensor.max())
    # A plate drawn at an angle in its own frame has its true size, and a plain one keeps its own.
    turned = matrix(place((5, 5, 5), 'Y', 45))[:, :3]
    flat = r.box_mesh(np.zeros(3), np.array([90., 12, 60]))[0]
    assert np.allclose(sorted(r.extent(flat @ turned.T)), [12, 60, 90], atol=.01)
    assert np.allclose(r.extent(flat), [90, 12, 60])
    assert np.allclose(r.extent(flat * [1, 0, 1]), [90, 0, 60])
    v, c, i = r.mesh_solid(*r.box_mesh(np.zeros(3), np.array([10., 20, 30])))
    assert np.isclose(v, 6000) and np.allclose(c, [5, 10, 15])
    fine, coarse = (len(r.mesh(cylinder(25, 500)[0], 500, level)[1]) for level in (0, 2))
    assert coarse < fine
    print('Mesh volume, inside-out solids, tight size, box stand-in and coarser meshing passed')


if __name__ == '__main__':
    if sys.argv[1:2] == ['--write']:
        write(Path(sys.argv[2]))
    else:
        with tempfile.TemporaryDirectory(dir=ROOT / 'work', prefix='robot é ') as tmp:
            check(Path(tmp))
            unnamed(Path(tmp))
            units(Path(tmp))
            names(Path(tmp))
            mirrored(Path(tmp))
            damaged(Path(tmp))
            budget(Path(tmp))
            fields(Path(tmp))
            crew(Path(tmp))
            links(Path(tmp))
            orphan(Path(tmp))
        pieces()
