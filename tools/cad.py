"""Entry point of the packaged converter: `STEP OUT` for a field, `--robot STEP OUT` for a robot.

Each form loads only its own module. convert.py's text is the identity of the field converter
(package.rs), so nothing for robots may be added to it.
"""
import sys
from pathlib import Path

# `python -I` leaves the script's own folder off the module path. A frozen build needs neither.
if not getattr(sys, 'frozen', False):
    sys.path.insert(0, str(Path(__file__).resolve().parent))

if __name__ == '__main__':
    if sys.argv[1:2] == ['--robot']:
        import robot
        robot.convert(sys.argv[2], Path(sys.argv[3]))
    else:
        import convert
        convert.convert(sys.argv[1], Path(sys.argv[2]))
