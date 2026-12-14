"""Offline independent synthetic season using the app-bundled CLI, from this checkout."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox
from OCP.IFSelect import IFSelect_RetDone
from OCP.STEPControl import STEPControl_AsIs, STEPControl_Writer

cli = Path('target/release/bundle/macos/Fieldlab FRC.app/Contents/Resources/frc-sim')
paths = ['src', 'web', 'desktop', 'tools', 'Cargo.toml', 'Cargo.lock']
def check():
    subprocess.run(['git', 'diff', '--exit-code', 'HEAD', '--', *paths],check=True)
    print(subprocess.check_output(['git','rev-parse','HEAD:src'],text=True).strip(),flush=True)
check()
start=time.monotonic()
with tempfile.TemporaryDirectory(dir='work',prefix='synthetic ') as folder:
    root=Path(folder).resolve()
    def run(*args):
        print('frc-sim',*args,flush=True)
        result=subprocess.check_output([cli.resolve(),*args],cwd=root,env={**os.environ,'HOME':str(root)})
        return json.loads(result)
    writer=STEPControl_Writer()
    assert writer.Transfer(BRepPrimAPI_MakeBox(6000.,4000.,100.).Shape(),STEPControl_AsIs)==IFSelect_RetDone
    assert writer.Write(str(root/'floor.step'))==IFSelect_RetDone
    field=run('prepare-field','--step','floor.step','--out','prepared')
    print(field,flush=True)
    assert run('inspect-field','--prepared','prepared')['bounds']==field['bounds']
    tags={'field':{'length':6,'width':4},'tags':[{'ID':1,'pose':{'translation':{'x':0,'y':2,'z':.5},'rotation':{'quaternion':{'W':1,'X':0,'Y':0,'Z':0}}}}]}
    (root/'tags.json').write_text(json.dumps(tags))
    run('schema')
    run('validate-season','--definition',str(Path('seasons/slots.json').resolve()))
    run('import-season','--definition',str(Path('seasons/slots.json').resolve()),'--tags','tags.json','--prepared','prepared','--out','exercise')
    print(run('validate-season','--package','exercise'),flush=True)
    result=run('smoke','--package','exercise','--seed','17','--events','events.json')
    print(result,flush=True)
    assert result['completed'] and result['score']==[7,0]
    events=json.loads((root/'events.json').read_text())
    print(events,flush=True)
    assert [e['kind'] for e in events]==['Pickup','Place shelf']
    installed=Path(run('install-season','--package','exercise')['installed'])
    assert installed.parent==root/'.fieldlab-frc'
    assert run('smoke','--package',str(installed),'--seed','17')['ledger']==result['ledger']
check()
print('Passed in',time.monotonic()-start,'seconds')
