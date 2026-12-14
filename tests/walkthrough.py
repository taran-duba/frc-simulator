"""Run only the walkthrough build. No user saves, production dialogs or external services."""
import os, tempfile, subprocess, json, time
from pathlib import Path
with tempfile.TemporaryDirectory(dir="work") as root:
    home=Path(root).resolve()
    (home/'.walkthrough').touch()
    env=dict(os.environ,HOME=str(home),FIELDLAB_WALKTHROUGH=str(home))
    subprocess.run(["target/release/frc-sim","install-season","--package","work/draft10"],env=env,check=True,stdout=subprocess.DEVNULL)
    log=home/'test.log'
    with log.open('w') as stream:
        child=subprocess.Popen(["target/release/desktop"],env=env,stdout=stream,stderr=stream)
        try:
            for _ in range(240):
                time.sleep(.5)
                data=log.read_text(errors='replace')
                if child.poll()!=None or 'WALK FAIL' in data or 'WALK PASS' in data:break
            print(data[-1800:])
            lib=home/'.fieldlab-frc'
            if (lib/'export.json').exists():
                validation=json.loads((lib/'export_validation.json').read_text())
                result=json.loads((lib/'export.json').read_text())
                assert validation['valid'] and validation['coverage']
                assert result['snapshot']['tick']>110
                robot=result['snapshot']['robots'][0]
                print('Auto report',robot['auto'],'at tick',result['snapshot']['tick'])
                assert robot['auto']['completed'] is not None and robot['auto']['missed']==0
                assert any(e['kind']=='Release' and e['robot']==0 for e in result['events'])
                assert len(result['events'])==result['snapshot']['events']
                assert result['project']==json.loads((lib/'project.json').read_text())
                assert result['validation']['configuration_sha256']==result['config']
            assert 'WALK PASS' in data and (lib/'export.json').exists()
        finally:
            if child.poll()==None:
                child.terminate()
                child.wait(timeout=15)
