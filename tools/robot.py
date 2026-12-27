"""Robot STEP converter: one entry per part occurrence, with its placement, mesh and solid
properties. Output is little-endian metres in the assembly frame. src/cad/import.rs reads it.

Unlike a field, a robot with a few bad faces is still useful, so problems become notes.
"""
import array
import collections
import json
import os
import re
import shutil
import signal
import sys
import time

# convert.py caps this process at a field's CPU time as it loads. Robots have their own cap: it
# only matters when the caller died without killing us, and it counts every meshing thread.
if sys.platform != 'win32':
    import resource
    setrlimit, resource.setrlimit = resource.setrlimit, lambda *_: None
    import convert as field
    resource.setrlimit = setrlimit
    resource.setrlimit(resource.RLIMIT_CPU, (7200, 7210))
else:
    import convert as field
import numpy as np
from shapely import MultiPoint
from OCP.BRep import BRep_Tool
from OCP.BRepGProp import BRepGProp
from OCP.BRepMesh import BRepMesh_IncrementalMesh
from OCP.BRepTools import BRepTools
from OCP.Bnd import Bnd_Box
from OCP.BRepBndLib import BRepBndLib
from OCP.GProp import GProp_GProps
from OCP.IFSelect import IFSelect_RetDone
from OCP.STEPCAFControl import STEPCAFControl_Reader
from OCP.TCollection import TCollection_AsciiString, TCollection_ExtendedString
from OCP.TDataStd import TDataStd_TreeNode
from OCP.TDF import TDF_AttributeIterator, TDF_Label, TDF_LabelSequence, TDF_Tool
from OCP.TDocStd import TDocStd_Document
from OCP.TopAbs import TopAbs_FACE, TopAbs_REVERSED, TopAbs_SOLID
from OCP.TopExp import TopExp_Explorer
from OCP.TopLoc import TopLoc_Location
from OCP.TopoDS import TopoDS
from OCP.XCAFDoc import XCAFDoc_DocumentTool, XCAFDoc_Material, XCAFDoc_ShapeTool as ST

PARTS = 20_000
# Above the budget the heaviest parts are meshed again, coarser. Above the limit we give up.
BUDGET = 3_000_000
LIMIT = 8_000_000
# Coarseness steps: a factor on the chord error and the angle between facets, rad.
LEVELS = ((1, .5), (3, .8), (8, 1.3))
# mm. Nothing on a robot is a kilometre away: a number in the file is damaged.
AWAY = 1e6


def chord(size):
    """Chord error for a part whose diagonal is `size`, mm. A screw needs a finer one than a
    frame rail, and nothing on a robot needs better than 0.05."""
    return min(max(size * .004, .05), .5)


def attributes(label):
    it = TDF_AttributeIterator(label)
    while it.More():
        yield it.Value()
        it.Next()


def material(label):
    """The material the STEP file names for a part, if any. A tree node links the two. Read
    through the iterator: a node fetched with FindAttribute is a detached copy, and following
    its father crashes."""
    for node in attributes(label):
        if isinstance(node, TDataStd_TreeNode) and node.HasFather():
            for found in attributes(node.Father().Label()):
                if isinstance(found, XCAFDoc_Material) and found.GetName():
                    return found.GetName().ToCString().strip()[:160] or None
    return None


def instance_name(label, seen):
    """An occurrence's own name. SolidWorks leaves it out and only an internal id (NAUO12) is
    left, so count the occurrences of that product under this parent instead."""
    ref = TDF_Label()
    product = field.label_name(ref).strip() if ST.GetReferredShape_s(label, ref) else ''
    seen[product] += 1
    name = field.label_name(label).strip()
    if not name or re.fullmatch(r'NAUO\d+', name):
        name = f'{product or "part"} <{seen[product]}>'
    return name[:300]


def walk(label, loc, path, tint=None):
    """Leaf occurrences under a label: (product label, placement, instance path, color)."""
    if len(path) > 64:
        raise ValueError('E_CAD the assembly is nested more than 64 levels deep')
    if ST.IsReference_s(label):
        ref = TDF_Label()
        if not ST.GetReferredShape_s(label, ref):
            raise ValueError('E_CAD the STEP file refers to a missing component')
        yield from walk(ref, loc.Multiplied(ST.GetLocation_s(label)), path,
                        field.label_color(label) or tint)
    elif ST.IsAssembly_s(label):
        seq, seen = TDF_LabelSequence(), collections.Counter()
        ST.GetComponents_s(label, seq)
        for item in field.children(seq):
            yield from walk(item, loc, path + [instance_name(item, seen)], tint)
    else:
        yield label, loc, path, field.part_color(label) or tint


def display_name(label, path):
    """Onshape writes every product as "0" and keeps the real name on the occurrence. A number like
    217-2600 is a vendor's part and keeps its name."""
    own = field.label_name(label).strip()
    names = [own, *(re.sub(r'\s*<\d+>$', '', p) for p in reversed(path))]
    real = (n for n in names if not re.fullmatch(r'\W*\d{0,2}\W*', n))
    return next(real, own or 'part')[:300]


def faces(shape):
    it = TopExp_Explorer(shape, TopAbs_FACE)
    while it.More():
        yield TopoDS.Face_s(it.Current())
        it.Next()


def mesh(shape, size, level):
    """Triangles of a shape in its own frame, mm, and how many faces could not be meshed."""
    scale, angle = LEVELS[level]
    if level:
        BRepTools.Clean_s(shape)
    try:
        BRepMesh_IncrementalMesh(shape, chord(size) * scale, False, angle, True)
    except Exception as e:  # OCCT raises on some invalid shapes; faces are retried one by one.
        print('Mesh retry', e, file=sys.stderr)
    xyz, idx, missing = array.array('d'), array.array('I'), 0
    for face in faces(shape):
        loc = TopLoc_Location()
        tri = BRep_Tool.Triangulation_s(face, loc)
        flip = face.Orientation() == TopAbs_REVERSED
        if tri is None:
            try:
                BRepMesh_IncrementalMesh(face, .1, False, .35, False)
                tri = BRep_Tool.Triangulation_s(face, loc)
                patches = None if tri else field.recover(face)
            except Exception:
                tri, patches = None, None
            if tri is None:
                if not patches:
                    missing += 1
                for t in patches or ():
                    for corner in reversed(t) if flip else t:
                        idx.append(len(xyz) // 3)
                        xyz.extend(corner)
                continue
        move, base = loc.Transformation(), len(xyz) // 3 - 1
        for i in range(1, tri.NbNodes() + 1):
            xyz.extend(tri.Node(i).Transformed(move).Coord())
        for i in range(1, tri.NbTriangles() + 1):
            a, b, c = tri.Triangle(i).Get()
            idx.extend((a + base, c + base, b + base) if flip else (a + base, b + base, c + base))
    return np.array(xyz).reshape(-1, 3), np.array(idx, 'u4').reshape(-1, 3), missing


def extent(xyz):
    """Sides of the tightest box around a part, over turns about each of its own axes. Plates are
    often drawn at 45 degrees, where the plain box says nothing useful about the size."""
    best = xyz.max(0) - xyz.min(0)
    for k in range(3):
        # Without height there is no volume to compare, and a line has no rectangle.
        flat = MultiPoint(np.unique(np.delete(xyz, k, 1).round(3), axis=0)).convex_hull
        if best.min() <= 0 or flat.geom_type != 'Polygon':
            break
        corners = np.array(flat.minimum_rotated_rectangle.exterior.coords)
        a, b = np.linalg.norm(corners[1] - corners[0]), np.linalg.norm(corners[2] - corners[1])
        turned = np.array([a, b, np.ptp(xyz[:, k])])
        # Rounding must not turn a box that already fits.
        if turned.prod() < .99 * best.prod():
            best = turned
    return best


def box_mesh(low, high):
    """Stands in for a solid no face of which could be meshed."""
    xyz = np.array([[(low, high)[i >> k & 1][k] for k in range(3)] for i in range(8)])
    quads = ((0, 2, 3, 1), (4, 5, 7, 6), (0, 1, 5, 4), (2, 6, 7, 3), (0, 4, 6, 2), (1, 3, 7, 5))
    return xyz, np.array([t for a, b, c, d in quads for t in ((a, b, c), (a, c, d))], 'u4')


def sane(found, low, high, slack):
    volume, com, inertia = found
    size = high - low + 2 * slack
    return (np.isfinite(volume) and np.isfinite(com).all() and np.isfinite(inertia).all()
            and 0 < volume <= np.prod(size) * 1.001 and (com >= low - slack).all()
            and (com <= high + slack).all())


def solid(shape):
    """Volume, centroid and inertia tensor about it, unit density, mm, over the solids only: the
    integral over an open surface means nothing. None when there is no solid."""
    total, any_solid = GProp_GProps(), False
    it = TopExp_Explorer(shape, TopAbs_SOLID)
    while it.More():
        one = GProp_GProps()
        BRepGProp.VolumeProperties_s(it.Current(), one, True)
        if one.Mass() < 0:  # written inside out
            one = GProp_GProps()
            BRepGProp.VolumeProperties_s(it.Current().Reversed(), one, True)
        total.Add(one)
        any_solid = True
        it.Next()
    if not any_solid:
        return None
    m = total.MatrixOfInertia()
    return (total.Mass(), np.array(total.CentreOfMass().Coord()),
            np.array([[m.Value(i, j) for j in (1, 2, 3)] for i in (1, 2, 3)]))


def mesh_solid(xyz, tri):
    """The same from a closed mesh, by summing signed tetrahedra to a point inside."""
    mid = (xyz.min(0) + xyz.max(0)) / 2
    p = xyz[tri] - mid
    v = np.einsum('ij,ij->i', p[:, 0], np.cross(p[:, 1], p[:, 2])) / 6
    volume = v.sum()
    if not abs(volume) > 0:
        return 0., mid, np.zeros((3, 3))
    s = p.sum(1)
    com = (v[:, None] * s).sum(0) / 4 / volume
    second = (np.einsum('i,ij,ik->jk', v, s, s) + np.einsum('i,inj,ink->jk', v, p, p)) / 20
    second -= volume * np.outer(com, com)
    return abs(volume), com + mid, np.sign(volume) * (np.trace(second) * np.eye(3) - second)


def named(names):
    """Up to five of the names in a counter, most frequent first, for a note."""
    top = [n for n, _ in names.most_common(5)]
    return ', '.join(top) + (f' and {len(names) - 5} more' if len(names) > 5 else '')


def are(n, word='part'):
    return f'{n} {word} is' if n == 1 else f'{n} {word}s are'


def convert(source, out):
    """Writes geometry.json, positions.bin and indices.bin into `out`, or error.txt with one plain
    sentence for the user when it cannot."""
    try:
        run(source, out)
    except Exception as e:
        text = str(e) if str(e).startswith('E_') else f'E_CAD the converter failed: {e}'
        (out / 'error.txt').write_text(text[:1000], encoding='utf-8')
        raise


def run(source, out):
    if sys.byteorder != 'little':
        raise ValueError('E_CAD little endian host required')
    if sys.platform != 'win32':
        follow()
    reader = STEPCAFControl_Reader()
    doc = TDocStd_Document(TCollection_ExtendedString('BinXCAF'))
    print('Reading', file=sys.stderr)
    if reader.ReadFile(str(source)) != IFSelect_RetDone or not reader.Transfer(doc):
        raise ValueError('E_CAD this is not a STEP file the converter can read')
    roots = TDF_LabelSequence()
    XCAFDoc_DocumentTool.ShapeTool_s(doc.Main()).GetFreeShapes(roots)
    roots = list(field.children(roots))
    leaves, tops = [], collections.Counter()
    for root in roots:
        # One root is the robot itself and not an instance in it. Several are siblings.
        name = field.label_name(root).strip()
        top = [name or 'part'] if len(roots) > 1 or not ST.IsAssembly_s(root) else []
        tops[name] += 1
        if tops[name] > 1:
            top = [f'{top[0]} <{tops[name]}>']
        for leaf in walk(root, TopLoc_Location(), top):
            leaves.append(leaf)
            if len(leaves) > PARTS:
                raise ValueError(f'E_CAD the assembly has more than {PARTS} parts')
    title = field.label_name(roots[0]).strip()[:300] if len(roots) == 1 else ''

    # Each distinct product once, however often it occurs.
    entries, shapes, uses = [], {}, collections.Counter()
    names = {}
    for label, _, path, _ in leaves:
        key = TCollection_AsciiString()
        TDF_Tool.Entry_s(label, key)
        key = key.ToCString()
        entries.append(key)
        uses[key] += 1
        if key not in shapes:
            shapes[key] = ST.GetShape_s(label)
            names[key] = display_name(label, path)
    print('Meshing', len(shapes), 'distinct parts,', len(leaves), 'in all', file=sys.stderr)
    meshes, sizes, level = {}, {}, collections.Counter()
    said = time.monotonic()
    for n, (key, shape) in enumerate(shapes.items()):
        box = Bnd_Box()
        try:
            BRepBndLib.Add_s(shape, box, False)
        except Exception:
            pass
        sizes[key] = 0. if box.IsVoid() else box.SquareExtent() ** .5
        meshes[key] = mesh(shape, sizes[key], 0)
        if time.monotonic() - said > 2:
            said = time.monotonic()
            print('Meshed', n + 1, 'of', len(shapes), file=sys.stderr)

    def triangles():
        return sum(len(meshes[k][1]) * n for k, n in uses.items())
    before = triangles()
    for step in range(1, len(LEVELS)):
        total = triangles()
        if total <= BUDGET:
            break
        print('Coarsening from', total, 'triangles', file=sys.stderr)
        for key in shapes:
            # Only parts with more than their share: the small ones have nothing to give.
            if len(meshes[key][1]) > BUDGET / len(leaves):
                coarse = mesh(shapes[key], sizes[key], step)
                if len(coarse[1]) < len(meshes[key][1]) and coarse[2] <= meshes[key][2]:
                    meshes[key], level[key] = coarse, step
    vertices = sum(len(meshes[k][0]) * n for k, n in uses.items())
    if triangles() > LIMIT or vertices > 2 * LIMIT:
        raise ValueError(f'E_CAD the assembly needs {triangles()} triangles and the limit is '
                         f'{LIMIT}. Leave out decorative parts such as threads and cables.')
    notes = []
    if level:
        notes.append(f'{are(sum(uses[k] for k in level))} drawn more coarsely to keep the robot '
                     f'at {triangles()} triangles instead of {before}.')

    missing, boxed, sheet, measured, empty, lost = (collections.Counter() for _ in range(6))
    props, extents = {}, {}
    for key, shape in list(shapes.items()):
        xyz, tri, bad = meshes[key]
        n, name = uses[key], names[key]
        if bad:
            missing[name] += bad
        found = None
        try:
            found = solid(shape)
        except Exception as e:
            print('Volume failed:', name, e, file=sys.stderr)
            found = (np.nan, np.zeros(3), np.zeros((3, 3)))
        if not len(tri):
            box = Bnd_Box()
            BRepBndLib.Add_s(shape, box, False)
            # Sketches, axes and points have no body. A solid that would not mesh does.
            if found is None or box.IsVoid():
                empty[name] += n
                del shapes[key]
                continue
            box = np.array(box.Get())
            xyz, tri = box_mesh(box[:3], box[3:])
            boxed[name] += n
        if not (abs(xyz) < AWAY).all():  # also true of NaN
            lost[name] += n
            del shapes[key]
            continue
        low, high = xyz.min(0), xyz.max(0)
        if found is None:
            sheet[name] += n
            found = (0., (low + high) / 2, np.zeros((3, 3)))
        elif not sane(found, low, high, 4 * chord(sizes[key])):
            measured[name] += n
            found = mesh_solid(xyz, tri)
            if not sane(found, low, high, 1e-6):
                found = (0., (low + high) / 2, np.zeros((3, 3)))
        meshes[key], props[key], extents[key] = (xyz, tri, bad), found, extent(xyz)
    if missing:
        notes.append(f'{are(sum(missing.values()), "face")} damaged and not drawn, in {named(missing)}.')
    if boxed:
        notes.append(f'{are(sum(boxed.values()))} drawn as a box because the shape is damaged: {named(boxed)}.')
    if measured:
        notes.append(f'{are(sum(measured.values()))} not a clean closed solid, so the volume comes '
                     f'from the drawn mesh: {named(measured)}.')
    if sheet:
        notes.append(f'{are(sum(sheet.values()))} made of surfaces with no solid, so there is no '
                     f'volume to weigh: {named(sheet)}.')
    if empty:
        notes.append(f'{are(sum(empty.values()), "item")} left out for having no body (sketches, '
                     'points or curves).')

    parts, vertices, count = [], 0, 0
    with (out / 'positions.bin').open('xb') as pos, (out / 'indices.bin').open('xb') as idx:
        for (label, loc, path, color), key in zip(leaves, entries):
            if key not in shapes:
                continue
            xyz, tri, _ = meshes[key]
            volume, com, inertia = props[key]
            move = loc.Transformation()
            m = np.array([[move.Value(r, c) for c in (1, 2, 3, 4)] for r in (1, 2, 3)])
            # A STEP placement may mirror or scale. `scale` is negative for a mirror.
            scale = move.ScaleFactor()
            r = m[:, :3] / abs(scale)
            world = xyz @ m[:, :3].T + m[:, 3]
            if not (abs(world) < AWAY).all():
                lost[names[key]] += 1
                continue
            world = (world / 1000).astype('<f4')
            q, inertia = move.GetRotation(), r @ inertia @ r.T * abs(scale) ** 5 * 1e-15
            part = dict(
                name=names[key], path=path, first=count, count=len(tri),
                position=(m[:, 3] / 1000).tolist(), rotation=[q.X(), q.Y(), q.Z(), q.W()],
                box=[world.min(0).tolist(), world.max(0).tolist()],
                # Of the part itself, in no fixed order. `box` depends on how it is turned.
                size=(extents[key] * abs(scale) / 1000).tolist(),
                volume=volume * abs(scale) ** 3 * 1e-9,
                com=((m[:, :3] @ com + m[:, 3]) / 1000).tolist(),
                inertia=[inertia[i][j] for i, j in ((0, 0), (1, 1), (2, 2), (0, 1), (0, 2), (1, 2))])
            if color:
                part['color'] = color
            if made := material(label):
                part['material'] = made
            parts.append(part)
            world.tofile(pos)
            ((tri[:, ::-1] if scale < 0 else tri) + vertices).astype('<u4').tofile(idx)
            vertices += len(xyz)
            count += len(tri)
    if lost:
        notes.append(f'{are(sum(lost.values()))} left out because the file gives an impossible size '
                     f'or place: {named(lost)}.')
    if not parts:
        raise ValueError('E_CAD the STEP file holds no solid or surface parts')
    print(len(parts), 'parts,', count, 'triangles', file=sys.stderr)
    (out / 'geometry.json').write_text(json.dumps(
        dict(unit='m', name=title, vertices=vertices, triangles=count, parts=parts, notes=notes),
        allow_nan=False), encoding='utf-8')


def follow():
    """A one-file build runs this as a child of its own loader. Cancelling an import kills only the
    loader, so stop when it goes. A process of its own watches: Open CASCADE holds the interpreter
    for as long as it reads, which on a damaged file can be forever, and no thread runs then."""
    me, parent = os.getpid(), os.getppid()
    unpacked = getattr(sys, '_MEIPASS', '')
    if os.fork():
        return
    signal.signal(signal.SIGINT, signal.SIG_IGN)
    for stream in range(3):  # whoever reads our output must not wait for the watcher
        os.close(stream)
    while os.getppid() == me:
        try:
            os.kill(parent, 0)
        except ProcessLookupError:
            os.kill(me, signal.SIGKILL)
            # The loader unpacked the whole converter here and can no longer clean up.
            if os.path.basename(unpacked).startswith('_MEI'):
                shutil.rmtree(unpacked, ignore_errors=True)
        except PermissionError:
            pass
        time.sleep(.5)
    os._exit(0)
