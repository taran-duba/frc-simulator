import type { Frame, Project, Entry } from "./types";
import { metrics } from "./metrics";
export const progressKey = "fieldlab-lesson-v1";
export function Lesson({
  step,
  advance,
  p,
  f,
  events,
  compared,
  match,
  exit,
  page,
  reset,
}: {
  step: number;
  advance: (n: number) => void;
  p: Project;
  f: Frame["snap"];
  events: Entry[];
  compared: boolean;
  match: () => void;
  exit: () => void;
  page: string;
  reset: boolean;
}) {
  const s = p.season,
    i = p.human ?? 0,
    r = s.robots[i],
    b = f.robots[i],
    m = metrics(events, i, r.side, f.tick);
  const lessons: [string, string, boolean][] = [
    [
      "Check your field",
      s.id +
        " / " +
        s.revision +
        " is a temporary copy. Draft rules need human review. Find the driver below and choose Drive " +
        r.id +
        " now to start sandbox.",
      p.sandbox && f.tick > 0 && p.human !== null,
    ],
    [
      "Move",
      "Use the movement keys below the field. Travel at least 30 cm.",
      Math.hypot(b.pose.pos[0] - r.start[0], b.pose.pos[1] - r.start[1]) >= 0.3,
    ],
    [
      "Turn",
      "Use the turn keys to rotate 15° from your start, then face the piece.",
      Math.abs(Math.sin((b.pose.heading - r.start[2]) / 2)) > 0.13,
    ],
    [
      "Collect",
      "Hold intake while approaching a loose piece. Watch the held count. Skip if intake is unavailable.",
      m.Pickups > 0,
    ],
    [
      "Release",
      r.equipment?.shooter === false
        ? "Place a held piece at a compatible station or skip."
        : "Line up with a goal and shoot. Check the release count below.",
      m.Releases + m.Placements > 0,
    ],
    [
      "Check credit",
      "Watch for a direct score while your side is active. A release can miss. Try again or skip.",
      m["Direct points"] > 0,
    ],
    [
      "Reset",
      "Pause, then Reset to restore starting positions and inventory.",
      reset && f.tick === 0,
    ],
    [
      "Change one setting",
      "Open Compare. Compare a different capacity or speed. Top speed limits travel, acceleration controls how quickly you get there. Capacity limits held pieces. Equal points can mean neither run filled up.",
      compared,
    ],
    [
      "Build a route",
      "Open Build robot, then Auto path. Click near your start, set a heading and action, then apply the route. Obstacles can stall it. This is simulation only.",
      s.robots.some((r) => r.route.length > 0),
    ],
    [
      "Run the clock",
      "Run the timed bots below. Routes run first in Auto. Scorers collect, defenders interfere and hybrids can do both. Check active sides before judging points.",
      !p.sandbox && f.done,
    ],
    [
      "Review results",
      "Open Drive, then Results. Compare direct points with alliance totals and check for missed actions. Try another seed before relying on a difference.",
      page === "Results" && f.done,
    ],
  ];
  const [title, text, ready] = lessons[step] ?? [
    "Next exercise",
    "Return to your project and repeat the comparison with its applied setup. Review limitations under the project button, then Seasons.",
    true,
  ];
  return (
    <div className="lesson" data-testid="lesson">
      <strong>
        {step < lessons.length ? step + 1 + " / " + lessons.length + " · " : ""}
        {title}
      </strong>
      <p>{text}</p>
      <p>
        {r.id} · {b.inventory.length} held · {m.Releases} releases ·{" "}
        {m["Direct points"]} direct points
      </p>
      {step === 9 && <button onClick={match}>Run timed bots</button>}
      {step < lessons.length && (
        <>
          <button
            className="primary"
            disabled={!ready}
            onClick={() => advance(step + 1)}
          >
            Next
          </button>
          <button onClick={() => advance(step + 1)}>Skip step</button>
        </>
      )}
      <button onClick={exit}>Return to project</button>
    </div>
  );
}
