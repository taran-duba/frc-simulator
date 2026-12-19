import { useId, useMemo, useState } from "react";
import { Glyph } from "./Glyph";
import { parts, systems, type Part, type System } from "./library";
import { searcher } from "./search";

const find = searcher(parts);
const systemLabel = Object.fromEntries(systems.map((s) => [s.id, s.label])) as Record<System, string>;
const statusLabel: Record<string, string> = {
  restricted: "Restricted",
  illegal: "Illegal",
  obsolete: "Past game",
  discontinued: "Discontinued",
  declining: "Declining",
};

/** A combobox over the mechanism catalog: type a name, alias, keyword, season or game piece. */
export function MechanismSearch({ system, choose, placeholder }: { system?: System; choose: (p: Part) => void; placeholder?: string }) {
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const [open, setOpen] = useState(false);
  const id = useId();
  const hits = useMemo(() => find(query, { system, limit: 8 }), [query, system]);
  const shown = open && query.trim() !== "";
  const pick = (p: Part) => {
    choose(p);
    setQuery("");
    setOpen(false);
  };
  return (
    <div className="msearch">
      <input
        type="search"
        role="combobox"
        aria-label={system ? `Search ${systemLabel[system].toLowerCase()} mechanisms` : "Search all mechanisms"}
        aria-expanded={shown}
        aria-controls={id}
        aria-autocomplete="list"
        aria-activedescendant={shown && hits[active] ? `${id}-${active}` : undefined}
        placeholder={placeholder ?? "Search: name, nickname, season, game piece…"}
        value={query}
        onChange={(e) => {
          setQuery(e.target.value);
          setActive(0);
          setOpen(true);
        }}
        onFocus={() => setOpen(true)}
        onBlur={() => setOpen(false)}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown" || e.key === "ArrowUp") {
            e.preventDefault();
            if (!hits.length) return;
            setOpen(true);
            setActive((a) => (a + (e.key === "ArrowDown" ? 1 : hits.length - 1)) % hits.length);
          } else if (e.key === "Enter" && shown && hits[active]) {
            e.preventDefault();
            pick(hits[active].part);
          } else if (e.key === "Escape") {
            if (shown) e.stopPropagation();
            setOpen(false);
          }
        }}
      />
      {shown && (
        <ul id={id} role="listbox" className="msearch-list" aria-label="Matching mechanisms">
          {hits.length ? (
            hits.map((h, i) => (
              <li
                key={h.part.id}
                id={`${id}-${i}`}
                role="option"
                aria-selected={i === active}
                className={i === active ? "active" : undefined}
                // Pick on mouse down, before the input's blur closes the list.
                onMouseDown={(e) => {
                  e.preventDefault();
                  pick(h.part);
                }}
                onMouseEnter={() => setActive(i)}
              >
                <Glyph kind={h.part.glyph} size={24} />
                <span>
                  <b>{h.part.name}</b>
                  <span className="m">
                    {systemLabel[h.part.system]}
                    {h.reason ? " · " + h.reason : ""}
                  </span>
                </span>
                {h.part.status && statusLabel[h.part.status] && <span className="flag">{statusLabel[h.part.status]}</span>}
              </li>
            ))
          ) : (
            <li className="empty" role="option" aria-selected={false} aria-disabled>
              No mechanism matches “{query.trim()}”
            </li>
          )}
        </ul>
      )}
    </div>
  );
}
