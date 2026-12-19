"""Local Open CASCADE STEP/XCAF converter. Output is little-endian, Z-up source axes."""
import array
import json
import collections
import sys
from pathlib import Path

# Windows has no RLIMIT_CPU; there the caller's 600 s wall-clock kill is the only limit.
if sys.platform != 'win32':
    import resource
    resource.setrlimit(resource.RLIMIT_CPU, (540, 550))
from OCP.BRep import BRep_Tool
from OCP.BRepMesh import BRepMesh_IncrementalMesh
from OCP.IFSelect import IFSelect_RetDone
from OCP.STEPCAFControl import STEPCAFControl_Reader
from OCP.TCollection import TCollection_ExtendedString
from OCP.TDataStd import TDataStd_Name
from OCP.TDF import TDF_Label, TDF_LabelSequence
from OCP.TDocStd import TDocStd_Document
from OCP.TopAbs import TopAbs_FACE, TopAbs_REVERSED
from OCP.TopExp import TopExp_Explorer
from OCP.TopLoc import TopLoc_Location
from OCP.TopoDS import TopoDS
from OCP.XCAFDoc import XCAFDoc_ColorCurv, XCAFDoc_ColorGen, XCAFDoc_ColorSurf, XCAFDoc_ColorTool, XCAFDoc_DocumentTool, XCAFDoc_ShapeTool as ST
from OCP.Quantity import Quantity_Color, Quantity_TOC_sRGB

def children(seq):
    for i in range(1,seq.Length()+1):
        yield seq.Value(i)

def label_name(label):
    name=TDataStd_Name()
    return name.Get().ToExtString() if label.FindAttribute(TDataStd_Name.GetID_s(),name) else ''

def label_color(label):
    c=Quantity_Color()
    for kind in (XCAFDoc_ColorSurf,XCAFDoc_ColorGen,XCAFDoc_ColorCurv):
        if XCAFDoc_ColorTool.GetColor_s(label,kind,c):
            return '#%02x%02x%02x'%tuple(min(255,max(0,round(v*255))) for v in c.Values(Quantity_TOC_sRGB))

def part_color(label):
    # The part's own color, else the first colored face or solid under it.
    own=label_color(label)
    if own:return own
    seq=TDF_LabelSequence()
    ST.GetSubShapes_s(label,seq)
    return next((c for c in map(label_color,children(seq)) if c),None)

def walk(label,loc,depth=0,instance='',tint=None):
    if depth>64:
        raise ValueError('assembly depth')
    if ST.IsReference_s(label):
        ref=TDF_Label()
        if not ST.GetReferredShape_s(label,ref):
            raise ValueError('missing component')
        yield from walk(ref,loc.Multiplied(ST.GetLocation_s(label)),depth+1,label_name(label) or instance,label_color(label) or tint)
    elif ST.IsAssembly_s(label):
        seq=TDF_LabelSequence()
        ST.GetComponents_s(label,seq)
        for item in children(seq):
            yield from walk(item,loc,depth+1,instance,tint)
    else:
        text=label_name(label)
        # Onshape's STEP export names every product "0" and keeps the real part name on the
        # occurrence, so a name with no letters gives way to the nearest occurrence name.
        if not any(c.isalpha() for c in text):
            text=instance or text
        yield text[:160],ST.GetShape_s(label).Moved(loc),part_color(label) or tint

def recover(face):
    from OCP.BRepAdaptor import BRepAdaptor_Surface,BRepAdaptor_Curve2d
    from OCP.BRepGProp import BRepGProp
    from OCP.GProp import GProp_GProps
    from OCP.GeomAbs import GeomAbs_Plane,GeomAbs_Cylinder
    from OCP.TopAbs import TopAbs_WIRE
    from OCP.BRepTools import BRepTools_WireExplorer
    from shapely import Polygon,constrained_delaunay_triangles,box,orient_polygons
    import math
    surface=BRepAdaptor_Surface(face)
    kind=surface.GetType()
    if kind not in [GeomAbs_Plane,GeomAbs_Cylinder]:return
    rings=[]
    it=TopExp_Explorer(face,TopAbs_WIRE)
    while it.More():
        ex=BRepTools_WireExplorer(TopoDS.Wire_s(it.Current()),face)
        it.Next()
        points=[]
        while ex.More():
            if len(points)>=32768:return
            edge=ex.Current()
            c=BRepAdaptor_Curve2d(edge,face)
            a,b=c.FirstParameter(),c.LastParameter()
            if edge.Orientation()==TopAbs_REVERSED:a,b=b,a
            points.extend(c.Value(a+(b-a)*i/64).Coord() for i in range(64))
            ex.Next()
        if len(points)<3 or len(points)>32768:return
        rings.append(points)
    if not rings:return
    rings.sort(key=lambda r:Polygon(r).area,reverse=True)
    p=Polygon(rings[0],rings[1:])
    if not p.is_valid:p=p.buffer(0)
    props=GProp_GProps()
    BRepGProp.SurfaceProperties_s(face,props)
    scale=surface.Cylinder().Radius() if kind==GeomAbs_Cylinder else 1
    # Refuse repairs whose parametric area disagrees with OCCT by over 1%.
    if not props.Mass()>0 or abs(p.area*scale/props.Mass()-1)>.01:return
    patches=[p]
    if kind==GeomAbs_Cylinder:
        low,y,high,z=p.bounds
        if high-low>13:return
        patches=[p.intersection(box(low+i*.15,y-1,low+(i+1)*.15,z+1)) for i in range(math.ceil((high-low)/.15))]
    triangles=[]
    for patch in patches:
        for tri in orient_polygons(constrained_delaunay_triangles(patch)).geoms:
            triangles.append([surface.Value(u,v).Coord() for u,v in list(tri.exterior.coords)[:3]])
    return triangles

def convert(source,out):
    if sys.byteorder!='little':
        raise ValueError('little endian host required')
    reader=STEPCAFControl_Reader()
    doc=TDocStd_Document(TCollection_ExtendedString('BinXCAF'))
    if reader.ReadFile(source)!=IFSelect_RetDone or not reader.Transfer(doc):
        raise ValueError('STEP read failed')
    tool=XCAFDoc_DocumentTool.ShapeTool_s(doc.Main())
    roots=TDF_LabelSequence()
    tool.GetFreeShapes(roots)
    print('Meshing',roots.Length(),'roots',file=sys.stderr)
    parts=[]
    missing=collections.Counter()
    repaired=collections.Counter()
    vertices=triangles=0
    for root in children(roots):
        shape=ST.GetShape_s(root)
        if not BRepMesh_IncrementalMesh(shape,3.,False,0.6,True).IsDone():
            raise ValueError('mesh failed')
    with (out/'positions.bin').open('xb') as pos,(out/'indices.bin').open('xb') as idx:
        for root in children(roots):
            for name,shape,color in walk(root,TopLoc_Location()):
                xyz=array.array('f')
                indices=array.array('I')
                it=TopExp_Explorer(shape,TopAbs_FACE)
                while it.More():
                    face=TopoDS.Face_s(it.Current())
                    it.Next()
                    loc=TopLoc_Location()
                    mesh=BRep_Tool.Triangulation_s(face,loc)
                    if mesh is None:
                        BRepMesh_IncrementalMesh(face,0.1,False,0.35,False)
                        mesh=BRep_Tool.Triangulation_s(face,loc)
                        if mesh is None:
                            # Last resort for narrow planar slivers and invalid
                            # periodic seams. Preserve the original trim and pose.
                            patches=recover(face)
                            if patches:
                                repaired[name]+=1
                                for triangle in patches:
                                    if face.Orientation()==TopAbs_REVERSED:
                                        triangle.reverse()
                                    for corner in triangle:
                                        indices.append(vertices+len(xyz)//3)
                                        xyz.extend(v/1000 for v in corner)
                            else:
                                missing[name]+=1
                            continue
                    tr=loc.Transformation()
                    base=vertices+len(xyz)//3-1
                    for i in range(1,mesh.NbNodes()+1):
                        p=mesh.Node(i).Transformed(tr)
                        xyz.extend((p.X()/1000,p.Y()/1000,p.Z()/1000))
                    rev=face.Orientation()==TopAbs_REVERSED
                    for i in range(1,mesh.NbTriangles()+1):
                        a,b,c=mesh.Triangle(i).Get()
                        if rev:
                            b,c=c,b
                        indices.extend((a+base,b+base,c+base))
                if not indices:
                    continue
                box=[[fn(xyz[j::3]) for j in range(3)] for fn in (min,max)]
                parts.append(dict(id=len(parts),name=name,box=box,first=triangles,count=len(indices)//3))
                if color:parts[-1]['color']=color
                vertices+=len(xyz)//3
                triangles+=len(indices)//3
                if max(vertices,triangles)>16000000 or len(parts)>30000:
                    raise ValueError('mesh limit')
                xyz.tofile(pos)
                indices.tofile(idx)
    bounds=[[fn(p['box'][i][j] for p in parts) for j in range(3)] for i,fn in enumerate((min,max))]
    summary=dict(unmeshed_faces=dict(missing),bounds=bounds,vertices=vertices,triangles=triangles,unit='m',backend='cadquery-ocp-novtk 7.9.3.1.1',deflection_mm=3,angular=0.6)
    if repaired:summary['recovered_faces']=dict(repaired)
    print(summary,len(parts),file=sys.stderr)
    (out/'geometry.json').write_text(json.dumps(dict(**summary,parts=parts),allow_nan=False))

if __name__=='__main__':
    convert(sys.argv[1],Path(sys.argv[2]))
