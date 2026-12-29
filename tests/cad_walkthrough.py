"""Robot CAD, the bench and squishy pieces through the real window, with a made-up robot and game.

usage: cad_walkthrough.py [SHOTS_DIR] [--only cad|workflow]
The second part, `workflow`, is the path of a team that draws in SolidWorks: a team catalog, a
revision with its setup kept, a sweep, the cut list, and the robot in two games.
Needs `npm run cad`, `npm run build` and
`cargo build --release -p desktop -p frc-sim --features desktop/walkthrough`.
It uses a private home, so no user data is touched. On Linux it opens its own Xvfb screen; elsewhere
it uses the desktop. SHOTS_DIR gets a picture of each step where a capture tool exists. The last line
is PASS or FAIL, and the exit code says the same."""
import ctypes as c, json, os, shutil, subprocess, sys, tempfile, time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
APP = ROOT / 'target/release/desktop'
LINUX = sys.platform.startswith('linux')
args = [a for a in sys.argv[1:] if not a.startswith('--')]
shots = Path(args[0]).resolve() if args else None
only = sys.argv[sys.argv.index('--only') + 1] if '--only' in sys.argv else None


def screen():
    """A private X screen, or None where the desktop itself is used."""
    if not LINUX or not shutil.which('Xvfb'):
        return None, os.environ.get('DISPLAY')
    read, write = os.pipe()
    x = subprocess.Popen(['Xvfb', '-displayfd', str(write), '-screen', '0', '1600x1000x24'],
                         pass_fds=[write], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    os.close(write)
    with os.fdopen(read) as f:
        return x, ':' + f.readline().strip()


def capture(name, display):
    if not shots:
        return
    shots.mkdir(parents=True, exist_ok=True)
    file = shots / f'{name}.png'
    if LINUX and shutil.which('import'):
        subprocess.run(['import', '-window', 'root', '-crop', '1200x800+0+0', '+repage', file],
                       env=dict(os.environ, DISPLAY=display), check=True)
    elif sys.platform == 'darwin':
        subprocess.run(['screencapture', '-x', file], check=True)


def close(display):
    """Closes the window the way a click on its close button does."""
    x = c.CDLL('libX11.so.6')
    long = c.c_ulong
    x.XOpenDisplay.restype, x.XOpenDisplay.argtypes = c.c_void_p, [c.c_char_p]
    x.XDefaultRootWindow.restype = x.XInternAtom.restype = long
    d = c.c_void_p(x.XOpenDisplay(display.encode()))

    class Event(c.Structure):
        _fields_ = [('type', c.c_int), ('serial', long), ('sent', c.c_int), ('display', c.c_void_p), ('window', long),
                    ('kind', long), ('format', c.c_int), ('data', c.c_long * 5), ('rest', c.c_long * 24)]
    root, parent, list_, n = long(), long(), c.POINTER(long)(), c.c_uint()
    x.XQueryTree(d, long(x.XDefaultRootWindow(d)), c.byref(root), c.byref(parent), c.byref(list_), c.byref(n))
    for w in list_[:n.value]:
        title = c.c_char_p()
        x.XFetchName(d, long(w), c.byref(title))
        if (title.value or b'').startswith(b'Fieldlab'):
            e = Event(type=33, window=w, kind=x.XInternAtom(d, b'WM_PROTOCOLS', 0), format=32)
            e.data[0] = x.XInternAtom(d, b'WM_DELETE_WINDOW', 0)
            x.XSendEvent(d, long(w), 0, c.c_long(0), c.byref(e))
            x.XSync(d, 0)
            return
    raise AssertionError('no Fieldlab window to close')


def put(file, text):
    """In one step, so the app never reads half of it."""
    file.with_suffix('.new').write_text(text)
    file.with_suffix('.new').rename(file)


def launch(home, display, script, name):
    env = dict(os.environ, HOME=str(home), FIELDLAB_WALKTHROUGH=str(home), FIELDLAB_WALK_SCRIPT=str(script))
    if LINUX:
        env.update(DISPLAY=display, GDK_BACKEND='x11', LIBGL_ALWAYS_SOFTWARE='1')
        env.pop('WAYLAND_DISPLAY', None)
    log = home / name
    with log.open('w') as out:
        # A session of its own, so its converters can be told from everyone else's.
        return subprocess.Popen([APP], env=env, stdout=out, stderr=out, start_new_session=True), log


def follow(child, log, home, display, ends, minutes):
    """Prints what the page reports, does what it asks for, and returns the line that ended it."""
    told, stop = 0, time.time() + 60 * minutes
    while time.time() < stop:
        lines = [l for l in log.read_text(errors='replace').splitlines(keepends=True) if l.endswith('\n')]
        for line in lines[told:]:
            if line.startswith('WALK '):
                print(f'{time.strftime("%H:%M:%S")} {line[5:].rstrip()}', flush=True)
                if line[5:].startswith(ends):
                    return line[5:].strip()
        told = len(lines)
        if child.poll() is not None:
            raise AssertionError(f'the app ended by itself with {child.returncode}:\n' + ''.join(lines[-15:]))
        if (home / 'ask.json').exists():
            what = json.loads((home / 'ask.json').read_text())
            (home / 'ask.json').unlink()
            if 'shot' in what:
                capture(what['shot'], display)
            if 'drop' in what:
                put(home / 'drop.json', json.dumps([str(home / what['drop'])]))
            if 'forget' in what:
                shutil.rmtree(home / '.fieldlab-frc/robots')
            if 'game' in what:
                season = json.loads((ROOT / f"seasons/{what['game']}.json").read_text())
                put(home / '.fieldlab-frc/copy.json', json.dumps(dict(season=season, human=None, seed=42, package=None, practice_phase=None)))
            put(home / 'next.js', f'window.walkAnswer = {what["id"]}')
        time.sleep(.05)
    raise AssertionError('no answer from the page in time:\n' + log.read_text(errors='replace')[-2000:])


def group(leader):
    """What still runs in the app's session."""
    out = subprocess.run(['ps', '-A', '-o', 'pid=,sess=,args='] if LINUX else ['ps', '-A', '-o', 'pid=,pgid=,args='],
                         capture_output=True, text=True, check=True).stdout
    return [l for l in out.splitlines() if l.split()[1] == str(leader) and 'defunct' not in l]


AGAIN = """(async () => {
  const invoke = (op, data = null) => window.__TAURI_INTERNALS__.invoke("command", { op, data });
  try {
    await invoke("load");
    const [i, r, b] = [await invoke("info"), await invoke("cad_list"), await invoke("bench_list")];
    const cad = i.project.season.robots[1].cad;
    if (r.length !== 1 || r[0].id !== cad?.id || b.length !== 1) throw Error(`robots ${r.length}, benches ${b.length}`);
    await invoke("walkthrough", "PASS");
  } catch (e) { await invoke("walkthrough", "FAIL " + e); }
})();"""


def walk(home, display, children):
    home.mkdir()
    (home / '.walkthrough').touch()
    library = home / '.fieldlab-frc'
    library.mkdir()
    subprocess.run([ROOT / 'work/venv/bin/python', ROOT / 'tests/cad_walk_robot.py', home], check=True, stdout=subprocess.DEVNULL)
    season = json.loads((ROOT / 'seasons/arena.json').read_text())
    (library / 'copy.json').write_text(json.dumps(dict(season=season, human=None, seed=42, package=None, practice_phase=None)))

    child, log = launch(home, display, ROOT / 'tests/cad_walkthrough.js', 'first.log')
    children.append(child)
    said = follow(child, log, home, display, ('CLOSE', 'FAIL'), 45)
    assert said == 'CLOSE', said
    if LINUX:
        assert len(group(child.pid)) > 1, 'a converter should be running'
        began = time.time()
        close(display)
        code = child.wait(timeout=20)
        assert code == 0, f'closing the window ended the app with {code}'
        time.sleep(.5)
        assert not group(child.pid), f'left running: {group(child.pid)}'
        print(f'closed while importing and testing, gone after {time.time() - began:.1f} s')
    else:
        child.terminate()
        child.wait(timeout=20)
        print('NOT CHECKED: closing the window during work needs Linux')
    left = sorted(p.name for p in (library / 'robots').iterdir())
    assert len(left) == 1, f'half an import is left: {left}'
    again = home / 'again.js'
    again.write_text(AGAIN)
    child, log = launch(home, display, again, 'second.log')
    children.append(child)
    said = follow(child, log, home, display, ('PASS', 'FAIL'), 2)
    assert said == 'PASS', said
    print('opened again with its robot, its save and its bench')


def workflow(home, display, children):
    """A SolidWorks team's path, on a made-up robot in two revisions with a made-up team catalog."""
    import zipfile
    home.mkdir()
    (home / '.walkthrough').touch()
    library = home / '.fieldlab-frc'
    library.mkdir()
    subprocess.run([ROOT / 'work/venv/bin/python', ROOT / 'tests/workflow_robot.py', home], check=True,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, cwd=ROOT / 'tests')
    fixtures = ROOT / 'tests/fixtures/workflow'
    for revision in 'ab':
        assert (home / f'{revision}.spec.json').read_text() == (fixtures / f'{revision}.spec.json').read_text(), \
            f'tests/fixtures/workflow/{revision}.spec.json is stale: run the generator and the exporter tests again'
        # What the exporter wrote for this robot against the stand-in for SolidWorks, with its STEP file.
        with zipfile.ZipFile(home / f'{revision}.fieldlab-robot', 'w', zipfile.ZIP_DEFLATED) as z:
            z.write(fixtures / f'{revision}.json', 'robot.json')
            z.write(home / f'{revision}.step', 'robot.step')
    (home / 'bad.fieldlab-robot').write_text('not an export')
    # Revision B saved under another name: a third import that can take a setup over.
    with zipfile.ZipFile(home / 'c.fieldlab-robot', 'w', zipfile.ZIP_DEFLATED) as z:
        z.writestr('robot.json', (fixtures / 'b.json').read_text().replace('Team Robot rev B', 'Team Robot rev C'))
        z.write(home / 'b.step', 'robot.step')
    # Where the walkthrough build looks for a file the user would pick.
    shutil.copy(home / 'team-parts.csv', library / 'team-parts.csv')
    season = json.loads((ROOT / 'seasons/arena.json').read_text())
    (library / 'copy.json').write_text(json.dumps(dict(season=season, human=None, seed=42, package=None, practice_phase=None)))
    child, log = launch(home, display, ROOT / 'tests/workflow_walkthrough.js', 'workflow.log')
    children.append(child)
    said = follow(child, log, home, display, ('PASS', 'FAIL'), 30)
    assert said == 'PASS', said
    for name in ('team-template.csv', 'unknown-parts.csv', 'cut-checklist.txt'):
        assert (library / name).stat().st_size > 100, f'{name} was not written'
    text = (library / 'cut-checklist.txt').read_text()
    assert 'revision 2' in text and '[x] The CAD and its setup are what was tested' in text, text
    # Only the intake was tested, so the text says that first, never that the robot is ready.
    assert text.splitlines()[1] == 'ONLY PART OF THE ROBOT WAS TESTED.', text
    assert 'Not tested: ' in text and 'Shooter Wheel (shooter)' in text, text
    assert 'simulation result with a range, not a guarantee' in text, text
    # The word is there once, to say that the list cannot say it.
    denied = 'this list cannot call the whole robot ready'
    assert denied in text and 'ready' not in text.replace(denied, '').lower(), text
    rows = [l for l in (library / 'unknown-parts.csv').read_text().splitlines() if l and not l.startswith('#')]
    assert len(rows) == 2 and rows[1].startswith('Camera,'), rows
    print('the cut list, the template and the list of guessed parts are on disk')


def main():
    children = []
    x, display = screen()
    with tempfile.TemporaryDirectory(dir=ROOT / 'work', ignore_cleanup_errors=True) as root:
        try:
            if only != 'workflow':
                walk(Path(root).resolve() / 'cad', display, children)
            if only != 'cad':
                workflow(Path(root).resolve() / 'workflow', display, children)
        finally:
            # All of it is gone before the home is deleted.
            for p in children:
                if p.poll() is None:
                    p.terminate()
                    p.wait(timeout=20)
                for _ in range(100):
                    if not group(p.pid):
                        break
                    time.sleep(.1)
            if x:
                x.terminate()
                x.wait()


if __name__ == '__main__':
    try:
        main()
    except Exception as e:
        print('FAIL', e)
        sys.exit(1)
    print('PASS')
