/** Step 4 of From CAD: what stands between this revision and the machine that cuts it. */
import { useEffect, useState } from "react";
import type { Checklist, CutItem, CutState } from "./cad";
import { inCad, trouble } from "./cadText";
import type { Command } from "./CadWorkspace";
import { Icon } from "./ui";
import type { UnitSystem } from "./units";

const mark: Record<CutState, { label: string; icon: "check" | "close" | "arrow" | "info" }> = {
  Done: { label: "Done", icon: "check" },
  Open: { label: "To do", icon: "arrow" },
  Failed: { label: "Failed", icon: "close" },
  Note: { label: "Note", icon: "info" },
};
function Items({ items, units }: { items: CutItem[]; units: UnitSystem }) {
  return (
    <ul className="cut-items">
      {items.map((i) => (
        <li key={i.title} className={"cut-" + i.state.toLowerCase()}>
          <span className="cut-mark" title={mark[i.state].label}>
            <Icon name={mark[i.state].icon} size={14} />
            <span className="sr-only">{mark[i.state].label}:</span>
          </span>
          <div>
            <b>{inCad(i.title, units)}</b>
            {i.lines?.map((l) => (
              <p key={l}>{inCad(l, units)}</p>
            ))}
          </div>
        </li>
      ))}
    </ul>
  );
}
/** Said on every list, as the engine's text file says it (src/bench/cut.rs CAVEAT). */
export const CAVEAT = "A pass here is a simulation result with a range, not a guarantee. The bench has not been compared with a real mechanism.";
/** Never "ready" for a robot of which only a part was tested. */
export const headline = (list: Checklist) =>
  list.ready ? "Every moving mechanism in the setup passed its bench test."
  : /^Not ready/.test(list.says) ? "Not ready to cut."
  : list.tested.length ? "Only part of the robot was tested."
  : "Not ready to cut.";
export function CutList({ id, version, units, command, toPrototype, bring, initial }: { /** The list to show until the engine has answered. */ initial?: Checklist; id: string; /** Changes when the setup was saved, so the list is asked for again. */ version: number; units: UnitSystem; command: Command; toPrototype?: () => void; /** Brings a saved mechanism of an earlier revision to this one and opens it. Resolves to why it could not, or nothing. */ bring?: (name: string, to: string) => Promise<string | null> }) {
  const [said, say] = useState("");
  const [list, setList] = useState<Checklist | null>(initial ?? null);
  const [error, setError] = useState("");
  const [saved, setSaved] = useState("");
  useEffect(() => {
    let live = true;
    setError("");
    command<{ list: Checklist }>("cad_checklist", { id }).then(
      (v) => live && setList(v.list),
      (e) => live && setError(trouble(e).text),
    );
    return () => {
      live = false;
    };
  }, [id, version, command]);
  if (error) return <p className="alert">{error}</p>;
  if (!list) return <p className="note">Reading what is on file</p>;
  return (
    <>
      <div className={"card cut-head " + (list.ready ? "cut-ready" : "cut-waiting")} data-testid="cut-list">
        <div className="card-head">
          <h3>
            {list.robot}, revision {list.revision}
          </h3>
        </div>
        <p className="cut-says">
          <b>{headline(list)}</b> {list.says.replace(/^Not ready to cut: /, "").replace(/^./, (c) => c.toUpperCase())}
        </p>
        <p className="note">{CAVEAT}</p>
        <p className="note">This list reads what is on file: the setup, the saved mechanisms and their tests. It cannot know about a test you did not save.</p>
      </div>
      <div className="card">
        <div className="card-head">
          <h3>The robot</h3>
        </div>
        <Items items={list.items} units={units} />
      </div>
      {list.mechanisms.map((m) => (
        <div className="card" key={m.name}>
          <div className="card-head">
            <h3>{m.name}</h3>
          </div>
          <Items items={m.items} units={units} />
          {m.earlier && bring && (
            <div className="action-row">
              <button type="button" onClick={() => void bring(m.name, id).then((problem) => say(problem ?? ""))}>
                Bring it to this revision
              </button>
              <small className="note">Opens it in Prototype on this revision, whichever other revisions there are. Test it there and save.</small>
            </div>
          )}
        </div>
      ))}
      {said && (
        <p className="alert" role="alert">
          {said}
        </p>
      )}
      <div className="foot">
        {toPrototype && (
          <button type="button" onClick={toPrototype}>
            Open Prototype
          </button>
        )}
        <span className="grow" />
        {saved && <span role="status">Saved {saved}</span>}
        <button
          type="button"
          className="with-icon"
          onClick={() =>
            void command<string>("cad_checklist_save", { id }).then(
              (name) => setSaved(name),
              (e) => !/Cancelled/.test(String(e)) && setError(trouble(e).text),
            )
          }
        >
          <Icon name="save" />
          Save as text
        </button>
      </div>
    </>
  );
}
