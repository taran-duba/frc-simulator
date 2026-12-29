// Advice about a game: things its data can still get wrong although it loads. The Rust side finds
// it (src/advice.rs, the same list `validate-season` prints); this only groups and shows it.
import { useEffect, useState } from "react";
import type { Advice, Validation } from "./types";

/** What each code is about, in plain words. What changes how a match plays comes first. */
const TITLES: [code: string, title: string][] = [
  ["A_REQUIRED", "A rule the game needs is not simulated"],
  ["A_AVOID", "Bots are not told to stay out of a foul zone"],
  ["D_FOUL", "Bots keep taking the same foul"],
  ["D_UNUSED", "Bots never use part of the field"],
  ["A_REACH", "No robot can reach a scoring spot"],
  ["A_ROOF", "Pieces come to rest before they score"],
  ["A_PIECE", "No robot picks up one kind of piece"],
  ["A_ARM", "No robot can try the climb"],
  ["A_BOT", "A robot stands still when nobody drives it"],
  ["A_ENGINE_RULES", "The game plays with the first engine rules"],
  ["A_DRIVER_RULES", "A driver profile uses the first driver rules"],
  ["A_LEAD", "A robot shoots perfectly while it moves"],
  ["A_SOFT", "Soft pieces are only half set up"],
  ["A_LIMITS", "Robots have no size or weight limits"],
  ["A_START", "Robots may start anywhere"],
  ["A_COVERAGE", "A scoring rule is missing from the review list"],
  ["A_LABEL", "Some places have no name"],
  ["A_COLOR", "A piece has no color"],
];

export type AdviceGroup = { code: string; title: string; items: Advice[] };
/** One group per code, in the order above. A code this version does not know comes first. */
export function adviceGroups(items: Advice[]): AdviceGroup[] {
  const known = new Map(TITLES),
    rank = (code: string) => TITLES.findIndex(([c]) => c === code);
  return [...new Set(items.map((a) => a.code))]
    .sort((a, b) => rank(a) - rank(b))
    .map((code) => ({ code, title: known.get(code) ?? `Other advice (${code})`, items: items.filter((a) => a.code === code) }));
}

/** The groups themselves: the engine's sentence for one, a folded list for several. */
export function AdviceGroups({ items }: { items: Advice[] }) {
  return (
    <ul className="advice-groups">
      {adviceGroups(items).map((g) => (
        <li key={g.code}>
          <b>{g.title}</b>
          {g.items.length === 1 ? (
            <p>{g.items[0].text}</p>
          ) : (
            <details>
              <summary>{g.items.length} places</summary>
              <ul>
                {g.items.map((a) => (
                  <li key={a.path + a.text}>{a.text}</li>
                ))}
              </ul>
            </details>
          )}
        </li>
      ))}
    </ul>
  );
}

export function AdviceList({ items }: { items: Advice[] }) {
  if (!items.length) return <p className="note">No advice: nothing in this game's data looks unfinished. That does not mean the rules match the manual.</p>;
  return (
    <details className="advice" data-testid="advice">
      <summary>
        {items.length} {items.length === 1 ? "thing" : "things"} to check
      </summary>
      <p className="note">The game still plays. Each of these can make bots or scores behave in a way the real game would not. If somebody else made this game, send them this list.</p>
      <AdviceGroups items={items} />
    </details>
  );
}

/** What is known so far about a game's advice. */
export type AdviceState = "loading" | { failed: string } | Pick<Validation, "valid" | "error" | "advice">;
export function GameAdvice({ state }: { state: AdviceState }) {
  if (state === "loading") return <p className="note">Checking this game…</p>;
  if ("failed" in state) return <p className="review">This game could not be read for advice: {state.failed}</p>;
  if (!state.valid) return <p className="review">This game does not pass its checks, so there is no advice yet: {state.error}</p>;
  return state.advice ? <AdviceList items={state.advice} /> : null;
}

/** Advice for an installed game that is not open: read when the game is picked. */
export function InstalledAdvice({ name, call }: { name: string; call: (op: string, data: unknown) => Promise<unknown> }) {
  const [state, set] = useState<AdviceState>("loading");
  useEffect(() => {
    let current = true;
    set("loading");
    call("season_advice", name).then(
      (v) => current && set(v as Validation),
      (e) => current && set({ failed: String(e instanceof Error ? e.message : e) }),
    );
    return () => {
      current = false;
    };
  }, [name]);
  return <GameAdvice state={state} />;
}
