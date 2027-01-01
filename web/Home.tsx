// The home hub: six jobs as illustrated cards, the lesson as an optional extra, and the season
// in one line. Each drawing shows what the job looks like, so the card needs only a short title.
import { useState, type ReactNode } from "react";
import { Icon, Tip } from "./ui";

const line = { fill: "none", stroke: "currentColor", strokeWidth: 2, strokeLinecap: "round", strokeLinejoin: "round" } as const;
const scenes: Record<"drive" | "build" | "cad" | "bench" | "compare" | "match" | "learn", ReactNode> = {
  // A robot on the carpet with the path it is about to drive to the goal.
  drive: (
    <>
      <rect x="4" y="6" width="112" height="60" rx="3" fill="var(--carpet)" />
      <path d="M24 46C44 46 48 24 70 24S92 30 96 30" stroke="var(--hl)" strokeWidth="2" strokeDasharray="4 4" fill="none" />
      <rect x="14" y="38" width="16" height="16" rx="2" fill="var(--blue)" />
      <rect x="18" y="42" width="8" height="8" fill="var(--carpet)" />
      <circle cx="98" cy="30" r="9" fill="none" stroke="#8DB4F0" strokeWidth="2" />
    </>
  ),
  // A plan-view chassis with its four modules; red marks what moves.
  build: (
    <>
      <rect x="38" y="10" width="44" height="52" rx="4" {...line} />
      {[
        [46, 18],
        [74, 18],
        [46, 54],
        [74, 54],
      ].map(([x, y]) => (
        <g key={x + "-" + y}>
          <circle cx={x} cy={y} r="5" {...line} />
          <path d={`M${x - 3} ${y + 3}L${x + 3} ${y - 3}`} stroke="var(--red)" strokeWidth="2" strokeLinecap="round" />
        </g>
      ))}
      <rect x="50" y="30" width="20" height="12" rx="2" fill="var(--hl)" stroke="currentColor" strokeWidth="1.5" />
    </>
  ),
  // A robot in 3D, half drawn: the outline from the CAD and the solid it becomes.
  cad: (
    <>
      <path d="M60 8L92 24V48L60 64L28 48V24Z" {...line} />
      <path d="M60 40L92 24V48L60 64Z" fill="var(--hl)" stroke="currentColor" strokeWidth="2" strokeLinejoin="round" />
      <path d="M28 24L60 40V64M60 40L92 24" {...line} />
      <path d="M44 16L76 32" stroke="var(--red)" strokeWidth="2" strokeDasharray="4 4" strokeLinecap="round" />
    </>
  ),
  // A piece squeezed flat between two rollers.
  bench: (
    <>
      <path d="M12 36H34M28 30L34 36L28 42" {...line} />
      <ellipse cx="66" cy="36" rx="18" ry="11" fill="var(--hl)" stroke="currentColor" strokeWidth="2" />
      <circle cx="66" cy="16" r="9" {...line} />
      <circle cx="66" cy="56" r="9" {...line} />
      <circle cx="66" cy="16" r="2.5" fill="var(--red)" />
      <circle cx="66" cy="56" r="2.5" fill="var(--red)" />
      <path d="M100 14V58" stroke="currentColor" strokeWidth="2" strokeDasharray="3 5" strokeLinecap="round" />
    </>
  ),
  // A and B as two bars with the change between them highlighted.
  compare: (
    <>
      <path d="M14 62H106" {...line} />
      <rect x="30" y="30" width="22" height="32" fill="var(--edge)" />
      <rect x="68" y="14" width="22" height="48" fill="currentColor" />
      <rect x="68" y="14" width="22" height="16" fill="var(--hl)" />
      <text x="41" y="24" textAnchor="middle" fontSize="11" fontWeight="700" fill="currentColor">A</text>
      <text x="79" y="9" textAnchor="middle" fontSize="11" fontWeight="700" fill="currentColor">B</text>
    </>
  ),
  // The scoreboard: blue, the clock, red.
  match: (
    <>
      <rect x="6" y="20" width="40" height="30" rx="3" fill="var(--blue)" />
      <rect x="46" y="20" width="28" height="30" fill="currentColor" />
      <rect x="74" y="20" width="40" height="30" rx="3" fill="var(--red)" />
      <text x="26" y="40" textAnchor="middle" fontSize="14" fontWeight="800" fill="var(--on-ink)">
        42
      </text>
      <text x="94" y="40" textAnchor="middle" fontSize="14" fontWeight="800" fill="var(--on-ink)">
        38
      </text>
      <path d="M60 28v7l4 3" stroke="var(--on-ink)" strokeWidth="2" fill="none" strokeLinecap="round" />
    </>
  ),
  // Numbered steps climbing to a flag.
  learn: (
    <>
      <path d="M14 58h22V44h22V30h22V16h26" stroke="var(--on-ink)" strokeWidth="2" fill="none" strokeLinejoin="round" />
      <path d="M100 16V4l10 4-10 4" fill="var(--hl)" stroke="var(--hl)" strokeWidth="1.5" strokeLinejoin="round" />
      {[
        [25, 54, "1"],
        [47, 40, "2"],
        [69, 26, "3"],
      ].map(([x, y, n]) => (
        <text key={n} x={x} y={y} textAnchor="middle" fontSize="10" fontWeight="700" fill="var(--on-ink)">
          {n}
        </text>
      ))}
    </>
  ),
};
function Card({ scene, title, line: sub, onClick, disabled, primary, testId }: { scene: keyof typeof scenes; title: string; line: string; onClick: () => void; disabled?: boolean; primary?: boolean; testId?: string }) {
  return (
    <button className={"hub-card" + (primary ? " primary" : "")} disabled={disabled} onClick={onClick} data-testid={testId}>
      <svg viewBox="0 0 120 72" aria-hidden="true" className="hub-art">
        {scenes[scene]}
      </svg>
      <b>{title}</b>
      <span>{sub}</span>
      <Icon name="arrow" className="hub-go" />
    </button>
  );
}
export function Home({
  game,
  manual,
  cad,
  bots,
  locked,
  lesson,
  progress,
  imported,
  go,
  learn,
  match,
  top,
  foot,
}: {
  /** The open game's readable name. */
  game: string;
  manual: string;
  cad: string;
  bots: number;
  locked: boolean;
  lesson: boolean;
  progress: number;
  imported: boolean;
  go: (page: string) => void;
  learn: (current?: boolean, restart?: boolean) => void;
  match: () => void;
  /** The first steps or the saved question, above the jobs. */
  top?: ReactNode;
  /** Extra links beside Games and saves. */
  foot?: ReactNode;
}) {
  // Which field the lesson runs on, when a real game is open; the practice field otherwise.
  const [onGame, setOnGame] = useState(false);
  return (
    <div className="hub">
      <div>
        <h2>What do you want to do?</h2>
        <p className="lead">Runs on this laptop. Only Onshape needs the internet.</p>
      </div>
      {top}
      <div className="hub-grid">
        <Card scene="drive" title="Drive a robot" line="Take the sticks in practice" disabled={locked} onClick={() => go("Simulator")} testId="hub-drive" />
        <Card scene="build" title="Build a robot" line="Pick parts, tune numbers" onClick={() => go("Robots")} testId="hub-build" />
        <Card scene="cad" title="Bring in your CAD" line="Onshape, SolidWorks or STEP" onClick={() => go("Cad")} testId="hub-cad" />
        <Card scene="bench" title="Test a mechanism" line="Watch pieces squash through it" onClick={() => go("Prototype")} testId="hub-prototype" />
        <Card scene="compare" title="Compare one change" line="Does it score more?" onClick={() => go("Test")} testId="hub-compare" />
        <Card scene="match" title="Run a full match" line={bots === 1 ? "1 bot, full clock" : `${bots} bots, full clock`} disabled={locked} onClick={match} testId="hub-match" />
      </div>
      {!lesson && (
        <div className="hub-learn">
          <Card scene="learn" primary title={progress ? "Resume the lesson" : "Learn the simulator"} line="Short guided steps. What you have open stays as it is." disabled={locked} onClick={() => learn(onGame)} testId="hub-learn" />
          {(progress > 0 || imported) && (
            <div className="learn-options">
              {imported && (
                <div className="learn-field">
                  <span>Lesson field</span>
                  <div className="segmented" role="group" aria-label="Lesson field">
                    <button aria-pressed={!onGame} className={!onGame ? "on" : ""} disabled={locked} onClick={() => setOnGame(false)}>
                      Practice field
                    </button>
                    <button aria-pressed={onGame} className={onGame ? "on" : ""} disabled={locked} onClick={() => setOnGame(true)}>
                      {game} <small>real game</small>
                    </button>
                  </div>
                </div>
              )}
              <span className="grow" />
              {progress > 0 && (
                <button className="quiet" disabled={locked} onClick={() => learn(onGame, true)}>
                  Restart from step one
                </button>
              )}
            </div>
          )}
        </div>
      )}
      <div className="hub-season">
        <Icon name="flag" />
        <span>
          <b>{game}</b> · {manual}
          {imported ? ` · CAD ${cad}` : ""}
        </span>
        <Tip label="About games">
          A game is the field, its pieces and its rules. Your robots, auto paths and setup are saved per game. Switch games or open a save in the Library.
        </Tip>
        <span className="grow" />
        {foot}
        <button className="quiet" onClick={() => go("Overview")}>
          Games and saves
        </button>
      </div>
    </div>
  );
}
