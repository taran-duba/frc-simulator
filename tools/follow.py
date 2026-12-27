"""Stopping with the loader of a one-file build."""
import os
import shutil
import signal
import sys
import time


def follow():
    """A one-file build runs this as a child of its own loader. Cancelling an import kills only the
    loader, so stop when it goes. A process of its own watches: Open CASCADE holds the interpreter
    for as long as it reads, which on a damaged file can be forever, and no thread runs then."""
    me, parent = os.getpid(), os.getppid()
    unpacked = getattr(sys, '_MEIPASS', '')

    def clean():  # the loader unpacked the whole converter here and can no longer do it
        if os.path.basename(unpacked).startswith('_MEI'):
            shutil.rmtree(unpacked, ignore_errors=True)

    if parent == 1 and getattr(sys, 'frozen', False):  # the loader is gone already
        clean()
        os._exit(1)
    if os.fork():
        return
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
    os._exit(0)
