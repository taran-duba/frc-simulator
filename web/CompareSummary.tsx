// The plain-language top of a comparison: who scored more, what fouls cost, the few stats that
// matter and why. Every number is a mean from the saved record; the statistics stay below it.
import { armLabels, coverage, headline, num, seedDifferences, type ExperimentRecord, type Kind, type MetricSummary } from "./experiments";
import type { UnitSystem } from "./parameters";

/** What each kind of comparison leads with. Robots are judged on their own points. */
export const leadKey = (k: Kind) => (k === "Alliance" ? "alliance.score" : "focus.direct_points");
/** Names without the "A: " prefix the engine gives its default labels. */
export function names(r: ExperimentRecord, units: UnitSystem): [string, string] {
  const id = r.spec.baseline.season.robots[r.spec.slot]?.id ?? "robot";
  const [a, b] = armLabels(r.spec, units).map((l) => l.replace(/^[AB]: /, ""));
  return [a === "current project" ? `Current ${id}` : a, b === "variant" ? `New ${id}` : b];
}
export type StatRow = { label: string; a: string; b: string; better: "a" | "b" | null };
export type Summed = { title: string; lead: string; foul: string | null; stats: StatRow[]; why: string[]; means: [number, number] | null };

const percent = (v: number) => Math.round(v * 100) + "%";
const round = (v: number) => num(Math.round(v));

export function summed(r: ExperimentRecord, units: UnitSystem): Summed {
  const [A, B] = names(r, units),
    key = leadKey(r.spec.kind),
    get = (k: string) => r.summary.metrics.find((m) => m.key === k),
    lead = get(key),
    p = lead?.paired;
  if (!lead?.baseline || !lead.variant || !p) return { title: "No finished matches to compare", lead: "", foul: null, stats: [], why: [], means: null };
  const [a, b] = [lead.baseline.mean, lead.variant.mean],
    decided = p.verdict === "FavorsVariant" || p.verdict === "FavorsBaseline",
    win = b > a,
    [W, L] = win ? [B, A] : [A, B];
  // Fouls are points handed to the other alliance, so they can undo a scoring lead.
  const fouls = get("alliance.awards_to_opponent"),
    [fa, fb] = [fouls?.baseline?.mean ?? 0, fouls?.variant?.mean ?? 0],
    undone = decided && (win ? b - a <= fb - fa : a - b <= fa - fb);
  const title = undone
    ? `${W} scores more, but fouls cancel it out`
    : decided
      ? `${W} scores more`
      : p.verdict === "NoDifference"
        ? "They score about the same"
        : "Too close to call";
  const ahead = win ? p.better : p.worse;
  const leadText = `${round(Math.max(a, b))} points a match against ${round(Math.min(a, b))}. ${W} scored more in ${ahead} of ${p.n} matches.`;
  const foul =
    undone || Math.max(fa, fb) >= 15
      ? `Fouls gave the other alliance ${round(fa)} points a match with ${A} and ${round(fb)} with ${B}.${undone ? ` That is more than ${W}'s scoring lead.` : ""}`
      : null;

  const stats: StatRow[] = [],
    side = (m: MetricSummary | undefined): StatRow["better"] => (m?.paired?.verdict === "FavorsVariant" ? "b" : m?.paired?.verdict === "FavorsBaseline" ? "a" : null);
  const add = (k: string, label: string, show: (v: number) => string = round) => {
    const m = get(k);
    if (m?.baseline && m.variant) stats.push({ label, a: show(m.baseline.mean), b: show(m.variant.mean), better: side(m) });
  };
  const mean = (k: string): [number, number] => [get(k)?.baseline?.mean ?? 0, get(k)?.variant?.mean ?? 0];
  const [shots, scored, pieces, climbs] = ["focus.releases", "focus.credited_entries", "focus.pickups", "focus.climbs"].map(mean);
  const rate = [0, 1].map((i) => (shots[i] > 0 ? scored[i] / shots[i] : null));
  add(key, key === "alliance.score" ? "Alliance score" : "Points scored");
  add("alliance.awards_to_opponent", "Points given away in fouls");
  add("focus.pickups", "Pieces collected");
  if (rate[0] !== null && rate[1] !== null) stats.push({ label: "Shots that scored", a: percent(rate[0]), b: percent(rate[1]), better: null });
  add("focus.first_credit_s", "First score", (v) => v.toFixed(1) + " s");
  if (r.spec.baseline.season.robots.some((x) => x.side !== r.spec.baseline.season.robots[r.spec.slot]?.side)) {
    const of = (t: { wins: number }) => `${t.wins} of ${r.summary.pairs}`;
    stats.push({ label: "Matches won", a: of(r.summary.baseline_results), b: of(r.summary.variant_results), better: null });
    add("alliance.ranking_points", "Ranking points", (v) => v.toFixed(1));
  }

  const why: string[] = [];
  if (decided && key === "focus.direct_points") {
    const [w, l] = win ? [1, 0] : [0, 1];
    const more = pieces[l] > 0 ? pieces[w] / pieces[l] - 1 : 0;
    if (more >= 0.05) why.push(`${W} collected ${percent(more)} more pieces (${round(pieces[w])} against ${round(pieces[l])}).`);
    else if (more <= -0.05) why.push(`${W} won with fewer pieces (${round(pieces[w])} against ${round(pieces[l])}).`);
    const [rw, rl] = [rate[w], rate[l]];
    if (rw !== null && rl !== null && Math.abs(rw - rl) >= 0.03)
      why.push(rw > rl ? `${W} made more of its shots (${percent(rw)} against ${percent(rl)}).` : `${W} missed more often (${percent(rw)} of shots scored against ${percent(rl)}), but made up for it in volume.`);
    if (climbs[w] - climbs[l] >= 0.1) why.push(`${W} climbed in ${percent(climbs[w])} of matches, ${L} in ${percent(climbs[l])}.`);
    if (!why.length) why.push("No single stat stands out. Open Build differences to see what changed.");
  }
  return { title, lead: leadText, foul, stats, why, means: [a, b] };
}

export function CompareSummary({ record: r, units }: { record: ExperimentRecord; units: UnitSystem }) {
  const s = summed(r, units),
    [A, B] = names(r, units),
    top = Math.max(...(s.means ?? [0]), 1),
    lead = r.summary.metrics.find((m) => m.key === leadKey(r.spec.kind)),
    matches = seedDifferences(r.trials, r.spec.slot, leadKey(r.spec.kind)),
    cov = coverage(r),
    partial = lead && cov.status !== "Complete" ? headline(lead, r.summary.verdict, cov).body[0] : null;
  return (
    <section className="compare-summary" data-testid="compare-summary">
      {partial && <p className="review">{partial}</p>}
      <div>
        <h3 className="winner">{s.title}</h3>
        <p className="lead">{s.lead}</p>
      </div>
      {s.means && (
        <div className="versus">
          {[A, B].map((name, i) => (
            <div key={i} className={s.means![i] === Math.max(...s.means!) ? "ahead" : undefined}>
              <b>{name}</b>
              <span className="big m">{round(s.means![i])}</span>
              <span className="track" aria-hidden="true">
                <i style={{ width: `${(Math.max(0, s.means![i]) / top) * 100}%` }} />
              </span>
              <small>points a match</small>
            </div>
          ))}
        </div>
      )}
      {s.foul && <p className="review">{s.foul}</p>}
      <div className="compare-columns">
        <table className="key-stats">
          <thead>
            <tr>
              <th>Average per match</th>
              <th>{A}</th>
              <th>{B}</th>
            </tr>
          </thead>
          <tbody>
            {s.stats.map((x) => (
              <tr key={x.label}>
                <th>{x.label}</th>
                {(["a", "b"] as const).map((k) => (
                  <td key={k} className={"m" + (x.better === k ? " best" : "")}>
                    {x[k]}
                    {x.better === k && <span className="sr-only"> (better)</span>}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
        <div className="why">
          {s.why.length > 0 && (
            <>
              <h4>Why</h4>
              <ul>
                {s.why.map((w) => (
                  <li key={w}>{w}</li>
                ))}
              </ul>
            </>
          )}
          <p className="note">
            {r.summary.pairs < 30 ? `${r.summary.pairs} simulated matches each is a quick look. Run 30 before you decide anything.` : `${r.summary.pairs} simulated matches each.`} Highlighted
            stats differ by more than match-to-match luck explains.
          </p>
        </div>
      </div>
      {matches.length > 0 && lead && (
        <details className="section">
          <summary>Match by match</summary>
          <table className="key-stats">
            <thead>
              <tr>
                <th>Match</th>
                <th>{A}</th>
                <th>{B}</th>
                <th>Scored more</th>
              </tr>
            </thead>
            <tbody>
              {matches.map((m) => (
                <tr key={m.seed}>
                  <th>{m.seed}</th>
                  <td className="m">{num(m.a)}</td>
                  <td className="m">{num(m.b)}</td>
                  <td>{m.d === 0 ? "Even" : `${m.d > 0 ? B : A} by ${num(Math.abs(m.d))}`}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </details>
      )}
    </section>
  );
}
