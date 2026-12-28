// The top of Home for a new team: four steps to a first answer, then the question they saved.
import { useState } from "react";
import { MAX_QUESTION } from "./experiments";
import { STEPS, dayOf, finished, lastLine, ownQuestion, suggestions, teamText, usageLine, usageRows, usageText, type Next, type Setup, type Start as State, type Step } from "./start";
import { Icon, Modal } from "./ui";

type Question = Pick<Next, "label" | "at" | "setup">;

/** Copies text and says whether it worked. */
function Copy({ text, label, className }: { text: string; label: string; className?: string }) {
  const [said, say] = useState("");
  return (
    <button
      className={className}
      onClick={() =>
        void (navigator.clipboard?.writeText(text) ?? Promise.reject()).then(
          () => say("Copied"),
          () => say("Could not copy"),
        )
      }
    >
      <span aria-live="polite">{said || label}</span>
    </button>
  );
}

function Picker({ state, here, pick }: { state: State; here: Setup; pick: (q: Question) => void }) {
  const [own, setOwn] = useState("");
  return (
    <div className="start-picker" data-testid="start-picker">
      {suggestions(state.last, here).map((q) => (
        <button key={q.label} onClick={() => pick(q)}>
          {q.label}
        </button>
      ))}
      <form
        onSubmit={(e) => {
          e.preventDefault();
          if (own.trim()) pick(ownQuestion(own.trim(), here));
        }}
      >
        <input aria-label="Your own question" placeholder="Or write your own question" maxLength={MAX_QUESTION} value={own} onChange={(e) => setOwn(e.target.value)} />
        <button disabled={!own.trim()}>Save</button>
      </form>
    </div>
  );
}

export function Start({
  state,
  here,
  robot,
  locked,
  open,
  pick,
  resume,
  hide,
}: {
  state: State;
  /** The setup now open, for a question that does not follow from a result. */
  here: Setup;
  /** The robot a new driver gets, as the Drive button names it. */
  robot: string;
  locked: boolean;
  open: (step: Exclude<Step, "next">) => void;
  pick: (q: Question) => void;
  resume: () => void;
  hide: () => void;
}) {
  const [changing, change] = useState(false);
  if (state.hidden) return null;
  const choose = (q: Question) => {
    change(false);
    pick(q);
  };
  const close = (
    <button className="quiet" onClick={hide}>
      Hide
    </button>
  );
  if (finished(state)) {
    const { next, last } = state;
    return (
      <section className="start" data-testid="start-next" aria-labelledby="start-title">
        <div className="start-head">
          <h3 id="start-title">{!next ? "What do you want to test next?" : next.day === dayOf() ? "Saved for next time" : "Pick up where you left off"}</h3>
          {close}
        </div>
        {last && <p className="start-last">Last result: {lastLine(last)}</p>}
        {next && <p className="start-question">{next.label}</p>}
        {next && (
          <div className="action-row">
            <button className="primary" disabled={locked} onClick={resume}>
              Set it up
            </button>
            <Copy text={teamText(state)} label="Copy for team chat" />
            <button className="quiet" aria-expanded={changing} onClick={() => change(!changing)}>
              Change the question
            </button>
          </div>
        )}
        {(!next || changing) && <Picker state={state} here={here} pick={choose} />}
      </section>
    );
  }
  const count = STEPS.filter((x) => state.done[x]).length,
    current = STEPS.find((x) => !state.done[x]);
  const words: Record<Step, [string, string]> = {
    score: ["Score once", `Press Drive ${robot} now, grab a piece and put it in a goal.`],
    build: ["Make it your robot", `Start from a build and enter your team's numbers. Save as archetype, then Apply to ${robot}.`],
    compare: ["Test one change", "Would a faster intake score more? Play 5 matches each way and find out."],
    next: ["Pick your next question", "Choose what to test next time. It will be here when you open the app."],
  };
  return (
    <section className="start" data-testid="start" aria-labelledby="start-title">
      <div className="start-head">
        <h3 id="start-title">Get your first answer</h3>
        <span className="m">
          {count} of {STEPS.length} done
        </span>
        {close}
      </div>
      <ol className="start-steps">
        {STEPS.map((x, i) => {
          const done = !!state.done[x],
            [title, line] = words[x],
            text = (
              <>
                <span className="start-mark">{done ? <Icon name="check" size={14} /> : i + 1}</span>
                <span>
                  <b>
                    {title}
                    {done && <span className="sr-only"> (done)</span>}
                  </b>
                  <small>{line}</small>
                </span>
              </>
            );
          return (
            <li key={x} className={done ? "done" : undefined} aria-current={x === current ? "step" : undefined}>
              {x === "next" ? (
                <button className="start-step" data-testid="start-next-step" aria-expanded={changing || x === current} disabled={x === current} onClick={() => change(!changing)}>
                  {text}
                </button>
              ) : (
                <button className="start-step" data-testid={"start-" + x} disabled={locked && x !== "build"} onClick={() => open(x)}>
                  {text}
                </button>
              )}
              {x === "next" && (changing || x === current) && <Picker state={state} here={here} pick={choose} />}
            </li>
          );
        })}
      </ol>
    </section>
  );
}

/** Home's link to the local counts, with what they hold in full. */
export function UsageSummary({ state, forget }: { state: State; forget: () => void }) {
  const [open, show] = useState(false);
  return (
    <>
      <button className="quiet" data-testid="usage" onClick={() => show(true)}>
        Usage
      </button>
      <Modal
        open={open}
        close={() => show(false)}
        title="Usage on this laptop"
        icon="chart"
        testId="usage-sheet"
        footer={
          <>
            <button className="quiet" onClick={forget}>
              Clear counts
            </button>
            <span className="grow" />
            <Copy text={usageLine(state)} label="Copy as spreadsheet row" />
            <Copy text={usageText(state)} label="Copy summary" className="primary" />
          </>
        }
      >
        <p>These counts stay on this laptop. Nothing is sent. To share them, copy the summary and paste it to whoever asked.</p>
        <dl className="facts-list">
          {usageRows(state).map(([k, v]) => (
            <div key={k} style={{ display: "contents" }}>
              <dt>{k}</dt>
              <dd className="m">{v}</dd>
            </div>
          ))}
        </dl>
      </Modal>
    </>
  );
}
