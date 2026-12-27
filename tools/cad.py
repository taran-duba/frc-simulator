"""Entry point of the packaged converter: `STEP OUT` for a field, `--robot STEP OUT` for a robot.

convert.py's text is the identity of the field converter
(package.rs), so nothing for robots may be added to it.

Both forms read one file and nothing else. A STEP file can say that a part is in another file, and
Open CASCADE opens whatever path it names: another file of the user's, or on Windows a server
elsewhere, which then learns who is asking. So those names are taken out before it looks.
"""
import re
import sys
from pathlib import Path

# `python -I` leaves the script's own folder off the module path. A frozen build needs neither.
if not getattr(sys, 'frozen', False):
    sys.path.insert(0, str(Path(__file__).resolve().parent))

# First of all: loading Open CASCADE takes seconds, and the import can be cancelled in them.
if __name__ == '__main__' and sys.platform != 'win32':
    from follow import follow
    follow()

from OCP import STEPCAFControl
from OCP.StepAP214 import StepAP214_AppliedExternalIdentificationAssignment as Assignment
from OCP.StepBasic import StepBasic_SourceItem
from OCP.STEPConstruct import STEPConstruct_ExternRefs
from OCP.TCollection import TCollection_HAsciiString


def outside(session):
    """The references to other files, and the names Open CASCADE would open."""
    refs = STEPConstruct_ExternRefs(session)
    refs.LoadExternRefs()
    every = range(1, refs.NbExternRefs() + 1)
    return refs, [n for n in map(refs.FileName, every) if n]


def close(reader):
    """Cuts a STEP file that has been read off from every other file."""
    session = reader.Reader().WS()
    refs, names = outside(session)
    # A drawing or a data sheet is no loss. A name without an ending could be a part.
    parts = [n for n in names if re.search(r'(^|[\\/])[^.\\/]*$|\.(stpz?|stepz?|p21)$', n.strip(), re.I)]
    if not parts and names:
        empty, model = TCollection_HAsciiString(''), refs.Model()
        for i in range(1, refs.NbExternRefs() + 1):
            if file := refs.DocFile(i):
                file.SetId(empty)
        for i in range(1, model.NbEntities() + 1):
            entity = model.Value(i)
            if isinstance(entity, Assignment):
                entity.SetAssignedId(empty)
                if source := entity.Source():
                    source.SetSourceId(StepBasic_SourceItem())
        parts = outside(session)[1]
    if parts:
        name = re.split(r'[\\/]', parts[0].strip())[-1][:80]
        raise ValueError(f'E_CAD this STEP file keeps {len(parts)} of its parts in other files, such as '
                         f'"{name}". Export the whole assembly as one STEP file and use that.')


class Reader(STEPCAFControl.STEPCAFControl_Reader):
    def Transfer(self, *into):
        close(self)
        return super().Transfer(*into)


if __name__ == '__main__':
    # Before either module takes its own name for it.
    STEPCAFControl.STEPCAFControl_Reader = Reader
    if sys.argv[1:2] == ['--robot']:
        import robot
        robot.convert(sys.argv[2], Path(sys.argv[3]))
    else:
        import convert
        try:
            convert.convert(sys.argv[1], Path(sys.argv[2]))
        except ValueError as e:
            # robot.py leaves its reason the same way.
            if str(e).startswith('E_'):
                (Path(sys.argv[2]) / 'error.txt').write_text(str(e)[:1000], encoding='utf-8')
            raise
