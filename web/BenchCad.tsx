/** Makes a bench from parts of a robot's CAD: pick the robot, then the parts of one mechanism. */
import { useEffect, useState } from "react";
import type { Bench, BenchPiece, Origin, PiecePreset } from "./bench";
import type { CadEntry, CadOpen } from "./cad";
import { sentence } from "./benchWords";
import type { UnitSystem } from "./parameters";
import type { Command } from "./CadWorkspace";
import { Select } from "./Select";
import { Icon, Modal, Tip } from "./ui";

export type CadBench = { bench: Bench; notes: string[]; origin?: Origin };
/** The setup's groups, and the parts in none of them, which belong to the frame. */
export function groupsOf({ assembly, setup }: Pick<CadOpen, "assembly" | "setup">): { name: string; parts: number[] }[] {
  const taken = new Set(setup.groups.flatMap((g) => g.parts)),
    off = new Set(setup.parts.filter((p) => p.ignored).map((p) => p.part)),
    rest = assembly.parts.map((p) => p.id).filter((id) => !taken.has(id) && !off.has(id));
  return [...setup.groups.map((g) => ({ name: g.name, parts: g.parts.filter((id) => !off.has(id)) })), ...(rest.length ? [{ name: "Frame and everything else", parts: rest }] : [])].filter((g) => g.parts.length);
}
/** Parts drawn in an open group; a whole robot can have thousands. */
const SHOWN = 60;

export function CadImport({ open, close, pieces, piece, command, units, toCad, made }: { open: boolean; close: () => void; pieces: PiecePreset[]; /** The piece of the open sketch, offered first. */ piece?: BenchPiece; command: Command; units: UnitSystem; /** Opens the page that imports robot CAD. */ toCad: () => void; made: (b: CadBench) => void }) {
  const [robots, setRobots] = useState<CadEntry[] | null>(null),
    [id, setId] = useState(""),
    [cad, setCad] = useState<CadOpen | null>(null),
    [picked, setPicked] = useState<ReadonlySet<number>>(new Set()),
    [which, setWhich] = useState(""),
    [find, setFind] = useState(""),
    [error, setError] = useState(""),
    [busy, setBusy] = useState(false);
  useEffect(() => {
    if (!open) return;
    let current = true;
    setError("");
    setRobots(null);
    command<CadEntry[]>("cad_list")
      .then((r) => {
        if (!current) return;
        setRobots(r);
        setId((now) => (r.some((x) => x.id === now) ? now : (r[0]?.id ?? "")));
      })
      .catch((e) => current && setError(sentence(e)));
    return () => {
      current = false;
    };
  }, [open, command]);
  useEffect(() => {
    if (!open || !id) return;
    let current = true;
    setCad(null);
    setPicked(new Set());
    setError("");
    command<CadOpen>("cad_open", { id })
      .then((c) => current && setCad(c))
      .catch((e) => current && setError(sentence(e)));
    return () => {
      current = false;
    };
  }, [open, id, command]);
  const make = async () => {
    setBusy(true);
    setError("");
    try {
      const chosen = pieces.find((p) => p.id === which)?.piece ?? piece ?? pieces[0].piece;
      made(await command<CadBench>("cad_bench", { id, parts: [...picked].sort((a, b) => a - b), piece: chosen }));
      close();
    } catch (e) {
      setError(sentence(e, units));
    }
    setBusy(false);
  };
  return (
    <Modal
      open={open}
      close={close}
      title="Bring in a mechanism from robot CAD"
      icon="upload"
      testId="bench-cad"
      footer={
        <>
          <span className="note">{!cad ? "" : picked.size ? `${picked.size} ${picked.size === 1 ? "part" : "parts"} picked` : "Pick the parts of one mechanism"}</span>
          <span className="grow" />
          <button className="quiet" onClick={close}>
            Cancel
          </button>
          <button className="primary" disabled={!picked.size || busy} onClick={() => void make()}>
            {busy ? "Working…" : "Make a sketch"}
          </button>
        </>
      }
    >
      {error && (
        <p className="alert static" role="alert">
          {error}
        </p>
      )}
      {!robots && !error && <p className="note">Looking for imported robots…</p>}
      {robots?.length === 0 && (
        <>
          <p>No robot CAD is imported yet. Bring one in under Build, From CAD, then come back here. Your sketch stays open.</p>
          <div className="action-row">
            <button className="with-icon" onClick={() => (close(), toCad())}>
              <Icon name="upload" />
              Go to From CAD
            </button>
          </div>
        </>
      )}
      {robots && robots.length > 0 && (
        <>
          <label>
            Robot
            <Select aria-label="Robot CAD" value={id} onValueChange={setId}>
              {robots.map((r) => (
                <option key={r.id} value={r.id}>
                  {r.name}
                </option>
              ))}
            </Select>
          </label>
          <label>
            Game piece
            <Select aria-label="Piece to test with" value={which || (piece ? "own" : pieces[0]?.id)} onValueChange={(v) => setWhich(v === "own" ? "" : v)}>
              {piece && <option value="own">{piece.name} (as in your sketch)</option>}
              {pieces.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.piece.name}
                </option>
              ))}
            </Select>
          </label>
          {!cad && !error && <p className="note">Opening the CAD…</p>}
          {cad && (
            <>
              <div className="bench-cad-head">
                <b>Parts</b>
                <Tip label="Which parts to pick">Pick the rollers and belts of one mechanism and the plates that touch the piece. Leave out bearings, screws and electronics.</Tip>
                <span className="grow" />
                <input aria-label="Find a part" placeholder="Find a part" value={find} onChange={(e) => setFind(e.target.value)} />
              </div>
              <PartTree cad={cad} find={find} picked={picked} set={setPicked} />
            </>
          )}
        </>
      )}
    </Modal>
  );
}
export function PartTree({ cad, find, picked, set }: { cad: Pick<CadOpen, "assembly" | "setup">; find: string; picked: ReadonlySet<number>; set: (p: ReadonlySet<number>) => void }) {
  const name = new Map(cad.assembly.parts.map((p) => [p.id, p.name])),
    want = find.trim().toLowerCase();
  const toggle = (ids: number[], on: boolean) => {
    const next = new Set(picked);
    ids.forEach((id) => (on ? next.add(id) : next.delete(id)));
    set(next);
  };
  const groups = groupsOf(cad).map((g) => ({ ...g, found: want && !g.name.toLowerCase().includes(want) ? g.parts.filter((id) => name.get(id)?.toLowerCase().includes(want)) : g.parts }));
  const seen = groups.filter((g) => g.found.length);
  if (!seen.length) return <p className="empty">No part is named like that.</p>;
  return (
    <div className="bench-tree">
      {seen.map((g) => {
        const some = g.parts.filter((id) => picked.has(id)).length;
        return (
          <details key={g.name} open={!!want || undefined}>
            <summary>
              <input
                type="checkbox"
                aria-label={"All of " + g.name}
                checked={some === g.parts.length}
                ref={(el) => {
                  if (el) el.indeterminate = some > 0 && some < g.parts.length;
                }}
                onClick={(e) => e.stopPropagation()}
                onChange={(e) => toggle(g.parts, e.target.checked)}
              />
              <span>{g.name}</span>
              <small>{some ? `${some} of ${g.parts.length}` : g.parts.length}</small>
            </summary>
            {g.found.slice(0, SHOWN).map((id) => (
              <label key={id}>
                <input type="checkbox" checked={picked.has(id)} onChange={(e) => toggle([id], e.target.checked)} />
                {name.get(id) ?? `Part ${id}`}
              </label>
            ))}
            {g.found.length > SHOWN && <p className="note">And {g.found.length - SHOWN} more. Search to find them.</p>}
          </details>
        );
      })}
    </div>
  );
}
