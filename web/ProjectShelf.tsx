import { useEffect, useState } from "react";
import type { Info } from "./types";

type Props = {
  info: Info;
  locked: boolean;
  op: (name: string, data?: unknown) => Promise<void>;
};
function NameForm({
  label,
  action,
  save,
}: {
  label: string;
  action: string;
  save: (name: string) => void;
}) {
  return (
    <form
      className="name-form"
      onSubmit={(e) => {
        e.preventDefault();
        save(String(new FormData(e.currentTarget).get("name")));
      }}
    >
      <label>
        {label}
        <input
          type="text"
          required
          pattern={"[a-zA-Z0-9_\\-]{1,64}"}
          name="name"
          maxLength={64}
          title="Letters, numbers, hyphens or underscores"
        />
      </label>
      <button>{action}</button>
      <small>Letters, numbers, hyphens or underscores. No spaces.</small>
    </form>
  );
}
export function ProjectShelf({ info, locked, op }: Props) {
  const [pending, set] = useState<{
    name: string;
    action: "replace" | "delete";
  }>();
  return (
    <fieldset className="shelf" disabled={locked}>
      <h3>Save this project</h3>
      <NameForm
        label="Name"
        action="Save as new project"
        save={(name) => void op("create_named", { name })}
      />
      <h3>Open a project</h3>
      {info.hasSave || info.projects.length > 0 ? (
        <>
          <p>Opening one replaces what you have now, including anything unsaved.</p>
          <ul className="seasons">
            {info.hasSave && (
              <li>
                <div className="project-row">
                  <b>Last quick save</b>
                  <button
                    aria-label="Open last quick save"
                    onClick={() => op("load")}
                  >
                    Open
                  </button>
                </div>
              </li>
            )}
            {info.projects.map((name) => (
              <li key={name}>
                <div className="project-row">
                  <b>{name}</b>
                  <button
                    className="quiet"
                    aria-label={"Save over " + name}
                    onClick={() => set({ name, action: "replace" })}
                  >
                    Save over
                  </button>
                  <button
                    className="quiet"
                    aria-label={"Delete " + name}
                    onClick={() => set({ name, action: "delete" })}
                  >
                    Delete
                  </button>
                  <button
                    aria-label={"Open " + name}
                    onClick={() => op("load_named", name)}
                  >
                    Open
                  </button>
                </div>
                {pending?.name === name && (
                  <div className="alert" role="alert">
                    <p>
                      {pending.action === "replace"
                        ? `Replace ${name} with what you have now?`
                        : `Delete ${name}?`}{" "}
                      This cannot be undone.
                    </p>
                    <div className="action-row">
                      <button
                        onClick={() => {
                          void op(pending.action + "_named", {
                            name,
                            confirmed: true,
                          });
                          set(undefined);
                        }}
                      >
                        {pending.action === "replace"
                          ? "Yes, save over it"
                          : "Yes, delete it"}
                      </button>
                      <button className="quiet" onClick={() => set(undefined)}>
                        Cancel
                      </button>
                    </div>
                  </div>
                )}
              </li>
            ))}
          </ul>
        </>
      ) : (
        <p>Nothing saved yet. Name this project above to keep it.</p>
      )}
      <details>
        <summary>Move to another computer</summary>
        <div className="actions">
          <p className="actions-head">Project folder</p>
          <small>
            Includes the season, so it opens on any computer with Fieldlab. Only share field assets you have permission
            to redistribute.
          </small>
          <div className="action-row">
            <button onClick={() => op("write_bundle")}>Export folder…</button>
            <button onClick={() => op("read_bundle")}>Open folder…</button>
          </div>
        </div>
        <div className="actions">
          <p className="actions-head">Project file</p>
          <small>Smaller, but the other computer must already have the same season.</small>
          <div className="action-row">
            <button onClick={() => op("write_project")}>Export file…</button>
            <button onClick={() => op("read_project")}>Open file…</button>
          </div>
        </div>
      </details>
    </fieldset>
  );
}
export function SeasonShelf({
  info,
  locked,
  op,
  drops,
  ingest,
  refresh,
}: Props & {
  drops: boolean;
  ingest: (folder: boolean) => void;
  refresh: () => void;
}) {
  // Seasons can be installed from the command line while the app is open.
  useEffect(() => {
    refresh();
    window.addEventListener("focus", refresh);
    return () => window.removeEventListener("focus", refresh);
  }, []);
  const current = info.project.package;
  const row = (active: boolean) => ({
    className: "season-row",
    "data-action": active ? "In use · reload original" : "Open",
    "aria-current": active || undefined,
  });
  return (
    <fieldset className="shelf" disabled={locked}>
      <h3>Choose a season</h3>
      <p>A season is the field, game pieces and rules. Opening one starts fresh, so save your project first.</p>
      <ul className="seasons">
        {[...info.installed]
          .sort((a, b) => {
            const [x, y] = [a.split("@"), b.split("@")];
            return (
              x[0].localeCompare(y[0]) ||
              y[1].localeCompare(x[1], undefined, { numeric: true })
            );
          })
          .map((name) => {
            const [id, revision] = name.split("@");
            return (
              <li key={name}>
                <button {...row(name === current)} onClick={() => op("open", name)}>
                  <span>
                    <b>{id}</b>
                    <span className="m">@{revision}</span>
                  </span>
                </button>
              </li>
            );
          })}
        <li>
          <button {...row(!current)} onClick={() => op("range")}>
            <b>Practice range</b>
            <span className="note">Built in, not a real game</span>
          </button>
        </li>
      </ul>
      <h3>Add a season</h3>
      <div className="actions">
        <small>
          Have a finished season folder? Install it. Starting from the field CAD? Pick its .step file, the season .json
          and the WPILib tag .json together.
          {drops && " You can also drop either one on this window."}
        </small>
        <div className="action-row">
          <button onClick={() => ingest(true)}>Install season folder…</button>
          <button onClick={() => ingest(false)}>Import from CAD…</button>
        </div>
      </div>
    </fieldset>
  );
}
export function NewRevision({ locked, op }: Omit<Props, "info">) {
  return (
    <details>
      <summary>Save as a new season revision</summary>
      <p>
        Adds a copy with your applied changes to Seasons and opens it from the start. The original stays as it is.
      </p>
      <fieldset disabled={locked}>
        <NameForm
          label="Revision name"
          action="Save revision"
          save={(name) => void op("new_revision", name)}
        />
      </fieldset>
    </details>
  );
}
