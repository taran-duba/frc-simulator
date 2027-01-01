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
    # The same converter reads robots, into a folder whose parent does not exist yet.
    folder = path.parent/"new"/"robot"
    command = ["target/release/frc-sim","robot","import","--step",str(path),"--out",str(folder)]
    robot = json.loads(subprocess.check_output(command))
    assert robot["parts"] == 1 and robot["bounds"] == [[0,0,0],[1,1,1]]
    seen = json.loads(subprocess.check_output(["target/release/frc-sim","robot","inspect","--cad",str(folder)]))
    assert seen == robot
    print("One metre cube, cache and robot import passed")
