"""Real packaged Tauri import, restart and optional sustained render test. Uses a clean HOME."""
from pathlib import Path
from performance import assess
import json, os, subprocess, time, tempfile, hashlib, argparse, shutil, signal, sys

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

GIB=1<<30
def free():
    return shutil.disk_usage('work').free
def fsize(f):
    try:return f.stat().st_size if f.is_file() else 0
    except OSError:return 0  # files in a live temp HOME vanish mid-walk
def leftovers():
    """Biggest harness-owned directories under work/ (temp HOMEs and scratch dirs)."""
    out=[]
    for d in Path('work').glob('*'):
        if d.is_dir() and d.name.startswith(('app test ','synthetic ','metric ','tmp')):
            out.append((sum(fsize(f) for f in d.rglob('*')),d))
    return ', '.join(f'{d} ({size/GIB:.2f} GiB)' for size,d in sorted(out,reverse=True)[:5]) or 'none found under work/'
def refresh_hz():
    try:
        return float(subprocess.check_output(['osascript','-l','JavaScript','-e','ObjC.import("AppKit"); $.NSScreen.mainScreen.maximumFramesPerSecond'],text=True,timeout=20))
    except (OSError,ValueError,subprocess.SubprocessError):
        return 0.0  # unknown refresh is judged at strict 60
def preflight(need_gib):
    if free()<need_gib*GIB:
        sys.exit(f'Refusing to start: {free()/GIB:.1f} GiB free, need {need_gib} GiB. Biggest harness leftovers: {leftovers()}. Delete stale ones (and old work/draft* packages) or free space, then retry.')

refresh=None
def run(label,params,expected,timeout):
    global refresh
    if label=='matches' and refresh is None:
        refresh=refresh_hz()
        print(f'refresh_hz={refresh}',flush=True)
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
                if free()<1.5*GIB:
                    raise RuntimeError(f'Aborting at {elapsed:.1f}s: only {free()/GIB:.2f} GiB free (limit 1.5). Peak RSS {peak} KiB. Harness leftovers: {leftovers()}')
                if app.poll() is not None or 'Err(' in content:
                    raise RuntimeError(content[-1500:])
                if label=='matches':
                    # A background WebView may suspend entirely and never report
                    # its own visibility. Stop invalid trials early on macOS.
                    if elapsed >= 10 and int(elapsed) % 10 == 0:
                        front = subprocess.check_output([
                            'osascript', '-l', 'JavaScript', '-e',
                            'ObjC.import("AppKit"); $.NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier'
                        ], text=True).strip()
                        if front != str(app.pid):
                            raise RuntimeError(f'Foreground lost at {elapsed:.1f}s. Keep Fieldlab active and retry.')
                    reports=[json.loads(line[7:]) for line in content.split('\n')[:-1] if line.startswith('METRIC ')]
                    for report in reports[count:]:
                        print('METRIC',json.dumps(report),flush=True)
                    count=len(reports)
                    if elapsed-last>=30:
                        print(f'{elapsed:.1f}s rss_kib={rss} peak_kib={peak} free_gib={free()/GIB:.2f}',flush=True)
                        last=elapsed
                    if not reports or reports[-1]['total']<1800:continue
                    print(f'peak_kib={peak}',flush=True)
                    assess(reports,peak,refresh)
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

preflight(6 if args.benchmark_package or args.sustain else 3)
# Always remove the temp HOME, including after failure, SIGTERM or SIGHUP (SIGKILL cannot be caught).
for sig in (signal.SIGTERM,signal.SIGHUP):signal.signal(sig,lambda *_:sys.exit(143))
root=tempfile.mkdtemp(dir='work',prefix='app test ')
try:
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
finally:
    shutil.rmtree(root,ignore_errors=True)
