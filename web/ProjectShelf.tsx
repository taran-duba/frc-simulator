import { useState } from "react";
import type { Info } from "./types";

type Props = {
  info: Info;
  locked: boolean;
  op: (name: string, data?: unknown) => Promise<void>;
};
export function ProjectShelf({ info, locked, op }: Props) {
  const [pending, set] = useState<{
    name: string;
    action: "replace" | "delete";
  }>();
  const saveForm = (revision: boolean) => (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        const name = String(new FormData(e.currentTarget).get("name"));
        void op(
          revision ? "new_revision" : "create_named",
          revision ? name : { name },
        );
      }}
    >
      <label>
        {revision ? "New revision" : "New project"}
        <input
          type="text"
          required
          pattern={"[a-zA-Z0-9_\\-]{1,64}"}
          name="name"
          maxLength={64}
          title="Letters, numbers, hyphens or underscores"
        />
      </label>
      <button>
        {revision ? "Install as new draft" : "Save current setup"}
      </button>
    </form>
  );
  return (
    <fieldset disabled={locked}>
      {saveForm(false)}
      <p>
        Use letters, numbers, hyphens or underscores. Projects save applied
        settings, robots and routines.
      </p>
      {info.projects.length > 0 && (
        <details open>
          <summary>Saved projects · newest first</summary>
          {info.projects.map((name) => (
            <article key={name}>
              <strong>{name}</strong>
              <div>
                <button onClick={() => op("load_named", name)}>Open</button>
                <button onClick={() => set({ name, action: "replace" })}>
                  Replace
                </button>
                <button onClick={() => set({ name, action: "delete" })}>
                  Delete
                </button>
              </div>
              {pending?.name === name && (
                <div className="alert">
                  Permanently {pending.action} {name}
                  {pending.action === "replace" ? " with current setup" : ""}?
                  <button
                    onClick={() => {
                      void op(pending.action + "_named", {
                        name,
                        confirmed: true,
                      });
                      set(undefined);
                    }}
                  >
                    Confirm {pending.action}
                  </button>
                  <button onClick={() => set(undefined)}>Cancel</button>
                </div>
              )}
            </article>
          ))}
        </details>
      )}
      {info.project.package && (
        <details>
          <summary>Duplicate season</summary>
          <p>
            Creates a new installed draft from applied settings and the original
            field assets. Opens at tick zero.
          </p>
          {saveForm(true)}
        </details>
      )}
    </fieldset>
  );
}
