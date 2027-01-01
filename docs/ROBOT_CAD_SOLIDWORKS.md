# Bringing a SolidWorks robot into Fieldlab

**This exporter has not been run against a real SolidWorks yet.** It was written from the
SolidWorks API's own type library and published examples, and tested against a stand-in for that
API. Please do the [5-minute check](#the-5-minute-check) the first time and tell us what you see.

`fieldlab-solidworks.exe` reads the assembly you have open and writes one file,
`YourRobot.fieldlab-robot`, that Fieldlab imports on any computer. It needs Windows 10 or 11 and a
SolidWorks that is already running. Nothing has to be installed. It does not use the network.

## You may not need this

A plain STEP file is the quickest way in, and it is the first button under Build, From CAD. In
SolidWorks use **File, Save As** and pick STEP. It carries the shape and the part names. You then say
what moves and check the weight in Fieldlab.

The exporter also carries your mates, masses and part numbers, which a STEP file does not. It pays off
when the CAD keeps changing and you would otherwise set the joints up again. Fieldlab cannot do this from an
uploaded SolidWorks file: the format is private, and reading the mates takes a running SolidWorks.

## Steps

1. In SolidWorks, open the robot's top assembly. Open it as **Resolved** if you can. Pose it the way
   it starts a match, not exploded, with arms and slides a little away from their end stops.
2. Double-click `fieldlab-solidworks.exe`. Windows may warn about an unknown publisher, because the
   file is not signed: choose **More info**, then **Run anyway**.
3. Leave SolidWorks alone until it finishes. A whole robot can take several minutes, mostly for the
   STEP file.
4. Read what it says about parts and mates it was unsure of, then press Enter.
5. In Fieldlab, import the `.fieldlab-robot` file. It is beside your assembly, or on your Desktop if
   that folder could not be written.

On a Windows PC that has both SolidWorks and Fieldlab, the app can do steps 2 to 5 itself: Build,
From CAD, **Using SolidWorks?**, **Read the open assembly**. It starts the exporter that came with the
app, waits, and imports what it wrote. On a Mac the same panel says what to do and saves the
exporter to a USB stick for the PC. Both need an app bundle that was built with the .NET SDK
present (the release builds are); otherwise the panel says where to download the exporter. Neither
has been tried on a real Windows PC or Mac.

From that button the app also keeps what the exporter did as `solidworks-export-log.txt` in the
Fieldlab folder after every run, and shows what the exporter was unsure of in step 2, open, above
the parts the import left out. If your team keeps its part numbers in a property of its own, type
its name into "Custom property with your part number" on the same panel. Cancel asks the exporter
to stop and waits for it: SolidWorks cannot be interrupted while it writes the STEP file, so this
can take minutes, and your STEP settings, your selection and your lightweight parts are put back
first. Only if nothing happens for ten minutes is the exporter ended, and the app then says which
STEP settings to check by hand.

Ctrl+C in the exporter's own window stops it the same way. Closing that window while SolidWorks
writes the STEP file cannot be held off, so the exporter writes your STEP settings down before it
changes them, with what it changed them to, in a file of its own for that running SolidWorks.
The next export from the same SolidWorks puts them back before it does anything else and says so,
in its window and in step 2. It does that only while each setting is still the exporter's or
already yours: if you chose others in between, those stand. A note it cannot read is never applied, and
the export tells you to look at the settings. If SolidWorks refuses to take a setting back, the
note stays for the next export and the message names the setting. Until then SolidWorks has
AP214, solids and one file.

**Your own part numbers.** The exporter looks for a part number in the custom properties `PartNo`,
`Part Number`, `PartNumber`, `Part No`, `Part No.` and `Number`, first in the configuration the
part is shown in, then in the file. If your team keeps it somewhere else, name the property: put a
text file `fieldlab-solidworks.txt` beside the exe with the line `part-number = Our Property Name`
(one line for each name), or pass `--part-number "Our Property Name"`. Yours are asked first. A
property that is a formula, such as the file name, is read as SolidWorks shows it. When no property
has a number, the name typed for the bill of materials is used (Configuration Properties, "Part
number displayed when used in a bill of materials", User Specified Name). A robot always has parts without a number, so that alone is no warning. When a property you named is on no part at all, the exporter says so with where it looked, because the name is then probably not what SolidWorks calls it.

**The log.** A run of the exporter by hand writes `fieldlab-export-log.txt` beside the robot file:
the SolidWorks version, each step with its time, every note, and the calls SolidWorks did not
answer. Every path in it is cut down to the file's own name and it holds no user or computer name,
so it can be sent as it is. `--log FILE` puts it elsewhere.

**What is in the robot file.** The `.fieldlab-robot` file is your whole CAD as a STEP file, with
the part list, the joints and the exporter's notes. SolidWorks may write the Windows user name and
the folder of the assembly into the STEP header. The exporter empties the author, organization and
authorization fields and cuts the file name down to its last part while it copies the STEP file
in. It cannot know what else a part's own name or properties say about you.

From a terminal: `fieldlab-solidworks.exe --out D:\robot.fieldlab-robot --no-wait`. Exit codes: 0
written, 1 unexpected failure or wrong arguments, 2 SolidWorks is not running, 3 no assembly is
open, 4 the assembly is empty, 5 the STEP file could not be written, 6 the robot file could not be
written, 7 cancelled, 8 cancelled and SolidWorks would not take your STEP settings back. `--cancel FILE` names a file whose appearing stops the export at its next
step. An `--out` that cannot be written is refused before anything is read: one that is not a
path (in cmd, a folder in quotes must not end in a backslash), one that is a folder, and one whose
folder does not exist.

## What it does to your model

It never saves your files and never edits a feature, a mate or a configuration. Two things may show:

- Lightweight parts are loaded so that their weight can be read, then set back to lightweight.
- The STEP file is saved as a copy in a temporary folder, so your assembly keeps its name. SolidWorks
  may still ask to save the assembly when you close it. You can say no.

Three STEP export settings are changed during the export and put back: AP214, solids instead of
curves, and one file instead of one file for each part.

## What is carried over

| From SolidWorks | In Fieldlab |
|---|---|
| Every part that is not suppressed, with its name, part number (custom property `PartNo` or `Part Number`), position and shape | Parts |
| Material, mass, centre of mass and moments of inertia, including values typed in by hand | Used as they are |
| Mates | Joints (below) |
| Limit distance and limit angle mates | Travel limits, measured from the exported position |
| Gear, rack and pinion, screw and linear coupler mates | Ratios |

SolidWorks mates say what a part may *not* do. The exporter adds up all the mates between two pieces
and works out what motion is left: a concentric mate plus a face against the plate leaves turning, so
it is a hinge. Parts that are held solidly count as one piece, so the mates of one hinge may go to
different parts of the same bracket. Mates inside subassemblies are read too, also when the
subassembly is set to rigid.

When the exporter cannot tell what motion is left, it writes the pair as fastened and names it. Set
that joint in Fieldlab.

## A later revision

Export again after a change in SolidWorks and import the new file. Fieldlab sees that most parts
are the same as in a robot you already set up and offers to carry the setup over (or choose "a new
revision of ..." before you import). Directions, joints, motors, ratios, masses, catalog choices
and parts left out come over. Parts are told to be the same first by being unchanged: the same
name or part number in the same place with the same shape. A robot that was turned or moved as
a whole in the CAD is put back first, so it is the same robot. A part that is the only one of
its name is itself wherever it went, and a part with the same shape in the same place under
another name is the same part.

Copies of one part are harder, because a STEP file numbers them in file order and deleting one
renumbers the rest. Fieldlab never takes a copy for the nearest one. A copy that is where one
was is that one. Copies that moved are followed only when one reading is clearly the best: all
of them moved by the same amount, or each moved much less than the way to the next copy. The
card then says that they were taken to be the same. When a copy was added or deleted while
others moved, or the row moved about as far as its own spacing, which copy is which cannot be
told. Then nothing set on those copies is carried: the card lists each joint and mass with the
parts it may belong to, and you set it again in step 2. A row that moved by exactly its own
spacing puts copies just where others were, and the places cannot show that. The names of the
mates can: when the mate that held a joint is on another copy now, the card names the joint and
where its mate went. A plain STEP file has no mates, so there nothing can tell.
A card says what was kept, what moved or changed shape, what is new and what could not be carried
over. A joint value you never touched follows the new CAD; one you set stays, and the card says
when the CAD now disagrees. That holds for a motor known only from your team catalog too, when the
catalog is loaded. Travel you set is counted from the drawn position: when the new file is saved
with the arm somewhere else, the numbers are shifted so the stops stay where they were, and the
card asks you to check. How far a joint went is measured against what it rides on, so raising an
arm does not change the travel of the wrist on it. When that cannot be measured, the numbers stay
as they were and the card names the joint. Travel that comes from a mate and that you never
changed is the new file's own. A mate made again with its sides swapped does not reverse a joint. A new
joint between parts that were fixed before, a part that is now left out, and a mass that no longer
fits its shape are listed to check. Nothing is decided between two equally good answers. Saved mechanisms follow with "Bring to new revision" on the Prototype page, through every revision
in between, and have to be tested again there: a test counts only on the revision and setup it ran
on. Until then the cut list of the new revision shows them as open.

## What is lost

- Suppressed parts and envelope parts.
- Which side the copies of a component pattern or of Mirror Components belong on. They have no
  mates of their own. In a rigid subassembly that has moving joints, its own or in a subassembly
  inside it, they are fastened to its fixed part, and the exporter names them so you can put them
  in the moving group in Fieldlab.
- What you had selected, if SolidWorks will not select it again. The exporter clears the selection
  for the STEP save, because a silent save may otherwise write only what is selected, and makes it
  again afterwards. If SolidWorks will not clear it, the export goes on and says that parts may be
  missing.
- Belt and chain features. Use a gear mate with **Reverse** ticked, or type the ratio in Fieldlab.
- Cam, path, universal joint, symmetric and free slot mates. Tangent mates between two round faces.
- Limits on a part that is exactly at 0 or 180 degrees, or exactly touching the face its distance is
  measured from: there is no telling which way it opens. Move it a little and export again.
- A screw mate's length is read in the assembly's own length unit, as the API help says. The help names
  no unit for a rack mate, so the pinion's size decides. Check both ratios once in Fieldlab.
- Which way two gears turn is taken from the **Reverse** box: unticked means against each other. Check
  it once in Fieldlab.
- A weight typed in for a whole subassembly. Its parts are written with their own weights, and the
  exporter says so. A swerve module bought as one piece is the usual case.
- Weight of parts that have no material. They are written without one, and Fieldlab then uses its
  parts catalog or a labelled guess.
- Mirrored components that SolidWorks keeps as a mirrored position instead of a new part. This is rare.
  The exporter names them. To keep one, make it a part of its own with Mirror Part and place that.
- Toolbox parts are written as ordinary parts, and the exporter says how many there are.
- An assembly open view-only (Large Design Review) has no parts loaded: the exporter says so. Open
  it as Resolved.
- In SolidWorks 2019 and earlier a part shown in a configuration that is not its file's active one
  has no mass. The exporter says that the version is older than it was written for and goes on.

Hidden parts are written with their weight. We do not know yet whether SolidWorks puts their shape in
the STEP file; show them first if you need them.

If Fieldlab says that the STEP file keeps its parts in other files, turn off the option that writes each
component to its own file (Save As, STEP, Options) and export again. The robot file can hold only one.

## No SolidWorks on your computer

Someone with SolidWorks can use **File, Pack and Go**, tick **Save to Zip file**, and send you the zip.
Fieldlab can upload it to your own Onshape account, where Onshape converts it, and import the result.
That needs an Onshape account and API keys, and the zip leaves your computer. You get the parts, names
and shapes. The mates are lost, so you set up the joints in Fieldlab yourself. A plain STEP file works
the same way without Onshape.

## The 5-minute check

For the first person with a real SolidWorks. Make a new assembly, `check.SLDASM`, with four simple
parts, and save it.

1. **Base**: any plate, fixed. Give it a material, for example 6061 Alloy.
2. **Wheel**: a disc off to one side. Turn it to a random angle. One concentric mate and one coincident
   mate to the base, so that it only spins.
3. **Slide**: a block with two coincident mates to the base, so it slides one way, and a limit distance
   mate from 50 mm to 200 mm. Leave it at 80 mm.
4. **Loose**: a long, lopsided block with no mates and no material, turned about two axes.

Note the base's mass from **Evaluate, Mass Properties**, then run the exporter and check:

| Look at | It should be |
|---|---|
| The last lines of the window | 4 parts, 2 moving joints, 0 fastened, and no "motion was not clear" |
| The joint names in `robot.json` (rename a copy to `.zip` to open it) | One `Revolute`, and one `Slider` with `limits` that span 0.15 |
| The slide's limits | -0.03 and 0.12, or -0.12 and 0.03 if its axis points the other way |
| `mass` of the base | What SolidWorks said, in kg |
| `loose` in the file | No `mass`, and a note about missing material |
| SolidWorks | The window title and the file on disk are unchanged |
| The robot in Fieldlab | All four parts where SolidWorks shows them, the loose one turned the same way |

The last row matters most: a wrong turn there means the position numbers are read the wrong way round.
Then run it once on the real robot. Send us the full text of the window, the SolidWorks version and the
`.fieldlab-robot` file if anything is off.

## Building it

```sh
dotnet test tools/solidworks/Tests           # any system with the .NET 8 SDK
dotnet build tools/solidworks/App -c Release # App/bin/Release/net48/fieldlab-solidworks.exe
```

`Core` holds the logic and is tested against a stand-in for the SolidWorks API (68 tests). Two of
them build the made-up team robot of `tests/workflow_robot.py` in the stand-in, with part numbers
in a property of the team's own, and run the whole exporter over it; `tests/workflow.rs` imports
what that wrote. `App` connects to
SolidWorks and compiles the same files into one exe for .NET Framework 4.8, which Windows already has.
No SolidWorks file is referenced or shipped. After a wanted change to the output, rewrite the sample
that the Rust test reads with `FIELDLAB_WRITE_FIXTURE=1 dotnet test tools/solidworks/Tests`.
