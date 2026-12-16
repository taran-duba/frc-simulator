import { Select } from "./Select";
import { ask } from "./confirm";
import {
  duplicate,
  fields,
  groups,
  labels,
  position,
  revise,
  type Edit,
  type Group,
} from "./fieldEdit";
import type { Season, Tag } from "./types";
export function FieldEditor({
  s,
  tags,
  draft,
  set,
  apply,
  locked,
}: {
  s: Season;
  tags: Tag[];
  draft?: Edit;
  set: (e?: Edit) => void;
  apply: (s: Season) => void;
  locked: boolean;
}) {
  const kind = draft?.selection.kind;
  const dirty =
    draft &&
    fields(s, tags, draft.selection)?.[1].some(
      (v, i) => String(v) !== draft.values[i],
    );
  const discard = async () => !dirty || (await ask("Your pending field edits will be lost.", { title: "Discard field edits?", yes: "Discard", danger: true }));
  const choose = async (kind: Group, index = 0) => {
    if (!(await discard())) return;
    const selection = { kind, index },
      data = fields(s, tags, selection);
    set(data ? { selection, values: data[1].map(String) } : undefined);
  };
  const selected = draft && fields(s, tags, draft.selection);
  return (
    <fieldset disabled={locked}>
      <h3>Change the field</h3>
      <label>
        What to edit
        <Select
          value={kind ?? ""}
          onValueChange={(v) =>
            v
              ? void choose(v as Group)
              : void discard().then((yes) => yes && set())
          }
        >
          <option value="">Nothing selected</option>
          {(Object.keys(groups) as Group[])
            .filter((k) => labels(s, tags, k).length)
            .map((k) => (
              <option value={k} key={k}>
                {groups[k]}
              </option>
            ))}
        </Select>
      </label>
      {kind && draft && selected && (
        <>
          <label>
            Selection
            <Select
              value={draft.selection.index}
              onValueChange={(v) => choose(kind, +v)}
            >
              {labels(s, tags, kind).map((label, i) => (
                <option key={i} value={i}>
                  {label}
                </option>
              ))}
            </Select>
          </label>
          <p>
            {kind === "tags"
              ? "Read-only layout in meters. Use CAD registration to align the mesh."
              : "Click in 2D to set X and Y. The ring previews the new position. Distances in meters and angles in radians. Changing selection discards pending edits."}
          </p>
          <form
            onSubmit={(e) => {
              e.preventDefault();
              apply(revise(s, draft));
            }}
          >
            {selected[0].map((label, i) => (
              <label key={label}>
                {label}
                <input
                  type="number"
                  step={label === "Points" ? 1 : "any"}
                  required
                  readOnly={kind === "tags"}
                  value={draft.values[i]}
                  onChange={(e) =>
                    set({
                      ...draft,
                      values: draft.values.map((v, j) =>
                        i === j ? e.target.value : v,
                      ),
                    })
                  }
                />
              </label>
            ))}
            {kind !== "tags" && (
              <div className="action-row">
                <button className="primary" disabled={!position(draft)}>
                  Validate & reset
                </button>
                <button
                  type="button"
                  onClick={() => choose(kind, draft.selection.index)}
                >
                  Revert
                </button>
              </div>
            )}
          </form>
          {kind !== "tags" && kind !== "robots" && kind !== "cad" && (
            <details key={kind + draft.selection.index}>
              <summary>Add a copy</summary>
              <p>Set the new position above. Other properties are copied from the selected object. Check rule links under Edit as JSON.</p>
              <form onSubmit={(e) => {
                e.preventDefault();
                apply(duplicate(s, draft, String(new FormData(e.currentTarget).get("id") ?? "")));
              }}>
                {kind !== "spawns" && <label>New ID
                  <input name="id" required maxLength={64} pattern="[A-Za-z0-9_\-]+" />
                </label>}
                <button disabled={!position(draft)}>Validate copy & reset</button>
              </form>
            </details>
          )}
        </>
      )}
    </fieldset>
  );
}
