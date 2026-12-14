"""Local Open CASCADE STEP/XCAF converter. Output is little-endian, Z-up source axes."""
import array
import json
import collections
import resource
import sys
from pathlib import Path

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
from OCP.XCAFDoc import XCAFDoc_DocumentTool, XCAFDoc_ShapeTool as ST

def children(seq):
    for i in range(1,seq.Length()+1):
        yield seq.Value(i)

def walk(label,loc,depth=0):
    if depth>64:
        raise ValueError('assembly depth')
    if ST.IsReference_s(label):
        ref=TDF_Label()
        if not ST.GetReferredShape_s(label,ref):
            raise ValueError('missing component')
        yield from walk(ref,loc.Multiplied(ST.GetLocation_s(label)),depth+1)
    elif ST.IsAssembly_s(label):
        seq=TDF_LabelSequence()
        ST.GetComponents_s(label,seq)
        for item in children(seq):
            yield from walk(item,loc,depth+1)
    else:
        name=TDataStd_Name()
        text=name.Get().ToExtString() if label.FindAttribute(TDataStd_Name.GetID_s(),name) else ''
        yield text[:160],ST.GetShape_s(label).Moved(loc)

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
    vertices=triangles=0
    for root in children(roots):
        shape=ST.GetShape_s(root)
        if not BRepMesh_IncrementalMesh(shape,3.,False,0.6,True).IsDone():
            raise ValueError('mesh failed')
    with (out/'positions.bin').open('xb') as pos,(out/'indices.bin').open('xb') as idx:
        for root in children(roots):
            for name,shape in walk(root,TopLoc_Location()):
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
                vertices+=len(xyz)//3
                triangles+=len(indices)//3
                if max(vertices,triangles)>16000000 or len(parts)>30000:
                    raise ValueError('mesh limit')
                xyz.tofile(pos)
                indices.tofile(idx)
    bounds=[[fn(p['box'][i][j] for p in parts) for j in range(3)] for i,fn in enumerate((min,max))]
    summary=dict(unmeshed_faces=dict(missing),bounds=bounds,vertices=vertices,triangles=triangles,unit='m',backend='cadquery-ocp-novtk 7.9.3.1.1',deflection_mm=3,angular=0.6)
    print(summary,len(parts),file=sys.stderr)
    (out/'geometry.json').write_text(json.dumps(dict(**summary,parts=parts),allow_nan=False))

if __name__=='__main__':
    convert(sys.argv[1],Path(sys.argv[2]))
