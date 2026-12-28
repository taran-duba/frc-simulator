"""Robot STEP converter: one entry per part occurrence, with its placement, mesh and solid
properties. Output is little-endian metres in the assembly frame. src/cad/import.rs reads it.

Unlike a field, a robot with a few bad faces is still useful, so problems become notes.
"""
import array
import collections
import gc
import json
import multiprocessing.connection
import os
import re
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
import follow
from shapely import MultiPoint
from OCP.BRep import BRep_Tool
from OCP.BRepGProp import BRepGProp
from OCP.BRepMesh import BRepMesh_IncrementalMesh
from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox
from OCP.BRepTools import BRepTools
from OCP.Bnd import Bnd_Box
from OCP.BRepBndLib import BRepBndLib
from OCP.GProp import GProp_GProps
from OCP.IFSelect import IFSelect_RetDone
from OCP.Resource import Resource_DataMapOfAsciiStringAsciiString
from OCP.ShapeFix import ShapeFix_Shape
from OCP.STEPCAFControl import STEPCAFControl_Reader
from OCP.STEPConstruct import STEPConstruct, STEPConstruct_UnitContext
from OCP.StepShape import StepShape_ShapeRepresentation
from OCP.TCollection import TCollection_AsciiString, TCollection_ExtendedString
from OCP.TDataStd import TDataStd_TreeNode
from OCP.TDF import TDF_AttributeIterator, TDF_Label, TDF_LabelSequence, TDF_Tool
from OCP.TDocStd import TDocStd_Document
from OCP.TopAbs import TopAbs_COMPOUND, TopAbs_FACE, TopAbs_REVERSED, TopAbs_SOLID
from OCP.TopExp import TopExp_Explorer
from OCP.TopLoc import TopLoc_Location
from OCP.TopoDS import TopoDS, TopoDS_Builder, TopoDS_Compound, TopoDS_Iterator
from OCP.TopTools import TopTools_IndexedMapOfShape
from OCP.XCAFDoc import XCAFDoc_DocumentTool, XCAFDoc_Material, XCAFDoc_ShapeTool as ST

PARTS = 20_000
# Above the budget the heaviest parts are meshed again, coarser. Above the limit we give up.
BUDGET = 3_000_000
LIMIT = 8_000_000
# Coarseness steps: a factor on the chord error and the angle between facets, rad.
LEVELS = ((1, .5), (3, .8), (8, 1.3))
# Processes that work on parts at once, and the CPU seconds one part may take, s. A healthy part
# needs a few; on a damaged one Open CASCADE can loop forever.
CREW = 8
PATIENCE = 600
# Seconds a new process gets for its first small task before we do without any.
ANSWER = 20
# mm. Nothing on a robot is a kilometre away: a number in the file is damaged.
AWAY = 1e6


def say(text):
    """Tells the user what is going on. src/cad/import.rs passes these lines on."""
    print('PROGRESS', text, file=sys.stderr, flush=True)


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


def mesh(shape, size, level, threads=False):
    """Triangles of a shape in its own frame, mm, and how many faces could not be meshed."""
    scale, angle = LEVELS[level]
    try:
        BRepMesh_IncrementalMesh(shape, chord(size) * scale, False, angle, threads)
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
    BRepTools.Clean_s(shape)  # The arrays have it now, and another level starts afresh.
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


def tolerances(reader):
    """The precision each STEP product states for itself, mm: a map of shapes and a list to look
    up by their number in it. The reader heals with these."""
    session = reader.Reader().WS().TransferReader().TransientProcess()
    index, found = TopTools_IndexedMapOfShape(), [None]
    for i in range(1, session.NbMapped() + 1):
        rep = session.Mapped(i)
        if not isinstance(rep, StepShape_ShapeRepresentation):
            continue
        context, units = rep.ContextOfItems(), STEPConstruct_UnitContext()
        if hasattr(context, 'GlobalUnitAssignedContext'):
            units.ComputeFactors(context.GlobalUnitAssignedContext())
        if hasattr(context, 'GlobalUncertaintyAssignedContext'):
            units.ComputeTolerance(context.GlobalUncertaintyAssignedContext())
        own = units.Uncertainty() * units.LengthFactor() if units.HasUncertainty() else None
        for j in range(1, rep.NbItems() + 1):
            shape = STEPConstruct.FindShape_s(session, rep.ItemsValue(j))
            if not shape.IsNull() and index.Add(shape.Located(TopLoc_Location())) == len(found):
                found.append(own)
    return index, found


def read(source):
    """The document in a STEP file with the shapes just as written, and their tolerances. Healing
    them is most of the work of reading a robot, and the reader does it on one processor, one
    face after another. `Parts.healed` does the same to each part on its own."""
    reader = STEPCAFControl_Reader()
    doc = TDocStd_Document(TCollection_ExtendedString('BinXCAF'))
    say(f'Reading the file, {os.path.getsize(source) / 1e6:.0f} MB')
    if reader.ReadFile(str(source)) != IFSelect_RetDone:
        raise ValueError('E_CAD this is not a STEP file the converter can read')
    say('Finding the parts')
    off = Resource_DataMapOfAsciiStringAsciiString()
    for what in ('FreeShell', 'FreeFace', 'FreeWire', 'SameParameter', 'Solid', 'VertexPosition', 'VertexTol'):
        off.Bind(TCollection_AsciiString(f'FixShape.Fix{what}Mode'), TCollection_AsciiString('0'))
    reader.SetShapeFixParameters(off)  # Ignored without a word before a file is open.
    if not reader.Transfer(doc):
        raise ValueError('E_CAD this is not a STEP file the converter can read')
    return doc, tolerances(reader)


class Parts:
    """The distinct parts of a robot by number, and what has been worked out about them. Every
    answer depends on the part alone, so it does not matter which process gives it, or whether
    it had to start over."""

    def __init__(self, shapes, tolerances, threads=False):
        self.shapes, self.threads = shapes, threads
        self.index, self.tolerance = tolerances
        self.ready, self.made = {}, {}

    def heal(self, shape):
        """As the STEP reader does it: each item of a product, at the product's own precision."""
        at = self.index.FindIndex(shape.Located(TopLoc_Location()))
        if not at and shape.ShapeType() == TopAbs_COMPOUND:
            build, whole, it = TopoDS_Builder(), TopoDS_Compound(), TopoDS_Iterator(shape)
            build.MakeCompound(whole)
            while it.More():
                build.Add(whole, self.heal(it.Value()))
                it.Next()
            return whole
        precision = self.tolerance[at] or .001
        fix = ShapeFix_Shape(shape)
        fix.SetPrecision(precision)
        fix.SetMinTolerance(1e-7)
        fix.SetMaxTolerance(max(precision, 1.))
        try:
            fix.Perform()
            return fix.Shape()
        except Exception as e:  # The shape as written may still do.
            print('Healing failed', e, file=sys.stderr)
            return shape

    def healed(self, n):
        """Part `n`, and the diagonal of its box, mm."""
        if n not in self.ready:
            shape, box = self.heal(self.shapes[n]), Bnd_Box()
            try:
                BRepBndLib.Add_s(shape, box, False)
            except Exception:
                pass
            self.ready[n] = shape, 0. if box.IsVoid() else box.SquareExtent() ** .5
        return self.ready[n]

    def mesh(self, n, level):
        """Meshes part `n`. Gives its vertices, triangles and faces that could not be meshed."""
        if (n, level) not in self.made:
            self.made[n, level] = mesh(*self.healed(n), level, self.threads)
        xyz, tri, missing = self.made[n, level]
        return len(xyz), len(tri), missing

    def measure(self, n, level):
        """Everything about part `n` drawn at `level`, and what had to be done to get it. None
        when it has no body, or an impossible one ('lost')."""
        self.mesh(n, level)
        (xyz, tri, _), (shape, size) = self.made[n, level], self.healed(n)
        said = []
        try:
            found = solid(shape)
        except Exception as e:
            print('Volume failed', e, file=sys.stderr)
            found = (np.nan, np.zeros(3), np.zeros((3, 3)))
        if not len(tri):
            # Sketches, axes and points have no body. A solid that would not mesh does.
            if found is None:
                return None, ['empty']
            xyz, tri = outline(shape)
            if not len(tri):
                return None, ['empty']
            said.append('boxed')
        if not (abs(xyz) < AWAY).all():  # also true of NaN
            return None, ['lost']
        low, high = xyz.min(0), xyz.max(0)
        if found is None:
            said.append('sheet')
            found = (0., (low + high) / 2, np.zeros((3, 3)))
        elif not sane(found, low, high, 4 * chord(size)):
            said.append('measured')
            found = mesh_solid(xyz, tri)
            if not sane(found, low, high, 1e-6):
                found = (0., (low + high) / 2, np.zeros((3, 3)))
        self.forget(n)
        return (xyz, tri, found, extent(xyz)), said

    def probe(self, _):
        """A little of everything the work needs."""
        cube = BRepPrimAPI_MakeBox(1., 2., 3.).Shape()
        BRepMesh_IncrementalMesh(cube, .1, False, .5, False)
        corners = np.array([[x, y, z] for x in (0., 1.) for y in (0., 2.) for z in (0., 3.)])
        return abs(solid(cube)[0] - 6) < 1e-6 and abs(extent(corners).prod() - 6) < 1e-6

    def forget(self, n):
        self.ready.pop(n, None)
        for level in range(len(LEVELS)):
            self.made.pop((n, level), None)


def outline(shape):
    """A box in place of a shape that cannot be drawn, or no triangles when it has no size."""
    box = Bnd_Box()
    BRepBndLib.Add_s(shape, box, False)
    if box.IsVoid():
        return np.zeros((0, 3)), np.zeros((0, 3), 'u4')
    box = np.array(box.Get())
    return box_mesh(box[:3], box[3:])


def room(source):
    """How many processes fit in this computer's memory. Measured on robots of 100 to 320 MB: the
    file takes about five times its size once read, and each process adds about twice its size."""
    try:
        memory = os.sysconf('SC_PHYS_PAGES') * os.sysconf('SC_PAGE_SIZE')
    except (AttributeError, OSError, ValueError):
        return CREW
    size = os.path.getsize(source)
    return max(1, int((memory * .6 - 5 * size) / (2 * size + 1)))


class Crew:
    """Processes that share the parts. Open CASCADE works on one part at a time and holds the
    interpreter meanwhile, so threads would not help. Each is a fork of this process and so has
    the parts already. One that dies takes only the part it was working on with it. Without fork
    (Windows), or where forks do not live, this process does everything itself."""

    def __init__(self, parts, most=CREW):
        cores = len(os.sched_getaffinity(0)) if hasattr(os, 'sched_getaffinity') else os.cpu_count() or 1
        self.parts, self.size = parts, min(cores, CREW, most, len(parts.shapes))
        self.alone = not hasattr(os, 'fork') or self.size < 2
        self.staff, self.owner, self.deaths, self.proven = {}, {}, collections.Counter(), False

    def hire(self):
        ours, theirs = multiprocessing.connection.Pipe()
        sys.stderr.flush()
        pid = os.fork()
        if pid:
            theirs.close()
            self.staff[ours] = pid
            return ours
        try:
            follow.join()  # Closing the pipe does not stop one that Open CASCADE holds.
            # Were these left open here, nobody would notice when this process's parent goes.
            for other in (ours, *self.staff):
                other.close()
            while True:
                task, n, args = theirs.recv()
                signal.setitimer(signal.ITIMER_PROF, PATIENCE)  # ends the process
                try:
                    answer = True, getattr(self.parts, task)(n, *args)
                except Exception as e:
                    answer = False, f'{type(e).__name__}: {e}'
                signal.setitimer(signal.ITIMER_PROF, 0)
                theirs.send(answer)
        except (EOFError, OSError):
            pass
        finally:
            os._exit(0)

    def bury(self, worker):
        """Takes a dead process off the books. Whatever it had worked out is gone, and another
        works it out again. True when it was stopped for taking too long."""
        _, status = os.waitpid(self.staff.pop(worker), 0)
        worker.close()
        self.owner = {n: w for n, w in self.owner.items() if w is not worker}
        return os.WIFSIGNALED(status) and os.WTERMSIG(status) == signal.SIGPROF

    def lives(self):
        """Whether a fork can work here. On macOS one can hang instead of dying, when a system
        library was in use before, and nothing would ever come back from it."""
        try:
            worker = self.hire()
            worker.send(('probe', 0, ()))
            return worker.poll(ANSWER) and worker.recv() == (True, True)
        except (EOFError, OSError):
            return False

    def run(self, task, jobs):
        """Yields (part, answer) for jobs of (part, *arguments), in no fixed order. The answer is
        None for a part that Open CASCADE cannot take."""
        waiting, busy = collections.deque(jobs), {}
        if not self.alone and not self.staff and not self.lives():
            print('Working without other processes', file=sys.stderr)
            self.alone = True
            self.dismiss()
        while waiting or busy:
            if self.alone:
                n, *args = waiting.popleft()
                yield n, getattr(self.parts, task)(n, *args)
                continue
            while waiting and len(self.staff) < self.size:
                self.hire()
            for worker in [w for w in self.staff if w not in busy]:
                # A part stays with the process that healed it.
                job = next((j for j in waiting if self.owner.get(j[0], worker) is worker), None)
                if job is None:
                    continue
                waiting.remove(job)
                self.owner[job[0]], busy[worker] = worker, job
                try:
                    worker.send((task, job[0], job[1:]))
                except OSError:  # Dead already. Its end of the pipe says so below.
                    pass
            for worker in multiprocessing.connection.wait(list(busy)):
                job = busy.pop(worker)
                try:
                    good, answer = worker.recv()
                except (EOFError, OSError):
                    slow = self.bury(worker)
                    self.deaths[job[0]] += 1
                    print('Lost a process on part', job[0], file=sys.stderr)
                    if not self.proven and sum(self.deaths.values()) > 2 * self.size:
                        print('Working without other processes', file=sys.stderr)
                        self.alone = True
                        waiting.extend([job, *busy.values()])
                        self.dismiss()
                        busy = {}
                        break
                    if slow or self.deaths[job[0]] > 1:
                        yield job[0], None
                    else:
                        waiting.append(job)
                    continue
                if not good:
                    raise ValueError(answer)
                self.proven = True
                yield job[0], answer

    def dismiss(self):
        for worker, pid in self.staff.items():
            worker.close()
            os.kill(pid, signal.SIGKILL)
            os.waitpid(pid, 0)
        self.staff, self.owner = {}, {}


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
    doc, exact = read(source)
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
    products, entries, shapes, uses, names = {}, [], [], [], []
    for label, _, path, _ in leaves:
        key = TCollection_AsciiString()
        TDF_Tool.Entry_s(label, key)
        n = products.setdefault(key.ToCString(), len(shapes))
        if n == len(shapes):
            shapes.append(ST.GetShape_s(label))
            names.append(display_name(label, path))
            uses.append(0)
        entries.append(n)
        uses[n] += 1
    # The largest first, so that no process is left alone with one at the end.
    order = sorted(range(len(shapes)), key=lambda n: -sum(1 for _ in faces(shapes[n])))
    print('Meshing', len(shapes), 'distinct parts,', len(leaves), 'in all', file=sys.stderr)
    crew = Crew(Parts(shapes, exact, threads=not hasattr(os, 'fork')), room(source))
    gc.freeze()  # Collecting garbage would copy every page a fork still shares.
    try:
        drawn, notes = draw(crew, order, uses)
        broken = {n for n, (_, count, _) in enumerate(drawn[0]) if count is None}
        done = work(crew, 'measure', [(n, drawn[1][n]) for n in order if n not in broken], 'Weighing')
    finally:
        crew.dismiss()

    missing, tally = collections.Counter(), collections.defaultdict(collections.Counter)
    solids = []
    for n, name in enumerate(names):
        found, said = done.get(n) or damaged(shapes[n])
        if (bad := drawn[0][n][2]) and found:
            missing[name] += bad
        for what in said:
            tally[what][name] += uses[n]
        solids.append(found)
    boxed, measured, sheet, empty, lost = (tally[k] for k in ('boxed', 'measured', 'sheet', 'empty', 'lost'))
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

    say('Writing the model')
    parts, vertices, count = [], 0, 0
    with (out / 'positions.bin').open('xb') as pos, (out / 'indices.bin').open('xb') as idx:
        for (label, loc, path, color), n in zip(leaves, entries):
            if solids[n] is None:
                continue
            xyz, tri, (volume, com, inertia), sides = solids[n]
            move = loc.Transformation()
            m = np.array([[move.Value(r, c) for c in (1, 2, 3, 4)] for r in (1, 2, 3)])
            # A STEP placement may mirror or scale. `scale` is negative for a mirror.
            scale = move.ScaleFactor()
            r = m[:, :3] / abs(scale)
            world = xyz @ m[:, :3].T + m[:, 3]
            if not (abs(world) < AWAY).all():
                lost[names[n]] += 1
                continue
            world = (world / 1000).astype('<f4')
            q, inertia = move.GetRotation(), r @ inertia @ r.T * abs(scale) ** 5 * 1e-15
            part = dict(
                name=names[n], path=path, first=count, count=len(tri),
                position=(m[:, 3] / 1000).tolist(), rotation=[q.X(), q.Y(), q.Z(), q.W()],
                box=[world.min(0).tolist(), world.max(0).tolist()],
                # Of the part itself, in no fixed order. `box` depends on how it is turned.
                size=(sides * abs(scale) / 1000).tolist(),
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


def work(crew, task, jobs, doing):
    """The answers of one round of jobs by part, telling the user how far it is."""
    done, said = {}, time.monotonic()
    for n, answer in crew.run(task, jobs):
        done[n] = answer
        if time.monotonic() - said > 1:
            said = time.monotonic()
            say(f'{doing} {len(done)} of {len(jobs)} different parts')
    return done


def draw(crew, order, uses):
    """Meshes every part, coarser where the robot would be too heavy. Gives (vertices, triangles,
    faces missing) and the level by part, and notes. No triangles (None) where Open CASCADE
    failed for good."""
    first = work(crew, 'mesh', [(n, 0) for n in order], 'Shaping')
    size = [first[n] or (0, None, 0) for n in range(len(uses))]
    level = [0] * len(uses)

    def total(k):
        return sum((s[k] or 0) * n for s, n in zip(size, uses))
    before = total(1)
    for step in range(1, len(LEVELS)):
        if total(1) <= BUDGET:
            break
        print('Coarsening from', total(1), 'triangles', file=sys.stderr)
        # Only parts with more than their share: the small ones have nothing to give.
        large = [(n, step) for n in order if (size[n][1] or 0) > BUDGET / sum(uses)]
        for n, coarse in work(crew, 'mesh', large, 'Simplifying').items():
            if coarse and coarse[1] < size[n][1] and coarse[2] <= size[n][2]:
                size[n], level[n] = coarse, step
    if total(1) > LIMIT or total(0) > 2 * LIMIT:
        raise ValueError(f'E_CAD the assembly needs {total(1)} triangles and the limit is '
                         f'{LIMIT}. Leave out decorative parts such as threads and cables.')
    coarser = sum(n for n, k in zip(uses, level) if k)
    notes = [f'{are(coarser)} drawn more coarsely to keep the robot at {total(1)} triangles '
             f'instead of {before}.'] if coarser else []
    return (size, level), notes


def damaged(shape):
    """Stands in for a part that Open CASCADE crashed on or could not finish."""
    xyz, tri = outline(shape)
    if not len(tri) or not (abs(xyz) < AWAY).all():
        return None, ['lost']
    return (xyz, tri, mesh_solid(xyz, tri), extent(xyz)), ['boxed', 'measured']
