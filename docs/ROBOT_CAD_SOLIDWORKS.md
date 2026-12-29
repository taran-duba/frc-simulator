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

From a terminal: `fieldlab-solidworks.exe --out D:\robot.fieldlab-robot --no-wait`. Exit codes: 0
written, 1 unexpected failure or wrong arguments, 2 SolidWorks is not running, 3 no assembly is
open, 4 the assembly is empty, 5 the STEP file could not be written, 6 the robot file could not be
written.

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

## What is lost

- Suppressed parts and envelope parts.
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

`Core` holds the logic and is tested against a stand-in for the SolidWorks API. `App` connects to
SolidWorks and compiles the same files into one exe for .NET Framework 4.8, which Windows already has.
No SolidWorks file is referenced or shipped. After a wanted change to the output, rewrite the sample
that the Rust test reads with `FIELDLAB_WRITE_FIXTURE=1 dotnet test tools/solidworks/Tests`.
