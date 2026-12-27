/** Import a robot from CAD, say what moves, and put it on a robot. */
import type { ReactNode } from "react";
import type { Info } from "./types";
import type { UnitSystem } from "./units";
export type Command = <T>(op: string, data?: unknown) => Promise<T>;
export function CadWorkspace({ tabs }: {
  info: Info;
  slot: number;
  locked: boolean;
  units: UnitSystem;
  /** The Build sub-tabs, to draw at the top of the inspector. */
  tabs: ReactNode;
  command: Command;
  /** Runs an operation that returns a new `info` and restarts the match. Throws the message when refused. */
  load: (op: string, data: unknown) => Promise<void>;
  /** Asks before unapplied robot edits are lost; false means stay. */
  leave: () => Promise<boolean>;
}) {
  return <aside>{tabs}</aside>;
}
