/** The match setup switch for pieces that squash. */
import { inUnits } from "./engineText";
import type { Piece } from "./types";
import { Switch, Tip } from "./ui";
/**
 * One sentence per piece. The engine's own, from when this was turned on, says what a guess was
 * scaled from; a match opened later only has the number, so that is what is shown.
 */
export const softness = (pieces: Pick<Piece, "id" | "soft">[], notes: string[] = []): string[] =>
  pieces.map(
    (p) =>
      // The unit system does not matter here: the engine gives these forces in N, as the app does.
      notes.filter((n) => n.startsWith(p.id + ": ")).map((n) => inUnits(n, "metric"))[0] ??
      (p.soft ? `${p.id}: it takes about ${p.soft.squash} N to squash it by 10%. Treat this as an estimate unless your team measured it.` : `${p.id}: it stays rigid.`),
  );
/** `notes` are the engine's sentences about each stiffness it had to guess when this was turned on. */
export function SoftPieces({ on, locked, pieces, notes, set }: { on: boolean; locked: boolean; pieces: Pick<Piece, "id" | "soft">[]; notes?: string[]; set: (on: boolean) => void }) {
  return (
    <>
      <div className="cad-line">
        <span>
          Squishy pieces{" "}
          <Tip label="About squishy pieces">Pieces squash when something squeezes them. Only squeezed pieces deform, and the match runs slower. How stiff each piece is stays an estimate until someone measures it.</Tip>
        </span>
        <Switch name="Squishy pieces" label={on ? "On" : "Off"} on={on} set={set} disabled={locked} />
      </div>
      {on && (
        <details className="cad-notes">
          <summary>How squishy each piece is</summary>
          <ul>
            {softness(pieces, notes).map((note) => (
              <li key={note}>{note}</li>
            ))}
          </ul>
        </details>
      )}
    </>
  );
}
