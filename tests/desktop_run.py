"""Real packaged Tauri import, restart and optional sustained render test. Uses a clean HOME."""
from pathlib import Path
import json, os, subprocess, time, tempfile, hashlib, argparse

parser=argparse.ArgumentParser()
parser.add_argument('--sustain',action='store_true')
parser.add_argument('--benchmark-package',type=Path,help='Run only the sustained test on an existing package')
parser.add_argument('--app',type=Path,default=Path('target/release/bundle/macos/Fieldlab FRC.app'))
parser.add_argument('--definition',type=Path,default=Path('work/rebuilt.json'))
parser.add_argument('--step',type=Path,default=Path('work/field.step'))
parser.add_argument('--tags',type=Path,default=Path('work/tags.json'))
args=parser.parse_args()
desktop=args.app.resolve()/'Contents/MacOS/desktop'
cli=desktop.parent.parent/'Resources/frc-sim'
def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()
def processes():
    rows=subprocess.check_output(['ps','-axo','pid=,ppid=,rss=,comm='],text=True)
    return {int(pid):(int(parent),int(rss),name) for pid,parent,rss,name in
            (row.split(None,3) for row in rows.splitlines() if row.strip())}

def run(label,params,expected,timeout):
    baseline=set(processes())
    start=time.monotonic()
    peak=0
    count=0
    last=0
    imported=None
    with (home/(label+'.log')).open('w+') as log:
        app=subprocess.Popen([desktop,*params],env={**os.environ,'HOME':str(home)},stderr=log,stdout=log)
        try:
            while time.monotonic()-start<timeout:
                time.sleep(1 if label=='matches' else .15)
                rows=processes()
                pids={app.pid}
                # WebKit services are launched by launchd. Include all new ones conservatively.
                pids.update(pid for pid,(_,_,n) in rows.items() if pid not in baseline and '/com.apple.WebKit.' in n)
                while True:
                    total=len(pids)
                    pids.update(pid for pid,(pp,_,_) in rows.items() if pp in pids)
                    if total==len(pids):break
                rss=sum(rows[pid][1] for pid in pids if pid in rows)
                peak=max(peak,rss)
                content=(home/(label+'.log')).read_text(errors='replace')
                elapsed=time.monotonic()-start
                if app.poll() is not None or 'Err(' in content:
                    raise RuntimeError(content[-1500:])
                if label=='matches':
                    reports=[json.loads(line[7:]) for line in content.split('\n')[:-1] if line.startswith('METRIC ')]
                    if len(reports)>count:
                        print('METRIC',json.dumps(reports[-1]),flush=True)
                        count=len(reports)
                    if elapsed-last>=30:
                        print(f'{elapsed:.1f}s rss_kib={rss} peak_kib={peak}',flush=True)
                        last=elapsed
                    if not reports or reports[-1]['total']<1800:continue
                    assert len({v['ledger'] for v in reports})==1
                    if any(not v['render']['frames'] or not v['render']['polls'] for v in reports):
                        raise RuntimeError(f'Incomplete rendering samples, peak_kib={peak}. Keep the window visible for the full run.')
                    assert {v['render']['view'] for v in reports}=={'2D','3D'}
                elif expected not in content:
                    if 'IMPORT ' in content:
                        if imported is None:imported=elapsed
                        if elapsed-imported>30:raise RuntimeError('No WebView acknowledgement after import '+content[-750:])
                    continue
                print(label,round(elapsed,3),'s peak_kib',peak,flush=True)
                print('\n'.join(line for line in content.splitlines() if line.startswith(('IMPORT','SESSION','Cache hit','Converting'))),flush=True)
                return content
            raise RuntimeError('App timeout '+content[-1000:])
        finally:
            if app.poll() is None:
                app.terminate()
                app.wait(timeout=15)

with tempfile.TemporaryDirectory(dir='work',prefix='app test ') as root:
    home=Path(root).resolve()
    if args.benchmark_package:
        pkg=args.benchmark_package.resolve()
        print('desktop definition',digest(desktop),digest(pkg/'season.json'),flush=True)
        dest=json.loads(subprocess.check_output([cli,'install-season','--package',pkg],env={**os.environ,'HOME':str(home)}))
        run('matches',['--benchmark',Path(dest['installed']).name],'',2400)
        raise SystemExit(0)
    definition=json.loads(args.definition.read_text())
    name=definition['id']+'@'+definition['revision']
    print('desktop step definition tags',*(digest(p) for p in [desktop,args.step,args.definition,args.tags]),flush=True)
    inputs=['--import-step',args.step.resolve(),args.definition.resolve(),args.tags.resolve()]
    cold=run('cold',inputs,'SESSION '+name,630)
    assert 'Converting '+digest(args.step) in cold and 'IMPORT ' in cold
    package=home/'.fieldlab-frc'/name
    assert json.loads(subprocess.check_output([cli,'validate-season','--package',package]))['valid']
    assert digest(package/'season.json')==digest(args.definition)
    run('restart',[],'SESSION '+name,30)
    definition['revision']='warm-test'
    warm=home/'warm.json'
    warm.write_text(json.dumps(definition))
    inputs[2]=warm
    log=run('warm',inputs,'SESSION '+definition['id']+'@warm-test',30)
    assert 'Cache hit' in log
    if args.sustain:
        run('matches',['--benchmark',name],'',2400)
