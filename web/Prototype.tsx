/** Sketch one mechanism, run it with pieces and wheels that deform, and send the result to a robot. */
import type { Info } from "./types";
import type { UnitSystem } from "./units";
import type { Command } from "./CadWorkspace";
export function Prototype(_: {
  info: Info;
  slot: number;
  locked: boolean;
  units: UnitSystem;
  command: Command;
  /** Runs an operation that returns a new `info` and restarts the match. Throws the message when refused. */
  load: (op: string, data: unknown) => Promise<void>;
}) {
  return <section className="work" />;
}
