/** Every part with its mass and where that came from. Guesses are fixed by typing a mass or naming the real part. */
import { useEffect, useMemo, useState } from "react";
import type { Assembly, CatalogPart, Setup } from "./cad";
import { MaybeNumber } from "./CadBoxes";
import { findParts, guessed, override, partRows, type PartRow } from "./cadSetup";
import { massFrom, trouble } from "./cadText";
import { Select } from "./Select";
import { Icon, Switch, Tip } from "./ui";
import { show, unit, type UnitSystem } from "./units";

type Find = (query: string) => Promise<CatalogPart[]>;
const page = 60;

/** Looks a part up in the catalog; the search starts from the part's own name. */
function Catalog({ name, find, choose, units }: { name: string; find: Find; choose: (p: CatalogPart) => void; units: UnitSystem }) {
  const [query, setQuery] = useState(name);
  const [found, setFound] = useState<CatalogPart[] | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    let live = true;
    const t = setTimeout(() => {
      if (!query.trim()) return setFound(null);
      find(query).then(
        (list) => live && (setFound(list), setError("")),
        (e) => live && setError(trouble(e).text),
      );
    }, 250);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [query, find]);
  return (
    <div className="cad-catalog">
      <input aria-label="Search the parts catalog" value={query} onChange={(e) => setQuery(e.target.value)} spellCheck={false} />
      {error && <p className="alert">{error}</p>}
      {found && !found.length && <p className="note">No match. Try fewer words, such as "kraken" or "battery", or type the mass.</p>}
      {found && found.length > 0 && (
        <ul>
          {found.map((p) => (
            <li key={p.id}>
              <button type="button" className="cad-row" onClick={() => choose(p)}>
                <b>{p.label}</b>
                <span>
                  {p.vendor}
                  {p.mass !== undefined && p.mass !== null ? ` · ${show(p.mass, "mass", units)}${p.basis === "estimate" ? ", estimated" : ""}` : " · no weight listed"}
                </span>
                <Icon name="check" />
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

export function massLabel(r: PartRow): { label: string; says: string; guess: boolean } {
  if (r.ignored) return { label: "Left out", says: "Not counted, not drawn in a match.", guess: false };
  if (r.team) return { label: "Team catalog", says: `From your team catalog: ${r.team}.`, guess: false };
  if (r.set) return { label: "You set it", says: r.catalog ? "The weight of the part you picked." : "The mass you typed.", guess: false };
  return { ...massFrom[r.part.mass_from], guess: guessed(r) };
}

export function Parts({ a, setup, selected, units, find, select, edit, onlyGuesses, materials = [] }: {
  /** Materials the engine knows, for a part whose mass is its volume times a density. */
  materials?: { label: string; density: number }[];
  a: Assembly;
  setup: Setup;
  selected: ReadonlySet<number>;
  units: UnitSystem;
  find: Find;
  /** `add` keeps what is selected already, and the joint that is open. */
  select: (parts: number[], add?: boolean) => void;
  edit: (s: Setup) => void;
  /** Starts with the guessed parts only. */
  onlyGuesses?: boolean;
}) {
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<"mass" | "name">("mass");
  const [only, setOnly] = useState(!!onlyGuesses);
  const [most, setMost] = useState(page);
  const [looking, look] = useState<string | null>(null);
  const rows = useMemo(() => partRows(a, setup), [a, setup]);
  const list = useMemo(() => findParts(rows, query, sort, only), [rows, query, sort, only]);
  const guesses = useMemo(() => rows.filter(guessed).reduce((n, r) => n + r.ids.length, 0), [rows]);
  // A row is open when exactly its copies are selected, so picking in the model opens it too.
  const opened = selected.size ? rows.find((r) => (selected.size === 1 ? r.ids.includes([...selected][0]) : r.ids.length === selected.size && r.ids.every((i) => selected.has(i)))) : undefined;
  const mass = unit("mass", units);
  const top = opened && !list.slice(0, most).includes(opened) && list.includes(opened) ? [opened, ...list.filter((r) => r !== opened)] : list;
  return (
    <div className="card">
      <div className="card-head">
        <h3>Parts</h3>
        <Tip label="About part masses">Set materials in your CAD program for the best numbers. Copies of the same part are listed once and changed together.</Tip>
      </div>
      <div className="cad-find">
        <input
          type="search"
          aria-label="Search parts"
          placeholder={`Search ${a.parts.length} parts`}
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            setMost(page);
          }}
        />
        <span className="segmented" role="group" aria-label="Sort by">
          {(["mass", "name"] as const).map((k) => (
            <button key={k} type="button" className={sort === k ? "on" : ""} aria-pressed={sort === k} onClick={() => setSort(k)}>
              {k === "mass" ? "Heaviest" : "A to Z"}
            </button>
          ))}
        </span>
      </div>
      <label>
        <input type="checkbox" checked={only} onChange={(e) => setOnly(e.target.checked)} />
        Only guessed masses ({guesses} {guesses === 1 ? "part" : "parts"})
      </label>
      {!list.length && <p className="empty">{only && !query ? "No guesses left. Every mass has a source." : "No part matches that."}</p>}
      <ul className="cad-parts">
        {top.slice(0, most).map((r) => {
          const from = massLabel(r),
            open = r === opened;
          return (
            <li key={r.part.id} className={open ? "open" : r.ids.every((i) => selected.has(i)) ? "picked" : ""}>
              <button
                type="button"
                className="cad-part"
                aria-expanded={open}
                onClick={(e) => {
                  look(null);
                  // Enter with Shift held arrives here as a click with Shift held.
                  if (e.shiftKey) return select(r.ids, true);
                  select(open ? [] : r.ids);
                }}
              >
                <span className="cad-name">
                  <b>{r.part.name}</b>
                  {r.ids.length > 1 && <small> × {r.ids.length}</small>}
                </span>
                <span className="m">{r.ignored ? "0" : show(r.mass * r.ids.length, "mass", units)}</span>
                <span className={"cad-from" + (from.guess ? " guess" : "")}>{from.label}</span>
              </button>
              {open && (
                <div className="cad-edit">
                  <p className="note">
                    {from.says}
                    {r.part.material ? ` ${r.part.material}.` : ""}
                    {r.part.path.length > 1 ? ` In ${r.part.path.slice(0, -1).join(", ")}.` : ""}
                  </p>
                  {!r.ignored && (
                    <label>
                      <span>Mass{r.ids.length > 1 && <small>each of {r.ids.length}</small>}</span>
                      <MaybeNumber label={"Mass of " + r.part.name} value={r.mass * mass.k} min={0} max={200 * mass.k} digits={3} suffix={mass.label} set={(v) => edit(override(setup, r.ids, { mass: v === undefined ? undefined : v / mass.k }))} />
                    </label>
                  )}
                  {!r.ignored && materials.length > 0 && r.part.volume > 0 && (
                    <label>
                      <span>
                        Made of <small>sets the mass from its shape</small>
                      </span>
                      <Select
                        release
                        aria-label={"Material of " + r.part.name}
                        value="pick"
                        onValueChange={(v) => {
                          const m = materials.find((x) => x.label === v);
                          if (m) edit(override(setup, r.ids, { mass: Math.round(m.density * r.part.volume * 1e5) / 1e5 }));
                        }}
                      >
                        <option value="pick" disabled>
                          Choose a material
                        </option>
                        {materials.map((m) => (
                          <option key={m.label} value={m.label}>
                            {m.label} ({show(m.density * r.part.volume, "mass", units)})
                          </option>
                        ))}
                      </Select>
                    </label>
                  )}
                  <div className="action-row">
                    {!r.ignored && (
                      <button type="button" aria-expanded={looking === r.key} onClick={() => look(looking === r.key ? null : r.key)}>
                        {looking === r.key ? "Close the catalog" : "Pick the real part"}
                      </button>
                    )}
                    {(r.set || (r.catalog !== undefined && r.catalog !== r.part.catalog)) && (
                      <button type="button" className="quiet" onClick={() => edit(override(setup, r.ids, { mass: undefined, catalog: undefined }))}>
                        Undo my change
                      </button>
                    )}
                  </div>
                  {looking === r.key && !r.ignored && (
                    <Catalog
                      name={r.part.name}
                      find={find}
                      units={units}
                      choose={(p) => {
                        look(null);
                        edit(override(setup, r.ids, { catalog: p.id, ...(p.mass !== undefined && p.mass !== null ? { mass: p.mass } : {}) }));
                      }}
                    />
                  )}
                  <Switch
                    name="Count this part"
                    label={r.ignored ? "Left out of the robot" : "Part of the robot"}
                    on={!r.ignored}
                    set={(on) => edit(override(setup, r.ids, { ignored: !on }))}
                  />
                </div>
              )}
            </li>
          );
        })}
      </ul>
      {list.length > most && (
        <button type="button" onClick={() => setMost(most + 200)}>
          Show more ({list.length - most} left)
        </button>
      )}
    </div>
  );
}
