"""Exercise the CLI on generated STEP, including spaces and Unicode in paths."""
import json
from pathlib import Path
import subprocess
import tempfile

from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox
from OCP.IFSelect import IFSelect_RetDone
from OCP.STEPControl import STEPControl_AsIs, STEPControl_Writer

with tempfile.TemporaryDirectory(dir="work", prefix="metric é ") as tmp:
    path = Path(tmp) / "one metre.stp"
    writer = STEPControl_Writer()
    assert writer.Transfer(BRepPrimAPI_MakeBox(1000.,1000.,1000.).Shape(), STEPControl_AsIs) == IFSelect_RetDone
    assert writer.Write(str(path)) == IFSelect_RetDone
    command = ["target/release/frc-sim","prepare-field","--step",str(path),"--out",str(path.parent/"asset")]
    result = json.loads(subprocess.check_output(command))
    assert result["bounds"] == [[0,0,0],[1,1,1]]
    assert result["parts"] == 1 and result["triangles"] == 12
    assert result == json.loads(subprocess.check_output(command))
    print("One metre cube and cache passed")
