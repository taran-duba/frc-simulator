import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Glyph } from "./Glyph";
import { fittable, parts, partById, type Part, type System } from "./library";
import { MechanismSearch } from "./MechanismSearch";
import { archetypes, deleteArchetype, driveEstimate, motorDrivetrain, presets, type Archetype, type Fitted, type Preset } from "./robots";
import { intakeRate, shotRate } from "./parameters";
import { num, show, type UnitSystem } from "./units";

/** Source links open in the default browser; where the shell can't, the link is copied instead. */
export function Source({ url, children }: { url: string; children: React.ReactNode }) {
  const [copied, setCopied] = useState(false);
  return (
    <a
      href={url}
      title={"Open " + url}
      onClick={(e) => {
        e.preventDefault();
        invoke("open_url", { url }).catch(
          () => void navigator.clipboard?.writeText(url).then(() => setCopied(true)),
        );
      }}
    >
      {children}
      {copied && <span className="copied"> · link copied</span>}
    </a>
  );
}
const nouns: Record<System, string> = {
  drive: "drivetrain",
  intake: "intake",
  storage: "storage",
  shooter: "shooter",
  arm: "arm or lift",
  endgame: "endgame",
};
/** The two or three numbers that tell parts in one system apart. */
export function keyNumbers(p: Part, u: UnitSystem) {
  if (!fittable(p)) return "reference only";
  const s = p.set;
  switch (p.system) {
    case "drive":
      return `${show(s.speed!, "speed", u)} · ${s.drive === "Swerve" ? "holonomic" : "tank"} · μ ${num(s.grip!)}`;
    case "intake":
      return s.intake === false
        ? "no pickup"
        : `${s.intake_width ? show(s.intake_width, "length", u) : "full width"} · ${s.intake_height ? "station" : s.intake_edge!.toLowerCase()} · ${num(intakeRate(s.pickup_ticks!, s.pickup_batch ?? 1))}/s intake`;
    case "storage":
      return `${s.capacity} ${s.capacity === 1 ? "piece" : "pieces"} · ${show(s.transfer_ticks!, "time", u)} handoff`;
    case "shooter":
      return s.shooter === false
        ? "no shooter"
        : `${show(shotRate(s.fire_ticks!, s.lanes ?? 1), "rate", u)} · ${show(s.rps! * Math.PI * s.wheel_d! * s.transfer!, "speed", u)} exit`;
    case "arm":
      return s.arm === false ? "no arm" : `${show(s.arm_reach!, "length", u)} reach · ${show(s.arm_ticks!, "time", u)} travel`;
    case "endgame":
      return s.climb === false ? "no climb" : `${show(s.lift!, "length", u)} lift`;
  }
}
const levelLabel = { family: "Family", variant: "Variant", product: "Product", "season-specific": "Built for one game" } as const;
const statusText = {
  active: "Still built",
  declining: "Used less each year",
  obsolete: "Its game element is gone",
  restricted: "Restricted by the rules",
  illegal: "Illegal under the rules",
  discontinued: "No longer sold",
} as const;
function Detail({ p }: { p: Part }) {
  const cite = (n?: number) => {
    const src = p.sources?.find((s) => s.id === n);
    return src ? (
      <Source url={src.url}>[{n}]</Source>
    ) : null;
  };
  const parent = p.parentId ? partById(p.parentId) : undefined;
  const related = (p.relatedIds ?? []).map(partById).filter((x): x is Part => !!x);
  return (
    <div className="detail">
      {(p.status || p.level) && (
        <p className="aka">
          {[p.level && levelLabel[p.level], parent && "part of " + parent.name, p.status && statusText[p.status]].filter(Boolean).join(" · ")}
          {p.statusNote && <> · {p.statusNote}</>}
        </p>
      )}
      {!!p.ruleRefs?.length && (
        <p className="review">
          Rules:{" "}
          {p.ruleRefs.map((r, i) => (
            <span key={i}>
              {i ? "; " : ""}
              {r.season} {r.rule} {cite(r.source)}
            </span>
          ))}
        </p>
      )}
      <p>{p.detail ?? p.summary}</p>
      {!!p.howItWorks?.length && (
        <ol className="how" aria-label="How it works">
          {p.howItWorks.map((x) => (
            <li key={x}>{x}</li>
          ))}
        </ol>
      )}
      <div className="procon">
        <ul aria-label="Strengths">
          {p.pros.map((x) => (
            <li key={x}>{x}</li>
          ))}
        </ul>
        <ul aria-label="Weaknesses">
          {p.cons.map((x) => (
            <li key={x}>{x}</li>
          ))}
        </ul>
      </div>
      {!!p.specs?.length && (
        <table>
          <tbody>
            {p.specs.map((s) => (
              <tr key={s.label}>
                <th>{s.label}</th>
                <td className="m">
                  {s.value} {cite(s.source)}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {!!p.examples?.length && (
        <p>
          Seen on{" "}
          {p.examples.map((e, i) => (
            <span key={i}>
              {i ? "; " : ""}
              <b>{e.team}</b> {e.year} {e.game} ({e.note}) {cite(e.source)}
            </span>
          ))}
        </p>
      )}
      {!!p.cots?.length && (
        <p>
          Sold as{" "}
          {p.cots.map((c, i) => (
            <span key={i}>
              {i ? "; " : ""}
              {c.vendor} {c.product}
              {c.available === false ? " (no longer sold)" : ""} {cite(c.source)}
            </span>
          ))}
        </p>
      )}
      {!!p.failureModes?.length && <p>Watch for: {p.failureModes.join("; ")}.</p>}
      {!!p.aliases?.length && <p className="aka">Also called: {p.aliases.join(", ")}</p>}
      {!!related.length && <p className="aka">Compare with: {related.map((x) => x.name).join(", ")}</p>}
      {p.limits && <p className="review">{p.limits}</p>}
      {(p.notes || p.confidence) && (
        <p className="m explain-block">
          {p.confidence && <>Source confidence: {p.confidence}. </>}
          {p.notes}
        </p>
      )}
      {!!p.sources?.length && (
        <ol className="sources">
          {p.sources.map((s) => (
            <li key={s.id} value={s.id}>
              <Source url={s.url}>{s.title}</Source>
            </li>
          ))}
        </ol>
      )}
    </div>
  );
}
export function PartPicker({
  system,
  current,
  units,
  pick,
  close,
  focus,
}: {
  system: System;
  current?: string;
  units: UnitSystem;
  pick: (p: Part) => void;
  close: () => void;
  /** A part to open and scroll to, as chosen in a search. */
  focus?: string;
}) {
  const [open, setOpen] = useState(focus ?? current);
  const list$ = useRef<HTMLUListElement>(null);
  const reveal = (id: string) => {
    setOpen(id);
    // After the row opens, bring it into view.
    requestAnimationFrame(() => list$.current?.querySelector(`[data-part="${id}"]`)?.scrollIntoView?.({ block: "nearest" }));
  };
  useEffect(() => {
    if (focus) reveal(focus);
  }, [focus]);
  const list = parts.filter((p) => p.system === system).sort((a, b) => (b.since ?? 0) - (a.since ?? 0));
  return (
    <section className="picker" aria-label={"Choose a " + nouns[system]}>
      <div className="picker-head">
        <h3>Choose a {nouns[system]}</h3>
        <button className="quiet" onClick={close}>
          Back to settings
        </button>
      </div>
      <MechanismSearch system={system} choose={(p) => reveal(p.id)} />
      <p className="note">Numbers are typical estimates. Fitting a part replaces this system's settings; nothing applies until you press Apply.</p>
      <ul className="parts" ref={list$}>
        {list.map((p) => (
          <li key={p.id} data-part={p.id} className={(p.id === current ? "current " : "") + (open === p.id ? "open" : "")}>
            <button className="part-row" aria-expanded={open === p.id} onClick={() => setOpen(open === p.id ? undefined : p.id)}>
              <Glyph kind={p.glyph} size={40} />
              <span>
                <b>{p.name}</b>
                <span className="m">
                  {keyNumbers(p, units)}{p.since ? " · since " + p.since : ""}
                </span>
              </span>
              {p.id === current && <span className="tag">Fitted</span>}
            </button>
            {open === p.id && (
              <>
                <Detail p={p} />
                {fittable(p) ? (
                  <button className="primary" disabled={p.id === current} onClick={() => pick(p)}>
                    {p.id === current ? "Already fitted" : "Fit " + p.name}
                  </button>
                ) : (
                  <p className="review">Reference only. {p.limits ?? "There are no sourced numbers to simulate it with."}</p>
                )}
              </>
            )}
          </li>
        ))}
      </ul>
    </section>
  );
}
export function BuildPicker({
  units,
  broken,
  pick,
  close,
}: {
  units: UnitSystem;
  /** The limits of this game a famous robot breaks. */
  broken: (p: Preset) => string[];
  pick: (parts: Fitted, name: string, saved?: Archetype, preset?: Preset) => void;
  close: () => void;
}) {
  const [saved, setSaved] = useState<Archetype[]>(archetypes);
  const names = (f: Fitted) =>
    (["drive", "intake", "shooter", "arm", "endgame"] as System[])
      .map((s) => partById(f[s] ?? ""))
      .filter((p) => p && !/^no-/.test(p.id))
      .map((p) => p!.short)
      .join(" · ");
  return (
    <section className="picker" aria-label="Start from a build">
      <div className="picker-head">
        <h3>Start from a build</h3>
        <button className="quiet" onClick={close}>
          Back to settings
        </button>
      </div>
      {saved.length > 0 && (
        <>
          <p className="note">Your archetypes, saved on this computer.</p>
          <ul className="parts">
            {saved.map((a) => (
              <li key={a.name}>
                <div className="part-row static">
                  <span>
                    <b>{a.name}</b>
                    <span className="m">
                      {show(a.spec.speed, "speed", units)} · {a.spec.capacity} held · {names(a.parts)}
                    </span>
                  </span>
                  <span className="actions">
                    <button onClick={() => pick(a.parts, a.name, a)}>Use</button>
                    <button
                      className="quiet"
                      aria-label={"Delete " + a.name}
                      onClick={() => {
                        deleteArchetype(a.name);
                        setSaved(archetypes());
                      }}
                    >
                      Delete
                    </button>
                  </span>
                </div>
              </li>
            ))}
          </ul>
        </>
      )}
      <p className="note">
        Famous robots, rebuilt from each team's published description. Mechanism types come from the source; rates are library estimates, not team numbers, except on robots tagged Owner figures. Each comes fully set up: a force-limited drivetrain estimated from the tagged motors, the elite driver profile (uncalibrated) and auto aim or auto align where it can use them.
      </p>
      <ul className="parts">
        {presets.map((p) => (
          <li key={p.id}>
            <div className="part-row static">
              <span>
                <b>
                  {p.team} {p.name} <span className="year m">{p.year}</span>
                </b>
                <span className="m">{names(p.parts)}</span>
                <span className="estimate-tags">
                  {(() => {
                    const e = driveEstimate(p.year),
                      d = motorDrivetrain(e),
                      part = (sys: System) => p.parts[sys] ?? "";
                    return (
                      <>
                        <i title={`${num(d.max_force)} N peak drive force, ${show(d.free_speed!, "speed", units)} free speed (library estimate)`}>
                          {e.count}× {e.motor} · {e.ratioName}
                        </i>
                        {p.spec && <i title="Sizes and rates entered by the owner, in place of the library's estimates">Owner figures</i>}
                        <i>Elite driver</i>
                        {!part("shooter").startsWith("no-") && <i>Auto aim</i>}
                        {!part("arm").startsWith("no-") && <i>Auto align</i>}
                        {partById(part("shooter"))?.set?.shoot_on_move && <i>Shoots on the move</i>}
                      </>
                    );
                  })()}
                </span>
                {broken(p).map((b) => (
                  <span className="review" key={b}>
                    Not legal in this game. {b}
                  </span>
                ))}
                <span className="why">
                  {p.note}{" "}
                  <Source url={p.source.url}>{p.source.title}</Source>
                  {p.sourced.length < 6 && (
                    <> · assumed: {(["drive", "intake", "storage", "shooter", "arm", "endgame"] as System[]).filter((s) => !p.sourced.includes(s)).join(", ")}</>
                  )}
                </span>
              </span>
              <span className="actions">
                <button onClick={() => pick(p.parts, p.team + " " + p.name, undefined, p)}>Use</button>
              </span>
            </div>
          </li>
        ))}
      </ul>
    </section>
  );
}
