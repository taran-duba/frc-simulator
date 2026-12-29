# Parts catalog

`data/parts.json` says what a part in a robot CAD is, what it weighs and, for motors, what it can do. It is built into the program. `src/cad/parts.rs` reads it and answers four questions: `recognize`, `motor`, `density` and `catalog`.

## What is in it

| Section | Holds |
|---|---|
| `motors` | 22 motors: free speed (rad/s), stall torque (N m), stall and free current (A), voltage, rotor inertia (kg m²) where someone measured it |
| `entries` | 214 single parts: motors, swerve modules, gearboxes, electronics, sensors, batteries, pneumatics, and plain names such as "gusset" or "spacer" |
| `wheels` | 50 wheel families in 177 sizes, with grams by durometer |
| `toothed` | 22 families of gears, pulleys, sprockets and belts, one entry per tooth count after loading |
| `part_numbers` | 2,114 further vendor numbers and the entry each belongs to |
| `exclude` | words that rule a kind out ("mount" and "pinion" mean the part is not the motor it names) |
| `materials` | names and densities |

Each entry has a `source` link and a `basis`.

- `vendor`: the linked page states the mass or the ratio, and we opened that page.
- `estimate`: everything else. Either there is no figure at all and the entry only gives the part a name and a kind, or there is a figure and the `note` says where it falls short.

A part without a mass is not a gap to fill in by hand. Gears, sprockets, tube, plates and fasteners come in too many shapes for one number, so their weight comes from the CAD volume and `density`.

## What to know about the figures

- **Store weights.** Many stores list a shipping weight. For a bare wheel that is the wheel, and we use it as vendor data. For boxed electronics it includes the packaging, so those are estimates that run high. The CANcoder and the roboRIO are examples.
- **Swerve modules.** The SDS, REV and Thrifty masses include motors, because that is what those vendors publish. The WCP masses do not. The `note` of each entry says which. Do not add motor masses to a module without reading it.
- **Swerve ratios.** Most vendors publish them as a picture, so they were read by eye. A test checks that the options of a stage agree with their pinion tooth counts.
- **VEX motors and wheels.** The VEX site refuses automated access. Mini CIM, BAG and 775pro use the figures in WPILib and are marked as estimates. VEX wheels have no mass.
- **Published motor figures are not always consistent.** For the NEO and NEO 2.0, stall torque times free speed is about 23 percent more than the stall current allows for an ideal motor. The published numbers are used as they are. Torque, speed and power follow the published points; the current for a given torque probably reads low.
- **Rotor inertia** is given for 9 of the 22. The figures come from community measurements, not vendors, and the notes say which.
- **Boxes** (`size`) are rough. They only decide whether a match makes sense.
- **Densities** are handbook values. Printed plastics are listed as solid. A part printed with sparse infill weighs less than its volume suggests.

## The motor model

Resistance is voltage over stall current. Torque per amp is stall torque over stall current. The free current acts as drag that grows with speed. With that, the model gives exactly the published stall torque, stall current, free speed and free current, and its peak power is stall torque times free speed over four. A test compares that with the peak power the vendor publishes, for every motor that has one, and allows 5 percent.

The model leaves out heating, voltage sag and controller losses.

## How a name is recognized

1. The part number is looked up first, then any part number inside the name. Case and punctuation do not matter: `WCP-0940`, `wcp 0940` and `am-2256_blue` are all found.
2. Copy marks (`<2>`, `(2)`, `:1`) are removed. Fractions become decimals, inch marks count as units.
3. A pattern matches only whole words, so "Neoprene" is not a NEO. In the file, `&` joins phrases that all have to appear and `?` stands for one digit.
4. Words outside brackets name the part. Words in brackets or after "with" or "for" only describe it. "Spacer (Kraken X60)" is a spacer.
5. Tooth count, pitch, diameter, width and durometer are read from the name. If a family does not have the size asked for, it does not match.
6. The box of the part has to fit. A 1 mm "Kraken" is rejected, and so is a "Falcon" that is 19 cm wide both ways. A swerve module also needs enough material for its weight, so its bare body does not count as a module. A wheel without a size in its name is measured. A box of zeros means the size is not known.
7. The longest pattern wins. A product name beats a plain word. After that the order in the file decides, so the answer is always the same.

## Coverage

Measured on December 27, 2026 against the public part lists of the FRCDesign and MKCad libraries, by name alone:

| Library | Names | Recognized |
|---|---|---|
| FRCDesign | 10,437 | 10,149 (97.2 %) |
| MKCad | 2,131 | 1,978 (92.8 %) |

Recognized means the name got an entry. Not every entry was checked by hand. We read through a sample from each group of parts and fixed the mistakes we saw. The patterns were also tuned on these two lists, so expect less on a robot with home-made names. Most of what is missing is not a part: game pieces, whole mechanisms, or names such as "Part 1".

To repeat this with a list of your own, one name per line, with a tab and a part number if there is one:

```sh
PARTS_NAMES=names.tsv cargo test --release -p frc-sim --test parts -- --ignored --nocapture
```

## Changing the catalog

- Open the page that states the figure, put its link in `source` and only then write `vendor`.
- Leave a figure out when no page gives one.
- Masses are in kg, except in `wheels`, where they are in grams, and wheel sizes there are in inches.
- An id is stored in saved robots, so do not rename one.
- Run the tests, then the check below.

```sh
cargo test --release -p frc-sim --test parts
python3 tools/parts_check.py               # opens every vendor page, about four minutes
python3 tools/parts_check.py --sample 25   # a random 25
```

`parts_check.py` looks for each vendor mass and motor figure on its page. On December 27, 2026 it found all 234. It does not check swerve ratios, and it cannot tell which product a weight belongs to when one page lists several.

## A team's own catalog

A team that draws with its own library names parts its own way. `src/cad/team.rs` reads one plain
file, CSV or JSON, that says what each of the team's part numbers or names is. In the app it is
loaded once under Build, From CAD, "Your team's parts", and is then used for every robot that is
imported. From a terminal: `frc-sim robot import ... --team FILE`, or `frc-sim robot team --cad DIR
--catalog FILE` for a robot that is already imported. `frc-sim robot catalog-template` prints an
empty file with what each column means, and the app saves the same file.

| Column | Meaning |
|---|---|
| `label` | what the team calls the part |
| `part_number` | the team's number; several separated by `|`. Case and punctuation do not matter |
| `name` | the part or file name, `*` for any text; several separated by `|` |
| `catalog` | id of the built-in part it is, for example `kraken-x60` (`frc-sim robot parts kraken` finds ids) |
| `kind` | Motor, Wheel, Swerve, Gearbox, Gear, Pulley, Sprocket, Belt, Chain, Bearing, Shaft, Hub, Electronics, Battery, Pneumatic, Structure or Fastener |
| `mass_kg`, `mass_g`, `mass_lb` | mass of one, in one of the three |
| `material` | a material the app knows; the mass is then the part's own volume times its density |
| `ratio` | motor turns per output turn |
| `wheel_diameter_mm` or `_in`, `wheel_width_mm` or `_in`, `hardness_shore_a` | for wheels and rollers; the bench takes the tread from the hardness |
| `teeth` | tooth count |
| `leave_out` | yes for what is not part of the robot, such as a drawn game piece |

Rules the file is held to, each refused with its row when broken:

- A file may use commas, semicolons (with decimal commas) or tabs. A row may start with empty cells.
- A line that starts with `#` is a comment, always. One that starts with `#` and a digit and has more cells is named when the file is loaded, because it may be a part such as `#10 spacer`: put such a name in quotes, or in the name column behind a label. The list of guessed parts the app saves is written that way.
- A motor row names a built-in motor in `catalog`. It takes a mass, and no kind other than Motor,
  ratio or teeth: the built-in id is where its speed and torque are looked up.
- Hardness and wheel width need a wheel diameter or a built-in wheel. Ratio and teeth need a kind
  or a catalog entry. Otherwise they would be dropped without a word.

Loading a catalog replaces the one before. Applying it to a robot is repeatable: the same file
gives the same setup, and a row that is corrected or removed takes back what it set, the part it
left out included. A mass or part you set by hand stays, and so does the team entry it still
names. A part you left out yourself stays out, and a part you put back after a row left it out stays in. With the catalog loaded, a joint without a motor gets the team motor the CAD gears it to, and a joint whose motor is not what the catalog gives is named and left as it is. The list of guessed parts that the app saves is
meant to be copied into your catalog file, not loaded by itself: loaded alone it replaces the
catalog, and the app then says how much of the robot became a guess again.

Rules, all checked when the file is loaded, with the line that is wrong:

- A row needs a part number or a name, and has to say something: `catalog`, `kind`, a mass, a
  material or `leave_out`.
- A number or a name may be on one row only. A part that two name patterns claim is left alone and
  named, never given to one of them.
- A motor needs the `catalog` id of the motor it is. Its speed and torque come from there, and so
  do the bench's and the battery model's.
- A value typed for a part by hand in the app wins over the file.
- Semicolons and decimal commas, as Excel writes them in much of Europe, are read.

What a row sets is written into the robot's setup, so the robot opens the same on a computer that
does not have the file. A row with figures of its own becomes an entry whose id starts with
`team:` and holds a hash of its content.

Parts that still have no mass are listed heaviest first as a catalog file to fill in: "Save the
guessed parts as a list to fill in" on the weight card, or `frc-sim robot unknown --cad DIR --out
FILE.csv`.

Not done: a row cannot make a whole subassembly one product. A bought module that is a subassembly
is recognized by its name with the built-in catalog, as before.
