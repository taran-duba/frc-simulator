/** The match setup switch for pieces that squash. */
import { Switch, Tip } from "./ui";
export function SoftPieces({ on, locked, set }: { on: boolean; locked: boolean; set: (on: boolean) => void }) {
  return (
    <div className="cad-line">
      <span>
        Squishy pieces{" "}
        <Tip label="About squishy pieces">Pieces squash when something squeezes them. Only squeezed pieces deform, and the match runs slower. How stiff each piece is stays an estimate until someone measures it.</Tip>
      </span>
      <Switch name="Squishy pieces" label={on ? "On" : "Off"} on={on} set={set} disabled={locked} />
    </div>
  );
}
