"""Run only the walkthrough build. No user saves, production dialogs or external services."""
import sys, os, tempfile, subprocess, json, time
from pathlib import Path
reef = "--reefscape" in sys.argv
with tempfile.TemporaryDirectory(dir="work") as root:
    home=Path(root).resolve()
    (home/'.walkthrough').touch()
    env=dict(os.environ,HOME=str(home),FIELDLAB_WALKTHROUGH=str(home))
    subprocess.run(["target/release/frc-sim","install-season","--package","work/reef/study1" if reef else "work/draft13"],env=env,check=True,stdout=subprocess.DEVNULL)
    log=home/'test.log'
    with log.open('w') as stream:
        child=subprocess.Popen(["target/release/desktop"],env=env,stdout=stream,stderr=stream)
        try:
            for _ in range(3600):  # a hidden window (locked screen) runs its timers slowly
                time.sleep(.5)
                data=log.read_text(errors='replace')
                if child.poll()!=None or 'WALK FAIL' in data or 'WALK PASS' in data:break
            print(data)
            if reef:
                assert "WALK PASS" in data and "L3 selection" in data
                sys.exit(0)
            lib=home/'.fieldlab-frc'
            if (lib/'export.json').exists():
                validation=json.loads((lib/'export_validation.json').read_text())
                result=json.loads((lib/'export.json').read_text())
                assert validation['valid'] and validation['coverage']
                season=result['project']['season']
                assert [r['profile']['mass'] for r in season['robots']]==list(range(53,59))
                snap=result['snapshot']
                assert snap['done'] and not snap['fault']
                assert snap['tick']==sum(p['ticks'] for p in season['phases'])
                print('Final score',snap['score'],'events',len(result['events']))
                robot=result['snapshot']['robots'][0]
                print('Auto report',robot['auto'],'at tick',result['snapshot']['tick'])
                assert robot['auto']['completed'] is not None and robot['auto']['missed']==0
                assert any(e['kind']=='Release' and e['robot']==0 for e in result['events'])
                assert len(result['events'])==result['snapshot']['events']
                assert result['project']==json.loads((lib/'project.json').read_text())
                assert result['validation']['configuration_sha256']==result['config']
                definition=home/'edited.json'
                events=home/'events.json'
                definition.write_text(json.dumps(season))
                replay=json.loads(subprocess.check_output([
                    'target/release/frc-sim','smoke','--definition',definition,
                    '--seed',str(result['project']['seed']),'--events',events,
                ], env=env))
                assert replay['config']==result['config']
                assert replay['completed'] and replay['score']==snap['score']
                assert json.loads(events.read_text())==result['events']
                print('CLI replay matched all events',replay['ledger'])
            assert 'WALK PASS' in data and (lib/'export.json').exists()
        finally:
            if child.poll()==None:
                child.terminate()
                child.wait(timeout=15)
