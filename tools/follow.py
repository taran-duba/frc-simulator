"""Stopping with the loader of a one-file build."""
import os
import shutil
import signal
import sys
import time

# The process that watches, once there is one. It leads a process group of its own: whoever joins
# that is stopped when this process ends, however it ends.
watcher = None


def join():
    """Puts the calling process, a fork of the one that is watched, in the watcher's hands."""
    if watcher:
        os.setpgid(0, watcher)


def follow():
    """A one-file build runs this as a child of its own loader. Cancelling an import kills only the
    loader, so stop when it goes. A process of its own watches: Open CASCADE holds the interpreter
    for as long as it reads, which on a damaged file can be forever, and no thread runs then."""
    global watcher
    me, parent = os.getpid(), os.getppid()
    unpacked = getattr(sys, '_MEIPASS', '')

    def clean():  # the loader unpacked the whole converter here and can no longer do it
        if os.path.basename(unpacked).startswith('_MEI'):
            shutil.rmtree(unpacked, ignore_errors=True)

    if parent == 1 and getattr(sys, 'frozen', False):  # the loader is gone already
        clean()
        os._exit(1)
    watcher = os.fork()
    if watcher:
        try:  # The watcher does the same. Whichever comes first, the group is there from now on.
            os.setpgid(watcher, watcher)
        except OSError:
            pass
        return
    os.setpgid(0, 0)
    signal.signal(signal.SIGINT, signal.SIG_IGN)
    for stream in range(3):  # whoever reads our output must not wait for the watcher
        os.close(stream)
    while os.getppid() == me:
        try:
            os.kill(parent, 0)
        except ProcessLookupError:
            os.kill(me, signal.SIGKILL)
            clean()
        except PermissionError:
            pass
        time.sleep(.5)
    os.killpg(0, signal.SIGKILL)  # this process too
