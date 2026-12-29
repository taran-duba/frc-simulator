// The execution range of one or two designs: what each scores as designed and with each driver
// preset, and whether the better one stays better. Every mean, interval, verdict and the order
// itself is read from the record the engine wrote (src/experiment/range.rs).
import { MIN_DIRECTION, levelName, num, type RangeLevel, type RangeRecord } from "./experiments";
import { Bars, Tip, Versus } from "./ui";

const round = (v: number) => num(Math.round(v));
/** The design ahead at a level, when the engine found a clear difference there. */
const ahead = (l: RangeLevel): 0 | 1 | null => (l.paired?.verdict === "FavorsBaseline" ? 0 : l.paired?.verdict === "FavorsVariant" ? 1 : null);

/** The headline and what to make of it, from the engine's order. */
export function rangeHeadline(r: RangeRecord): { title: string; meaning: string | null } {
  const clear = r.levels.filter((l) => ahead(l) !== null),
    winner = clear.length ? r.robot[ahead(clear[0])!] : null,
    n = r.seeds.length;
  switch (r.order) {
    case "Single":
      return { title: `${r.robot[0]} scores ${round(r.range[0].designed)} points a match as designed`, meaning: null };
    case "Holds":
      return { title: `${winner} scores more at every level`, meaning: "The driver changes how many points each robot scores, but not which one scores more." };
    case "HoldsWhereClear":
      return {
        title: `${winner} scores more where there is a clear difference`,
        meaning: `That is at ${clear.length} of the ${r.levels.length} levels. At the others the difference is too small to tell from luck.`,
      };
    case "DependsOnExecution":
      return { title: "Which robot scores more depends on the driver", meaning: "Different robots are ahead at different levels, so these matches do not say which design is better." };
    default:
      return n < MIN_DIRECTION
        ? { title: "Too few matches to say which robot scores more", meaning: `It takes at least ${MIN_DIRECTION} matches at each level.` }
        : { title: "No clear difference at any level", meaning: "The difference between the robots is too small to tell from luck. That does not show they are equally good." };
  }
}

function Interval({ ci }: { ci: [number, number] | null }) {
  return <td className="m">{ci ? `${round(ci[0])} to ${round(ci[1])}` : "needs 2 matches"}</td>;
}

export function RangeResult({ record: r, name }: { record: RangeRecord; name: string }) {
  const { title, meaning } = rangeHeadline(r),
    [A, B] = r.robot,
    two = r.spec.variant !== null,
    n = r.seeds.length,
    called = (label: string) => {
      const l = r.levels.find((x) => x.level.label === label);
      return l ? levelName(l.level).toLowerCase() : label;
    };
  return (
    <article className="result" data-testid="result" data-order={r.order}>
      <h3>{name}</h3>
      {r.spec.question && <p className="question">{r.spec.question}</p>}
      <section className="compare-summary">
        {r.status !== "Complete" && (
          <p className="review">
            Stopped early: these numbers cover {n} of the {r.spec.seeds.length} matches you asked for at each level.
          </p>
        )}
        <div>
          <h3 className="winner">{title}</h3>
          {r.range.map((s) => (
            <p className="lead" key={s.design}>
              {two && `${s.design} scores ${round(s.designed)} points a match as designed. `}
              {round(s.low) === round(s.high)
                ? "It scores about the same at every level."
                : `Across the levels it goes from ${round(s.low)} (${called(s.low_level)}) to ${round(s.high)} (${called(s.high_level)}).`}
            </p>
          ))}
          {meaning && <p className="lead">{meaning}</p>}
        </div>
        <div className="range-chart">
          {two ? (
            <>
              <p className="range-names" aria-hidden="true">
                <b className="side-a">{A}</b>
                <b className="side-b">{B}</b>
              </p>
              <Versus title={`Average points a match, ${A} in blue and ${B} in red`} rows={r.levels.map((l) => ({ label: levelName(l.level), blue: Math.round(l.baseline.stats.mean), red: Math.round(l.variant!.stats.mean) }))} />
            </>
          ) : (
            <Bars
              title={`Average points a match for ${A}`}
              unit="points"
              rows={r.levels.map((l) => ({ label: levelName(l.level), value: l.baseline.stats.mean, shown: round(l.baseline.stats.mean), tone: l.level.driver ? "muted" : "ink" }))}
            />
          )}
        </div>
        <p className="note">
          “As designed” means every mechanism works every time, unless the robot has reliability settings of its own. The three driver levels are estimates, not measured from real drivers, so read the range as how much the driver matters, not as the points your robot will score.
        </p>
        <div className="range-scroll">
          <table className="key-stats range-levels">
            <thead>
              <tr>
                <th>Average points a match</th>
                <th className={two ? "side-a" : undefined}>{A}</th>
                <th>
                  95% interval{" "}
                  <Tip label="What the interval means">How sure the average is, given how much the matches differed from each other. More matches make it narrower. It says nothing about real matches.</Tip>
                </th>
                {two && (
                  <>
                    <th className="side-b">{B}</th>
                    <th>95% interval</th>
                    <th>Scores more</th>
                  </>
                )}
              </tr>
            </thead>
            <tbody>
              {r.levels.map((l) => {
                const who = ahead(l);
                return (
                  <tr key={l.level.id} data-level={l.level.id}>
                    <th>{levelName(l.level)}</th>
                    <td className="m">{round(l.baseline.stats.mean)}</td>
                    <Interval ci={l.baseline.ci95} />
                    {l.variant && (
                      <>
                        <td className="m">{round(l.variant.stats.mean)}</td>
                        <Interval ci={l.variant.ci95} />
                        <td className={who === null ? undefined : who ? "side-b" : "side-a"}>{who === null ? "No clear difference" : `${r.robot[who]} by ${round(Math.abs(l.paired!.mean))}`}</td>
                      </>
                    )}
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
        <p className="note">
          Only points {two ? "each robot" : "this robot"} scored itself, averaged over {n} simulated {n === 1 ? "match" : "matches"} at each level, the same ones every time.{" "}
          {n < 30 && `${n} is a quick look. Run 30 before you decide anything.`}
        </p>
      </section>
      <details className="section">
        <summary>What each level is</summary>
        <dl className="range-basis">
          {r.levels.map((l) => (
            <div key={l.level.id}>
              <dt>{levelName(l.level)}</dt>
              <dd>{l.level.basis}</dd>
            </div>
          ))}
        </dl>
      </details>
      <details className="section">
        <summary>Match by match</summary>
        <div className="range-scroll">
          <table className="key-stats">
            <thead>
              <tr>
                <th>Match</th>
                {r.levels.map((l) => (
                  <th key={l.level.id} colSpan={two ? 2 : 1}>
                    {levelName(l.level)}
                  </th>
                ))}
              </tr>
              {two && (
                <tr>
                  <th />
                  {r.levels.map((l) => [
                    <th key={l.level.id + "a"} className="side-a">
                      {A}
                    </th>,
                    <th key={l.level.id + "b"} className="side-b">
                      {B}
                    </th>,
                  ])}
                </tr>
              )}
            </thead>
            <tbody>
              {r.seeds.map((seed, i) => (
                <tr key={seed}>
                  <th>{seed}</th>
                  {r.levels.flatMap((l) =>
                    [l.baseline, l.variant].map(
                      (p, k) =>
                        p && (
                          <td key={l.level.id + k} className="m">
                            {num(p.values[i])}
                          </td>
                        ),
                    ),
                  )}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </details>
      <details className="section">
        <summary>Model limitations (from the record)</summary>
        <p className="facts m">
          {r.spec.baseline.robots.length === 1 ? "Alone on the field" : `${r.spec.baseline.robots.length} robots on the field`} · {n} of {r.spec.seeds.length} seeds at {r.levels.length} levels · engine {r.engine.version}
          {r.created ? ` · run ${r.created}` : ""}
        </p>
        <ul className="limits">
          {r.limitations.map((l) => (
            <li key={l}>{l}</li>
          ))}
        </ul>
      </details>
    </article>
  );
}
