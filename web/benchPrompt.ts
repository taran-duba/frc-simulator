// The text people paste into their own coding agent to sketch a mechanism from a description, and
// the reading of what it answers. The app itself calls no model.
import type { Bench, BenchPresets } from "./bench";

/** Longest description that goes into the prompt. */
export const MAX_WANT = 1000;

/** The engine keeps 7 digits; the rest of 0.07500000298 is noise. */
const write = (x: unknown) => JSON.stringify(x, (_, v) => (typeof v === "number" ? Number(v.toPrecision(7)) : v));

export function benchPrompt(want: string, { examples, treads, pieces, game, motors }: BenchPresets): string {
  const own = game?.length ?? 0;
  return `Design one robot mechanism for the mechanism bench of Fieldlab FRC, a local FRC robot simulator.

What I want:
${want.trim()}

You write one JSON file, test it with the simulator's command line tool, and change it until it works.

Tools. KIT_ROOT is the "Fieldlab season kit" folder; look in the current folder first. Treat it as read-only and work in a new folder outside it. The tool is "$KIT_ROOT/frc-sim" (frc-sim.exe on Windows). If you cannot find it or cannot run programs, still write the file, but say first that it is untested.
- frc-sim bench run --bench mechanism.json --seeds 1-20 checks the file and runs 20 tries. An E_BENCH error says what to fix. In the report, fed, stalled, jammed, lost and missed count pieces; loads has, for each roller and belt, the highest amps of the motor turning it while a piece touched it, so do not add up parts that share a motor. runs lists every try and is long.
- Add --frames frames.json to see where a piece stops: frames[].pieces[i] is a flat list of x, y, z for the points on piece i, every 0.01 s. Read it with a script, it is large.
- frc-sim bench sweep --bench mechanism.json --part ID --knob up --from -0.02 --to 0.02 tries one setting at several values. Knobs: along, up, radius, volts (0 to 12, the direction stays), ratio, current-limit. Read says first; the rest is long.

How the bench works
- It is a side view: X forward, Z up, in metres, seconds, kilograms, newtons and radians. width runs across it, between two side plates.
- rollers, belts and walls (fixed plates, drawn as a line of points) touch the pieces. ids are unique across all of them. radius is the outside radius, tread included.
- Positive volts turn a roller or belt counter-clockwise as drawn, so its top moves toward -X, its bottom toward +X and its right side up. Negative volts turn it the other way.
- ratio is motor turns per roller turn. A part takes "drive", or "follows": ["other id", turns per turn of the other, negative to reverse], or neither to spin freely.
- pivots are arms that swing under weight, a spring or contact. They have no motor. A roller, belt or wall rides on one with "on": "pivot id".
- "floor": {"friction", "speed"} puts a floor at Z = 0 that comes toward -X at speed, as when the robot drives forward. Leave it out for a mechanism inside the robot.
- feed is where the middle of each piece starts and how fast. With a floor, its speed is added to that by itself: a piece lying on the floor has velocity [0, 0]. across, along and tilt are random spread. goal is a line a piece must cross to count.
- Every field is described under Bench in KIT_ROOT/kit/season.schema.json. Unknown fields are refused. version is 1.

What usually goes wrong
- A piece moves only while something presses it against a driven surface. Make each gap smaller than the piece, by about 5 to 20 % of its size, and give it grip at every hand-over: the next roller must take it before the last one lets go.
- Missed: nothing reaches the piece. Jammed: it slips or is wedged. Stalled: too much squash or too little torque. Lost: it leaves the wrong way.
- Pieces must start in open space, and rollers must not overlap.

Rules
- Aim for at least 95 % fed on seeds 1-20, then confirm on seeds 21-60, which you did not tune on. Report both.
- Keep it buildable: real roller sizes, motors with a current limit of 40 to 60 A, and no part inside another.
- Do not make the test easier to pass: keep the piece as given, take treads from the list, leave some spread in feed, and put the goal where the mechanism really has to deliver.
- The bench has only the parts above. It cannot do elevators, powered arms, linkages or claws that open and close; a roller claw held still is fine. If what I want needs one, say so and model only the part it can.

Game pieces; copy "piece" unchanged. ${own ? `The first ${own === 1 ? "one is" : `${own} are`} from the game I have open: use ${own === 1 ? "it" : "one of those"} unless I named another.` : "Use the one I named, or the first."}
${pieces.map((p) => write(p.piece)).join("\n")}

Treads; copy these four fields. depth may be less when the roller is small.
${treads.map(({ name, depth, stiffness, friction }) => write({ material: name, depth, stiffness, friction })).join("\n")}

Motors, by id: ${motors.map((m) => `${m.id} (${m.label})`).join(", ")}

A working file to copy the format from:
${write(examples[0])}

Finish with the whole JSON file in one code block, so I can paste it into the app, and a few lines on what you changed along the way, the two test results and what you are unsure of. The bench has never been compared with a real mechanism, so do not call the design proven.`;
}

/** The bench in an agent's answer, with or without the text around it. Rust checks what is in it. */
export function readBench(answer: string): Bench {
  const json = answer.slice(answer.indexOf("{"), answer.lastIndexOf("}") + 1);
  if (!json) throw new Error("There is no mechanism in that text. Paste the whole JSON block, from the first { to the last }.");
  try {
    // Agents write null for what is absent; the sketch page expects it to be left out.
    return JSON.parse(json, (_, v) => v ?? undefined);
  } catch {
    throw new Error("That JSON is incomplete or has other text inside it. Paste only the block with the mechanism.");
  }
}
