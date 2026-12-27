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
