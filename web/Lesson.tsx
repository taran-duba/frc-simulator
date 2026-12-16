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
        " is a temporary copy. Draft rules need human review. Pick the driver under Setup and choose Drive " +
        r.id +
        " now to start sandbox.",
      p.sandbox && f.tick > 0 && p.human !== null,
    ],
    [
      "Move",
      "Use the movement keys shown under the field. Travel at least 30 cm.",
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
      "Open Compare. Change one setting, such as capacity or speed, keep everything else and replay. Top speed limits travel, acceleration controls how quickly you get there, capacity limits held pieces. This practice replay is one seed: one simulated match per setting, so a difference here can be luck.",
      compared,
    ],
    [
      "Build a route",
      "Open Build, then Auto path. Click near your start, set a heading and action, then apply the route. Obstacles can stall it. This is simulation only.",
      s.robots.some((r) => r.route.length > 0),
    ],
    [
      "Run the clock",
      "Run the timed bots below. Routes run first in Auto. Scorers collect, defenders interfere and hybrids can do both. Check active sides before judging points.",
      !p.sandbox && f.done,
    ],
    [
      "Review results",
      "Open Drive, then the Results tab. Compare direct points with alliance totals and check for missed actions. Try another seed before relying on a difference.",
      page === "Results" && f.done,
    ],
    [
      "Run several seeds",
      "In your own project, Compare runs the same change on 5, 10 or 30 seeds. Each seed is a different simulated match, and A and B play the same seeds, so every seed gives one paired difference. 5 seeds is a quick look; a direction from 5 or 10 is provisional.",
      true,
    ],
    [
      "Read the interval",
      "A result gives B minus A on average with a 95% interval. With at least 5 seeds, if the whole interval is on one side of zero, the result favors A or B. If it includes zero, the answer is inconclusive: these seeds cannot tell A and B apart. That is a valid answer, not a failure: the difference is smaller than the noise. Run 30 seeds or test a bigger change.",
      true,
    ],
    [
      "Change one thing",
      "A robot archetype or alliance comparison changes many settings at once. It can tell you which configuration did better in the model, not which change caused it. To find the cause, change one setting and keep the rest.",
      true,
    ],
    [
      "Simulated, not real",
      "Counts of simulated wins and every rate are outcomes of this model with these inputs, not the probability that a real robot wins a match. Read the limitations listed with each result before you decide anything.",
      true,
    ],
  ];
  const [title, text, ready] = lessons[step] ?? [
    "Next exercise",
    "Return to your project and open Compare. Write your question, change one setting, run 10 seeds and read the headline interval before the table. Review season limitations under Project, then Edit season.",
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
