// Build's Frame tab: size and weight for a robot that does not exist yet. Suggests whole-inch
// frames, estimates the weight from the parts, and checks both against the game's limits.
import { useState } from "react";
import { NumberBox, SpecRow } from "./Fields";
import { overfilled, suggest } from "./frame";
import type { Spec } from "./library";
import { measure, text } from "./limits";
import { resize, type Fitted } from "./robots";
import type { Robot, Season } from "./types";
import { Switch, Tip } from "./ui";
import { params, show, unit, type Context } from "./units";
import { estimate, weightNote, weightSources } from "./weights";

const sizes = [
  ["length", "Frame length", "Front to back, without bumpers."],
  ["width", "Frame width", "Side to side, without bumpers."],
  ["height", "Height", "From the floor with everything folded, as it starts a match."],
] as const;

/** What the game's limits say about the robot, one row each. */
export function Limits({ season, robot, ctx }: { season: Season; robot: Robot; ctx: Context }) {
  const rows = measure(season.robot_limits, robot),
    over = rows.filter((m) => m.over);
  if (!rows.length) return <p className="note">This game file sets no robot limits, so size and weight are not checked. Open a newer version of the game from the Library if there is one.</p>;
  return (
    <details className="limits" open={over.length > 0} data-testid="limits">
      <summary>
        <b className={over.length ? "bad" : "good"}>{over.length ? `${over.length} over the limit` : "Within this game's robot limits"}</b>
      </summary>
      <table>
        <tbody>
          {rows.map((m) => (
            <tr key={m.key} className={m.over ? "over" : ""}>
              <th>
                {m.what} <small>{m.source}</small>
              </th>
              <td className="m">{text(m.value, m, ctx.units)}</td>
              <td className="m">of {text(m.max, m, ctx.units)}</td>
              <td>{m.over ? "Over" : "OK"}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {season.robot_limits?.one_side && <p className="note">Not checked: only one side may be extended at a time ({season.robot_limits.one_side}).</p>}
    </details>
  );
}

export function FrameTab({ season, robot, spec, base, fitted, built, ctx, locked, set }: { season: Season; robot: Robot; spec: Spec; base: Spec; fitted: Fitted; built: Robot; ctx: Context; locked: boolean; set: (s: Spec) => void }) {
  const [open, setOpen] = useState(false);
  const u = ctx.units,
    k = unit("length", u).k,
    e = estimate(spec, fitted),
    limit = season.robot_limits?.weight,
    room = overfilled(spec, season.piece),
    options = open ? suggest(season, robot, spec, fitted, u) : [];
  const inches = (v: number) => Math.round(v / 0.0254);
  return (
    <fieldset className="sheet" disabled={locked} role="tabpanel">
      {robot.cad ? (
        <p className="note">The size comes from the CAD, because the robot's shape is built inside it. Change it in your CAD program and import again, or use the plain box.</p>
      ) : (
        <div className="part">
          <div>
            <p>Frame size</p>
            <small>No robot yet? Get three sizes that suit the parts you picked.</small>
          </div>
          <button type="button" aria-expanded={open} onClick={() => setOpen(!open)}>
            {open ? "Hide sizes" : "Suggest sizes"}
          </button>
        </div>
      )}
      {open &&
        (options.length ? (
          <div className="frames" data-testid="frames">
            {options.map((o) => (
              <section key={o.id}>
                <small>{o.title}</small>
                <b className="m">
                  {inches(o.length)}×{inches(o.width)} in
                </b>
                <small className="m">{inches(o.height)} in tall</small>
                <ul>
                  {o.why.map((w) => (
                    <li key={w}>{w}</li>
                  ))}
                </ul>
                <button
                  type="button"
                  className="primary"
                  onClick={() => {
                    set(o.spec);
                    setOpen(false);
                  }}
                >
                  Use this size
                </button>
              </section>
            ))}
          </div>
        ) : (
          <p className="review">No frame size keeps these parts under the weight limit. Remove or swap a heavy part first; the weight list below shows which.</p>
        ))}
      {sizes.map(([key, title, hint]) => (
        <div className={"spec" + (Math.abs(spec[key] - base[key]) > 1e-4 ? " changed" : "") + (robot.cad ? " cad-locked" : "")} key={key}>
          <span className="k">
            {title}
            <Tip label={"About " + title.toLowerCase()}>{hint}</Tip>
          </span>
          <div className="v">
            <div className="slide">
              <NumberBox label={title} name={key} value={spec[key] * k} min={0.3 * k} max={1.8 * k} step={1} suffix={unit("length", u).label} disabled={!!robot.cad} onChange={(v) => set(resize(spec, { [key]: v / k }))} />
            </div>
          </div>
        </div>
      ))}
      {room !== null && (
        <p className="review">
          This frame has room for about {room} pieces, but the build claims {spec.capacity}. Make it bigger or lower Capacity on the Storage tab.
        </p>
      )}
      {!robot.cad && (
        <div className="spec">
          <span className="k">
            Estimate weight
            <Tip label="About the weight estimate">Adds up typical weights for the frame and every fitted part, and follows your changes. Turn it off to type a weight.</Tip>
          </span>
          <div className="v">
            <Switch icon="build" name="Estimate weight" label={spec.mass_auto ? "On" : "Off"} on={!!spec.mass_auto} set={(on) => set({ ...spec, mass_auto: on })} />
          </div>
        </div>
      )}
      {spec.mass_auto ? (
        <>
          <p className="weight" data-testid="weight">
            <b className="m">{show(e.likely, "mass", u)}</b>
            <span>
              most likely, between {show(e.low, "mass", u)} and {show(e.high, "mass", u)}, before bumpers and battery. The simulator drives {show(e.total, "mass", u)} with both on.
            </span>
          </p>
          {limit && e.likely <= limit.max && e.high > limit.max && (
            <p className="review">
              It could come out over the {show(limit.max, "mass", u)} limit ({limit.source}) if parts run heavy. You can still run it.
            </p>
          )}
        </>
      ) : (
        <SpecRow p={params.drive.find((x) => x.id === "mass")!} spec={spec} base={base} ctx={ctx} set={(s) => set({ ...s, mass_auto: robot.cad ? null : false })} />
      )}
      {!robot.cad && (
        <details className="limits">
          <summary>What each part weighs</summary>
          <table>
            <tbody>
              {e.items.map((x) => (
                <tr key={x.label} title={x.basis}>
                  <th>{x.label}</th>
                  <td className="m">{show(x.kg[1], "mass", u)}</td>
                  <td className="m">
                    {show(x.kg[0], "mass", u)} to {show(x.kg[2], "mass", u)}
                  </td>
                </tr>
              ))}
              <tr>
                <th>Bumpers</th>
                <td className="m">{show(e.bumpers, "mass", u)}</td>
                <td />
              </tr>
              <tr>
                <th>Battery</th>
                <td className="m">{show(e.battery, "mass", u)}</td>
                <td />
              </tr>
            </tbody>
          </table>
          <p className="note">{weightNote}</p>
          <p className="note">Published weights used: {weightSources.map((s) => s.title).join("; ")}.</p>
        </details>
      )}
      <Limits season={season} robot={built} ctx={ctx} />
    </fieldset>
  );
}
