// The Research page: what the agent that built this game found out, laid out as a whiteboard so it
// can be read in a minute. Everything on it is the agent's text, shown as plain text.
import type { Bench } from "./bench";
import { Source } from "./Pickers";
import type { Idea, Season } from "./types";
import "./research.css";

const host = (url: string) => {
  try {
    return new URL(url).hostname.replace(/^www\./, "");
  } catch {
    return url;
  }
};

/** Ideas grouped by the action they serve, in the order each action first appears. */
export function lanes(ideas: Idea[]): [action: string, ideas: Idea[]][] {
  const by = new Map<string, Idea[]>();
  for (const i of ideas) by.set(i.action, [...(by.get(i.action) ?? []), i]);
  return [...by];
}

function Card({ idea, bench, tryIt }: { idea: Idea; bench?: Bench; tryIt: (b: Bench) => void }) {
  return (
    <article className={"r-note " + (idea.kept ? "kept" : "dropped")}>
      <span className="r-mark">{idea.kept ? "Keep" : "Dropped"}</span>
      <h4>{idea.title}</h4>
      <p>{idea.what}</p>
      {idea.numbers && <p className="r-numbers">{idea.numbers}</p>}
      <p className="r-why">
        <b>{idea.kept ? "Why keep it" : "Why drop it"}</b> {idea.why}
      </p>
      <p className="origin">{idea.earlier ? `Borrowed from ${idea.earlier}` : "Worked out from this game's manual"}</p>
      {idea.sources.length > 0 && (
        <ul className="r-sources" aria-label="Sources">
          {idea.sources.map((s) => (
            <li key={s.url} title={s.took}>
              <Source url={s.url}>{host(s.url)}</Source>
              <span>{s.took}</span>
            </li>
          ))}
        </ul>
      )}
      {bench && (
        <button className="r-try" onClick={() => tryIt(bench)}>
          Try it on the bench
        </button>
      )}
    </article>
  );
}

export function Research({ season, tryIt }: { season: Season; tryIt: (b: Bench) => void }) {
  const r = season.research;
  if (!r)
    return (
      <section className="research">
        <div className="empty">
          <h2>No research for this game</h2>
          <p>A game made with the season kit's agent prompt carries what the agent found out: what the game pays, the strategies it weighed and the mechanisms it kept or dropped.</p>
        </div>
      </section>
    );
  const top = Math.max(1, ...r.rewards.map((x) => x.points)),
    benches = season.bench_examples ?? [];
  return (
    <section className="research">
      <header>
        <h2>{season.id}</h2>
        <p className="lead">{r.summary}</p>
        <p className="caveat">Written by the agent that built this game, from its manual and public pages. Fieldlab has not checked it.</p>
      </header>
      <div className="top-row">
        {r.rewards.length > 0 && (
          <div className="pays">
            <h3>What the game pays</h3>
            <ul>
              {[...r.rewards]
                .sort((a, b) => b.points - a.points)
                .map((x) => (
                  <li key={x.action} title={x.note}>
                    <span>{x.action}</span>
                    <i style={{ width: `${(x.points / top) * 100}%` }} aria-hidden="true" />
                    <b>{x.points}</b>
                  </li>
                ))}
            </ul>
          </div>
        )}
        {r.strategies.length > 0 && (
          <div className="plans">
            <h3>Strategies weighed</h3>
            <ul>
              {r.strategies.map((x) => (
                <li key={x.name} className={x.chosen ? "chosen" : undefined}>
                  <b>{x.name}</b>
                  {x.chosen && <span className="r-mark">Built for</span>}
                  <p>{x.note}</p>
                </li>
              ))}
            </ul>
          </div>
        )}
      </div>
      <div className="board">
        {lanes(r.ideas).map(([action, ideas]) => {
          const kept = ideas.filter((i) => i.kept),
            dropped = ideas.filter((i) => !i.kept),
            card = (i: Idea) => <Card key={i.title} idea={i} bench={benches.find((b) => b.name === i.bench)} tryIt={tryIt} />;
          return (
            <section className="lane" key={action} aria-label={action}>
              <h3>
                {action}
                <span>{kept.length} kept</span>
              </h3>
              {kept.map(card)}
              {dropped.length > 0 && (
                <details>
                  <summary>{dropped.length} dropped</summary>
                  {dropped.map(card)}
                </details>
              )}
            </section>
          );
        })}
      </div>
    </section>
  );
}
