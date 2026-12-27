/** The match setup switch for pieces that squash. */
import { Switch, Tip } from "./ui";
/** `notes` are the engine's sentences about each stiffness it had to guess when this was turned on. */
export function SoftPieces({ on, locked, notes = [], set }: { on: boolean; locked: boolean; notes?: string[]; set: (on: boolean) => void }) {
  return (
    <>
      <div className="cad-line">
        <span>
          Squishy pieces{" "}
          <Tip label="About squishy pieces">Pieces squash when something squeezes them. Only squeezed pieces deform, and the match runs slower. How stiff each piece is stays an estimate until someone measures it.</Tip>
        </span>
        <Switch name="Squishy pieces" label={on ? "On" : "Off"} on={on} set={set} disabled={locked} />
      </div>
      {on && notes.length > 0 && (
        <details className="cad-notes">
          <summary>How squishy each piece is</summary>
          <ul>
            {notes.map((note) => (
              <li key={note}>{note}</li>
            ))}
          </ul>
        </details>
      )}
    </>
  );
}
