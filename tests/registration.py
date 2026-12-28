"""Source-dependent acceptance of registration, package rejection and smoke oracles."""
import json, subprocess, tempfile
from pathlib import Path

cli = 'target/release/frc-sim'
base = json.loads(Path('work/rebuilt.json').read_text())

def run(*args, ok=True):
    result = subprocess.run([cli,*args], capture_output=True, text=True)
    assert (result.returncode == 0) == ok, (args, result.stderr)
    return json.loads(result.stdout) if result.stdout else {}

with tempfile.TemporaryDirectory(dir='work') as out:
    path = Path(out)/'candidate.json'
    inputs = ['--definition',path,'--tags','work/tags.json','--prepared','work/prepared']
    for case in ['aligned','offset','rotate','mirror','units','variant','source','geometry','ambiguous','cluster','label','hidden','missing']:
        s = json.loads(json.dumps(base))
        e = s['evidence']
        reg = e['registration']
        landmarks = reg['landmarks']
        if case=='offset': s['cad_offset'][0]+=.1
        if case=='rotate': s['cad_rotation'][2]+=.1
        if case=='mirror': landmarks[0]['part'],landmarks[-1]['part']=landmarks[-1]['part'],landmarks[0]['part']
        if case=='units': landmarks[0]['point']=[1000,1000,1000]
        if case=='variant': reg['variant']='another'
        if case=='source': reg['step_sha256']='0'*64
        # The mesh hash depends on the converting platform, so it is not compared.
        if case=='geometry': reg['geometry_sha256']='0'*64
        if case=='ambiguous': landmarks.append(landmarks[0])
        if case=='cluster': reg['landmarks']=landmarks[:2]
        if case=='label': landmarks[0]['name']='not a part'
        if case=='hidden': s['hidden_parts'].append('nonexistent label')
        if case=='missing': del s['evidence']
        path.write_text(json.dumps(s))
        r=run('check-registration',*inputs,ok=case in ['aligned','geometry'])
        assert r['state']==('aligned' if case=='geometry' else case if case in ['aligned','missing'] else 'failed')
        if case=='aligned':
            assert r['count']==32 and r['max_mm']<1 and r['max_degrees']<1
            assert r==run('validate-season','--package','work/draft13')['registration']
        if case=='offset':
            refused=Path(out)/'refused'
            run('import-season',*inputs,'--out',refused,ok=False)
            assert not refused.exists()
        print(case,r['state'],r['count'],r['max_mm'])
    base['evidence']['builtins']={}
    path.write_text(json.dumps(base))
    assert not run('validate-season','--definition',path,ok=False)['valid']
    for score in [3,4]:
        path.write_text(json.dumps({'/score/0':score,'event:Pickup':1,'event:Entry basket':1}))
        r=run('smoke','--definition','seasons/range.json','--expect',path,ok=score==3)
        assert len(r['failed_checks'])==int(score==4)
    print('Unmapped Automatic rejected. Positive and negative smoke assertions passed.')
