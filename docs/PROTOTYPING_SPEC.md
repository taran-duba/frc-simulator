# Robot CAD and mechanism bench · contract specification

Status: contract revision 1, December 27, 2026. Section 9 records what is implemented. This
document extends PRD.md; the owner approved replacing the PRD non-goals it contradicts
(robot CAD import, detailed motor modelling, deformable contact) on December 27, 2026. Robot
code generation, tuning dashboards and running robot code stay out: teams use MapleSim and
AdvantageScope for those.

## 1. What it is for

A design team imports the robot they are drawing, sees which parts were recognized, drives it in
a match, and tests an intake, feeder or shooter with pieces and wheels that deform before they
cut anything. It answers "does this jam more than that" and "does it fit". It does not predict an
exact feed time: wheel and piece properties are estimates until someone measures them, and every
screen that shows a result says so.

## 2. Principles

1. **Opt-in and byte-stable.** `Robot.cad`, `Piece.soft` and `Season.soft_pieces` are optional and
   omitted when absent. A season without them loads, validates, hashes and replays exactly as before.
2. **One engine.** All simulation is in the Rust core. `src/soft.rs` is the only deformable-body
   solver; the bench and matches both use it. Rapier stays the only rigid-body engine.
3. **Self-contained seasons.** A match never opens a CAD folder. `RobotCad` carries the collision
   solids, inertia and joints; the CAD mesh is only for drawing.
4. **Every number says where it came from**: `MassFrom` and `Basis`. A guess is labelled a guess.
5. **Determinism.** Same input and seed give the same result on one build. No hash-map iteration,
   wall clock, or thread-order dependence in results.
6. **Keys stay private.** Onshape keys live in the system keychain (app) or environment variables
   (CLI). They are never logged, stored in a project, put in an error message or written to a
   `Source`. Requests go only to the Onshape host the user entered, over HTTPS. When that host
   passes a read on to another `onshape.com` server, as Onshape's API guide says some do, that
   server gets a request signature and never the secret key. A redirect anywhere else stops the
   import with `E_ONSHAPE_REDIRECT`.

Types: `src/cad.rs`, `src/bench.rs`. SI units; bench angles are radians, counter-clockwise in the
side view.

## 3. Robot CAD

### 3.1 Folder

`~/.fieldlab-frc/robots/<id>/` holds `assembly.json` (`Assembly`), `positions.bin`, `indices.bin`
(as in a season package: little-endian f32 xyz metres, u32), `manifest.json` (SHA-256 of the
three) and `setup.json` (`Setup`, the only file that changes after import). The CLI writes the same
folder anywhere.

### 3.2 Importers

| Source | Gives | How |
|---|---|---|
| STEP | geometry, names, colors, placements | converter |
| Onshape link | the same plus mates, limits, relations, materials, masses | REST API: assembly definition, mass properties and a STEP translation |
| SolidWorks exporter file (`.fieldlab-robot`, a zip of `robot.json` = `Definition` and `robot.step`) | the same as Onshape | `tools/solidworks` runs beside SolidWorks on Windows |
| SolidWorks Pack and Go zip | geometry and names; mates are lost | uploaded to the user's Onshape account, converted there, then as Onshape |

The converter reads the one STEP file it is given. A STEP file that keeps parts in other files is
refused, and a drawing or data sheet it names is not opened.

`import` pairs STEP leaves with components by name and placement; both must agree for repeated
parts. An unpaired component or leaf is counted in `notes`, never guessed.

The converter shapes and meshes the distinct parts in several processes, as many as the cores and
the memory allow, and in one process where there is no fork (Windows) or a fork does not answer. The result does not depend on
how many. It writes `PROGRESS` lines, which reach the CLI's stderr and `robot_progress`.

Masses in a STEP file without a definition follow these rules:
- A catalog product counts its vendor weight once, however many solids it is drawn as. The solids share
  it and each is marked `Catalog`. There is no note about this.
- Bumpers drawn as solid blocks count as a typical set (6.8 kg), marked `Assumed`, with a note.
- One material on nearly every part is pointed out in a note, because a CAD system may have filled it in.

### 3.3 Rust interface

```rust
// cad/import.rs
pub fn converter() -> String;                       // identity hash of the robot converter
pub fn import(step:&Path, def:Option<Definition>, out:&Path, cancel:&AtomicBool) -> Result<Assembly>;
pub fn import_bundle(zip:&Path, out_parent:&Path, cancel:&AtomicBool) -> Result<Assembly>; // .fieldlab-robot
// import_saying, import_into_saying and import_bundle_saying also take say:&dyn Fn(&str) for progress
pub fn open(dir:&Path) -> Result<(Assembly, Setup)>; // verifies hashes
pub fn save_setup(dir:&Path, s:&Setup) -> Result<()>;
pub fn mesh(dir:&Path, indices:bool) -> Result<Vec<u8>>;
// cad/parts.rs
pub fn catalog() -> &'static Catalog;                // data/parts.json, embedded
pub fn recognize(name:&str, part_number:Option<&str>, size:[f32;3], volume:f32) -> Option<&'static Entry>;
pub fn motor(id:&str) -> Option<&'static MotorSpec>; // free speed, stall torque, currents, rotor inertia
pub fn density(material:&str) -> Option<f32>;        // kg/m³
// cad/links.rs
pub fn suggest(a:&Assembly) -> Setup;                // orientation, groups and joints from mates and names
pub fn check(a:&Assembly, s:&Setup) -> Result<()>;   // E_SETUP with the reason
// cad/derive.rs
pub fn derive(dir:&Path, a:&Assembly, s:&Setup) -> Result<Derived>;
pub fn apply(r:&Robot, d:&Derived, skip:&[String]) -> Result<Robot>; // skip: finding fields left out
// cad/onshape.rs
pub struct Keys { pub access:String, pub secret:String }  // Debug prints nothing
pub fn parse_link(url:&str) -> Result<Link>;
pub fn fetch(keys:&Keys, link:&Link, work:&Path, progress:&dyn Fn(&str), cancel:&AtomicBool) -> Result<(PathBuf, Definition)>;
pub fn convert_pack(keys:&Keys, zip:&Path, keep:bool, ...) -> Result<Link>;
// bench/from_cad.rs
pub fn from_cad(dir:&Path, a:&Assembly, s:&Setup, parts:&[u32], piece:BenchPiece) -> Result<(Bench, Vec<String>)>;
```

### 3.4 In the match

A robot with `cad` collides as one compound: the footprint box up to `base`, then `solids`. It is
collider 0 of the body, so contact, drive and support logic are unchanged. `profile.size` stays the
outer box (height included) and everything measured from it keeps its meaning. `inertia` replaces
the box inertia. Bots still plan with the footprint. A bot leaves a piece alone that lies in the
open top of a CAD robot, its own or another's, because no intake reaches it.

A CAD robot is often larger than the box it replaces. When it does not fit its start, applying the
CAD moves the start by up to 0.5 m and says by how much. If that is not enough it ends in `E_PLACE`.
Parts that stand clear of the robot, such as a game piece drawn next to it, start out ignored.

## 4. Parts catalog

`data/parts.json`: motors, wheels, swerve modules, gearboxes, gears, pulleys, sprockets, bearings,
shafts, electronics. Each entry has an id, kind, vendor, name patterns, mass, the properties of its
kind, a `source` URL and a `basis` (`vendor` or `estimate`). Generic patterns read tooth counts and
sizes from names ("24t HTD 5mm", "1/2 hex"). Nothing is listed as `vendor` without a page that
states it.

## 5. Bench

The solver steps extended position-based dynamics at a fixed substep. A piece is a tetrahedral
body with volume preservation; a compliant tread is an elastic layer whose rim nodes move and
recover; rollers, belts and pivots are one-degree-of-freedom bodies driven by a DC motor model with
current limit. Friction is Coulomb against the moving surface, so a roller can grip, slip or stall.

```rust
// soft.rs
pub struct Body; // nodes, tetrahedra, surface; built from a piece shape and SoftPiece
// bench/solve.rs
pub struct Run; impl Run { pub fn new(b:&Bench, seed:u32)->Result<Self>; pub fn step(&mut self) /* 0.01 s */;
  pub fn done(&self)->bool; pub fn frame(&self)->Frame; pub fn shape(&self)->Shape; pub fn trial(&self)->Trial; }
pub fn check(b:&Bench) -> Result<()>;               // E_BENCH with the reason
// bench/report.rs
pub fn run(b:&Bench, seeds:&[u32], cancel:&AtomicBool, progress:&(dyn Fn(usize)+Sync)) -> Result<Report>;
pub fn robot_patch(b:&Bench, r:&Report, robot:&Robot, stage:Stage) -> Result<Vec<Finding>>; // Stage: Intake | Feed | Shooter
// bench/materials.rs
pub fn treads() -> &'static [TreadMaterial]; pub fn pieces() -> &'static [PiecePreset]; pub fn examples() -> Vec<Bench>;
```

Accuracy checks that must hold: a piece squashed between plates gives its declared `squash` force
within 10 %; momentum and energy never grow without a motor; a free piece falls at g; a roller
against an immovable piece draws stall (or limit) current; halving the substep changes fed/jammed
counts by no more than the seed-to-seed spread.

## 6. Deforming pieces in matches

With `soft_pieces: true`, a piece that has a `soft` block is replaced by a soft body while it is
squeezed between two things, and becomes rigid again once it relaxes. At most 24 are soft at once,
or 12 when one of them needs the finer step; the rest stay rigid. The rigid body stays the piece's identity, so scoring, possession and events
do not change meaning. `Snapshot.deformed` lists `[piece, matrix]` for drawing: a
3x3 matrix, row by row in world axes, that takes the resting shape to the squashed one with its turn
included. It is omitted when nothing deforms. `Info.soft` says whether any piece of the open season
has a `soft` block; `soft` with `enabled: true` fills missing blocks from the closest piece preset
and labels them estimates.

## 7. Desktop operations

`command(op, data)`; errors are strings. The exact shapes are in web/cad.ts and web/bench.ts. Long imports use `robot_ingest`, share BUSY/CANCEL with
`ingest`, and report progress through `robot_progress`.

| Op or command | Data | Returns |
|---|---|---|
| `cad_list` | null | `[{id,name,kind,parts,mass,imported}]` |
| `cad_open` | `{id}` | `{assembly, setup, derived}` (`derived` null with `error` when setup is invalid) |
| `cad_setup` | `{id, setup}` | saves, returns `{derived, error?}` |
| `cad_suggest` | `{id}` | a fresh `Setup` |
| `cad_apply` | `{id, slot, skip:[field]}` | applies to the robot and resets, returns `info`, with `moved` (a sentence) when the start had to move |
| `cad_clear` | `{slot}` | takes the CAD off the robot, keeps its settings, resets, returns `info` |
| `cad_parts` | `{query, kind?, limit?}` | matching catalog parts, best first, 50 at most by default |
| `cad_remove` | `{id}` | deletes the installed CAD |
| `cad_bench` | `{id, parts:[u32], piece}` | `{bench, notes}` |
| `onshape_status` / `onshape_keys` / `onshape_forget` | null / `{access,secret,host}` / null | `{saved:bool, host}`; keys are never returned |
| `robot_ingest` (command) | `{source:"step"\|"solidworks"\|"onshape"\|"pack", paths?, link?, keep?, public?}` | id; without `paths` it opens the file picker. `public` is the user's yes to a public Onshape document; without it a free account ends in `E_ONSHAPE_PUBLIC` before anything is uploaded |
| `robot_progress` (command) | none | string |
| `robot_mesh` (command) | `{id, indices}` | bytes |
| `bench_presets` | null | `{examples, treads, pieces, motors}` |
| `bench_check` | `Bench` | null or an error |
| `bench_start` | `{bench, seed}` | `{shape}`: a live run |
| `bench_frames` | `{max}` | `{frames, done, trial}` in step order, empty when none are ready |
| `bench_stop` | null | null |
| `bench_report` | `{bench, seeds}` | starts; `bench_report_status` returns `{done,total,report?,error?}` |
| `bench_findings` | `{bench, report, slot, stage}` | the findings `bench_apply` would write |
| `bench_apply` | `{bench, report, slot, stage, skip}` | applies findings and resets, returns `info` |
| `bench_list` / `bench_save` / `bench_delete` | null / `{name,bench,replace}` / `{name}` | `[{name, bench}]`, in `~/.fieldlab-frc/benches` |
| `soft` | `{enabled}` | sets `season.soft_pieces`, returns `info`, with `soft_notes` naming the stiffnesses that are estimates |

## 8. CLI

`frc-sim robot import --step F | --bundle F | --onshape LINK | --pack ZIP --out DIR`
(`--host` for another Onshape host; `--pack` also takes `--keep` and `--allow-public`),
`robot inspect --cad DIR`, `robot derive --cad DIR [--setup F]`,
`robot apply --cad DIR --definition SEASON --slot N --out F`,
`bench run --bench F --seeds 1-20 [--frames F]`, `bench examples --out DIR`. Onshape keys come from
`ONSHAPE_ACCESS_KEY` and `ONSHAPE_SECRET_KEY`.

## 9. Implementation record

December 28, 2026. Everything above is implemented. "Tested" means automated tests plus the runs named here, on Linux.

| Part | State | Evidence |
|---|---|---|
| STEP import | Tested on real files | Five public full robots and one swerve chassis, 105 to 317 MB, 367 to 2,577 parts |
| SolidWorks exporter | **Never run in SolidWorks** | Builds; 60 tests against a stand-in; names and enum numbers checked against the public interop packages |
| Onshape link, Pack and Go zip | **Never run against Onshape** | Mock servers and Onshape's public API description |
| Setup, catalog, `derive` | Tested on the same six files | Most weights in them are guesses, because the files carry no materials |
| CAD robot in a match | Tested | Arena and official draft14, six CAD robots each; `tests/cad_walkthrough.py` in the real window |
| Bench | Tested against theory only | Closed forms, mirror images, finer steps and meshes, 300 random sketches; no real mechanism |
| Deforming pieces in matches | Tested | Speeds and limits in docs/BENCH_MODEL.md |
| macOS and Windows | **Not run by hand** | CI builds and tests only; keychain, file pickers, packaged import and cancelling are open |

### Additions of December 28, 2026 (the SolidWorks path)

| Part | Where | State |
|---|---|---|
| Setup carried to a later revision | `cad/revise.rs`: `pair`, `carry`, `adopt`; `Setup.revises`; `revision.json` in the robot folder | Tested: `tests/revision.rs`, `tests/workflow.rs`, the window |
| Team parts catalog | `cad/team.rs`; `Setup.team`, `PartSetup.team`; docs/PARTS_CATALOG.md | Tested: `tests/team_catalog.rs`, `tests/workflow.rs`, the window |
| Sweeps | `bench/sweep.rs`; docs/BENCH_MODEL.md 7a | Tested against the examples and by hand-made points |
| List for the cut | `bench/cut.rs`: `Proof`, `Stamp`, `changes`, `follow`, `checklist`. A result counts only while its stamp fits; untested mechanisms are named; never "ready" for part of a robot | Tested: `tests/cut_list.rs`, `tests/workflow.rs`, the window |
| Separate wheels, a motor on its arm | `bench::wheels`, `Motor.on_arm` | Measured effect in docs/BENCH_MODEL.md 7 |
| The game's own pieces on the bench | `materials::of_season` | Two bundled seasons in `tests/workflow.rs` |
| Exporter: own part number property, log, started from the app on Windows | `tools/solidworks`, `robot_ingest {source:"exporter"}` | **Never run in SolidWorks.** The Windows start is not run at all |

New operations: `cad_team`, `cad_team_load {paths?}`, `cad_team_forget`, `cad_team_template`,
`cad_team_apply {id}`, `cad_unknown {id, save?}`, `cad_materials`, `cad_revise {id, from}`,
`cad_checklist {id}`, `cad_checklist_save {id}`, `cad_exporter`, `cad_exporter_save`, `cad_exporter_numbers {numbers}`,
`bench_sweep {bench, sweep, seeds}`, `bench_sweep_status`, `bench_sweep_stop`,
`bench_sweep_set {bench, sweep, value}`, `bench_wheels {bench, id, spans}`, `bench_follow {name}`.
`cad_open` also returns `revision` and `earlier`; `cad_bench` also returns `origin`; `bench_save`
takes `origin`, `report` and `sweeps`; `bench_presets` also returns `game`, the pieces of the open
season; `robot_ingest` takes `revises`.

New CLI: `robot import --revises DIR --team FILE`, `robot team`, `robot catalog-template`,
`robot unknown`, `robot parts WORDS`, `robot revise --from DIR --cad DIR`,
`robot bench --cad DIR --parts WORD --season FILE|--piece ID --out F`, `robot follow`,
`robot checklist --cad DIR --mechanism F [--game SEASON]`, `bench sweep`, `bench pieces`, `bench run --record --cad DIR` (a result is kept with the revision and setup it ran on), `robot revise --team FILE`.

Known limits:

- Parts outside the footprint-and-solids shape do not collide, and bots plan with the outer box.
- `max_squash` is used on the bench, not in matches.
- A robot drawn turned in the CAD is pointed out, not corrected.
- Stopping the CLI with Ctrl-C during `--pack` can leave the temporary document in the user's Onshape account.
- A match with six CAD robots takes about 1.5 to 6 times as long to simulate as with boxes.
- A project or `results.json` contains a CAD robot's name, simplified collision solids and joint names. It contains no mesh and no keys.
- A project folder that carries robot CAD does not open in app versions before this one.
