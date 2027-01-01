/** What to work on: an example, a saved bench, a mechanism from the robot's CAD, or a blank page. */
import type { Bench, SavedBench } from "./bench";
import { useStore, type Session } from "./benchSession";
import { Icon } from "./ui";

export function StartPanel({ session, open, remove, follow, fromCad, describe }: { session: Session; /** Asks about unsaved changes, then opens. */ open: (bench: Bench | null, file?: string) => void; remove: (name: string) => void; /** Brings a saved mechanism up to the next revision of its robot. */ follow?: (name: string) => void; fromCad: () => void; describe: () => void }) {
  const s = useStore(session.state);
  if (s.startError)
    return (
      <div className="stacked">
        <p className="alert static" role="alert">
          {s.startError}
        </p>
        <button onClick={() => void session.reload()}>Try again</button>
      </div>
    );
  if (!s.presets) return <p className="note">Loading examples…</p>;
  return (
    <div className="bench-start-panel">
      {s.doc && (
        <button className="quiet with-icon" onClick={() => session.state.set({ choosing: false })}>
          <Icon name="back" />
          Back to {s.doc.now.name || "the sketch"}
        </button>
      )}
      {!s.doc && (
        <>
          <h2>Test a mechanism before you build it</h2>
          <p className="lead">Sketch rollers, belts and plates from the side, then watch game pieces squash through them. Start with an example and change it.</p>
        </>
      )}
      <Shelf title="Examples" items={s.presets.examples.map((bench) => ({ name: bench.name, bench }))} open={(x) => open(x.bench)} />
      {s.saves.length > 0 && <Shelf title="Saved" items={s.saves} open={(x) => open(x.bench, x.name)} remove={remove} follow={follow} />}
      <h3>Your own</h3>
      <div className="action-row">
        <button onClick={() => open(null)}>Blank sketch</button>
        <button onClick={fromCad}>From robot CAD</button>
        <button onClick={describe}>Describe it…</button>
      </div>
    </div>
  );
}
/** "from Robot v2 · 20 of 20 through" for a mechanism made from CAD. */
export const history = (x: SavedBench) => (x.origin ? [`from ${x.origin.name}`, x.report ? `${x.report.fed} of ${x.report.pieces} through in ${x.report.trials} tries` : "not tested"].join(" · ") : "");
function Shelf({ title, items, open, remove, follow }: { title: string; items: SavedBench[]; open: (x: SavedBench) => void; remove?: (name: string) => void; follow?: (name: string) => void }) {
  return (
    <>
      <h3>{title}</h3>
      <ul className="bench-shelf">
        {items.map((x) => (
          <li key={x.name}>
            <button className="open" onClick={() => open(x)}>
              <Thumb bench={x.bench} />
              <span>
                <b>{x.name}</b>
                <small>{contents(x.bench)}</small>
                {x.origin && <small>{history(x)}</small>}
              </span>
            </button>
            {follow && x.origin && (
              <button className="quiet" title="Make it again from the next revision of this robot, keeping your motors and settings" onClick={() => follow(x.name)}>
                Bring to new revision
              </button>
            )}
            {remove && (
              <button className="quiet" aria-label={"Delete " + x.name} onClick={() => remove(x.name)}>
                Delete
              </button>
            )}
          </li>
        ))}
      </ul>
    </>
  );
}
const count = (n: number, word: string) => (n ? [`${n} ${word}${n === 1 ? "" : "s"}`] : []);
/** "2 rollers, 1 plate · Fuel (2026)" */
export const contents = (b: Bench) => [[...count(b.rollers?.length ?? 0, "roller"), ...count(b.belts?.length ?? 0, "belt"), ...count(b.walls?.length ?? 0, "plate"), ...count(b.pivots?.length ?? 0, "pivot")].join(", ") || "empty", b.piece.name].join(" · ");
/** A small drawing of the mechanism, from its own geometry. */
function Thumb({ bench: b }: { bench: Bench }) {
  const points = [...(b.rollers ?? []).flatMap((r) => [[r.center[0] - r.radius, r.center[1] - r.radius], [r.center[0] + r.radius, r.center[1] + r.radius]]), ...(b.belts ?? []).flatMap((r) => [r.from, r.to]), ...(b.walls ?? []).flatMap((w) => w.points), [b.feed.at[0] + b.piece.radius, b.feed.at[1] + b.piece.radius], [b.feed.at[0] - b.piece.radius, b.feed.at[1] - b.piece.radius]];
  const [xs, zs] = [points.map((p) => p[0]), points.map((p) => p[1])],
    [x0, x1, z0, z1] = [Math.min(...xs), Math.max(...xs), Math.min(...zs), Math.max(...zs)],
    size = Math.max((x1 - x0) / 60, (z1 - z0) / 36) * 1.12;
  return (
    <svg className="bench-thumb" width={64} height={40} viewBox={`${(x0 + x1) / 2 - 32 * size} ${-(z0 + z1) / 2 - 20 * size} ${64 * size} ${40 * size}`} aria-hidden="true" strokeWidth={1.4 * size}>
      <circle className="piece" cx={b.feed.at[0]} cy={-b.feed.at[1]} r={b.piece.radius} />
      {b.walls?.map((w) => <path key={w.id} d={"M" + w.points.map(([x, z]) => `${x} ${-z}`).join("L") + (w.closed ? "Z" : "")} />)}
      {b.belts?.map((r) => <path key={r.id} className="belt" d={`M${r.from[0]} ${-r.from[1]}L${r.to[0]} ${-r.to[1]}`} strokeWidth={2 * r.radius} />)}
      {b.rollers?.map((r) => <circle key={r.id} className="roller" cx={r.center[0]} cy={-r.center[1]} r={r.radius} />)}
    </svg>
  );
}
