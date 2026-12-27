// What the engine really answers, for tests: three examples, three frames of the stalled one, and
// a report of ten trials for each of two designs. Recorded with `frc-sim bench` and rounded to 1e-5.
import type { Bench, BenchFrame, BenchPresets, BenchShape, Finding, Report, Trial } from "./bench";
import { filled } from "./benchSketch";
import recorded from "./fixtures/bench/engine.json";

type Engine = { presets: BenchPresets; shape: BenchShape; frames: BenchFrame[]; trial: Trial; stall: Report; good: Report; findings: Finding[] };
export const engine = recorded as unknown as Engine;
export const [intake, arm, roof] = engine.presets.examples.map((b: Bench) => filled(b));
