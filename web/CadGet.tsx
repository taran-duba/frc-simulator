/** Step 1 of From CAD: a STEP file from any CAD program first, then the ways that keep more, then the robots on this computer. */
import { useEffect, useState, type FormEvent } from "react";
import type { CadEntry, ExporterInfo, OnshapeStatus, RobotSource, TeamStatus } from "./cad";
import { Select } from "./Select";
import { sources, type Trouble } from "./cadText";
import { inUnits } from "./engineText";
import { stopping, type Importing } from "./cadImport";
import { Icon, Switch, Tip } from "./ui";
import { show, type UnitSystem } from "./units";

export type Way = "onshape" | "solidworks" | "pack";
/** The ways that need more than a file, under the STEP button. Each says what the extra work keeps. */
export const ways: { id: Way; title: string; keeps: string }[] = [
  { id: "solidworks", title: "Using SolidWorks? Keep your mates", keeps: "Also keeps masses and part numbers. A small program reads the assembly you have open, with nothing to install." },
  { id: "onshape", title: "Using Onshape? Keep your mates", keeps: "Also keeps masses and colors. Paste a link to the assembly. Needs an Onshape API key the first time." },
  { id: "pack", title: "Only have a SolidWorks Pack and Go zip?", keeps: "Your own Onshape account converts it. Shape and part names only." },
];

export function Problem({ t, units, close }: { t: Trouble; units?: UnitSystem; close?: () => void }) {
  return (
    <div className={t.cancelled ? "note cad-problem" : "alert cad-problem"} role={t.cancelled ? "status" : "alert"}>
      <p>
        {units ? inUnits(t.text, units) : t.text}
        {t.next && <> {t.next}</>} {t.code && !t.cancelled && <small className="m">{t.code}</small>}
      </p>
      {close && (
        <button type="button" className="icon-button" aria-label="Close this message" onClick={close}>
          <Icon name="close" size={14} />
        </button>
      )}
    </div>
  );
}

/** Saves the two keys. They go straight from the form to the engine and are never held in state. */
export function KeyForm({ save }: { save: (keys: { access: string; secret: string; host: string }) => Promise<boolean> }) {
  const [busy, setBusy] = useState(false);
  async function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const form = e.currentTarget,
      d = new FormData(form),
      text = (k: string) => String(d.get(k) ?? "").trim();
    setBusy(true);
    const ok = await save({ access: text("access"), secret: text("secret"), host: text("host").replace(/^https?:\/\//, "").replace(/\/.*$/, "") });
    setBusy(false);
    if (ok) form.reset();
    // A refused key is cleared too; only the address stays, since that is what is usually wrong.
    else for (const k of ["access", "secret"]) (form.elements.namedItem(k) as HTMLInputElement).value = "";
  }
  return (
    <form className="cad-form" onSubmit={submit} autoComplete="off">
      <p>
        Fieldlab needs an API key to read your Onshape. In Onshape, open your account menu, then <b>My account</b>, then <b>Developer</b>, and create a key that may read your documents.
      </p>
      <label>
        Access key
        <input name="access" type="password" required autoComplete="off" spellCheck={false} />
      </label>
      <label>
        Secret key
        <input name="secret" type="password" required autoComplete="off" spellCheck={false} />
      </label>
      <label>
        <span>
          Onshape address <small>change it only if your team has its own</small>
        </span>
        <input name="host" defaultValue="cad.onshape.com" required spellCheck={false} />
      </label>
      <div className="action-row">
        <button className="primary" disabled={busy}>
          {busy ? "Saving" : "Save keys"}
        </button>
        <small className="note">Kept in this computer's keychain. Sent only to Onshape.</small>
      </div>
    </form>
  );
}
function Saved({ host, forget }: { host: string; forget: () => void }) {
  return (
    <p className="cad-keys">
      <Icon name="check" size={14} />
      <span>
        Keys saved on this computer for <b>{host}</b>
      </span>
      <button type="button" className="quiet" onClick={forget}>
        Forget keys
      </button>
    </p>
  );
}

export function Progress({ importing, cancel }: { importing: Importing; cancel: () => void }) {
  const [, tick] = useState(0);
  useEffect(() => {
    const t = setInterval(() => tick((n) => n + 1), 1000);
    return () => clearInterval(t);
  }, []);
  const seconds = Math.max(0, Math.round((Date.now() - importing.started) / 1000));
  return (
    <div className="cad-progress" role="status">
      <b>Importing the robot</b>
      <p>{importing.progress}</p>
      <progress aria-label="Import progress" />
      <div className="action-row">
        <button type="button" onClick={cancel} disabled={importing.progress === stopping}>
          Cancel
        </button>
        <span className="m count" aria-hidden="true">
          {Math.floor(seconds / 60)}:{String(seconds % 60).padStart(2, "0")}
        </span>
      </div>
      <small className="note">A whole robot can take a few minutes. You can use other pages while it works.</small>
    </div>
  );
}

/** How to get a robot out of SolidWorks from this computer: one click on Windows, three steps elsewhere. */
export function SolidWorksPanel({ exporter, start, saveExporter, saveNumbers }: { exporter: ExporterInfo | null; start: (source: "exporter" | "solidworks") => void; saveExporter: () => Promise<string | null>; /** Keeps the names of the custom properties the team's part numbers are in. Resolves to what went wrong, or nothing. */ saveNumbers?: (names: string[]) => Promise<string | null> }) {
  const [saved, setSaved] = useState("");
  const [numbers, setNumbers] = useState<string | null>(null);
  const [numbersSaid, sayNumbers] = useState("");
  const here = exporter?.system === "windows" && exporter.bundled;
  const kept = (exporter?.numbers ?? []).join(", ");
  return (
    <div className="cad-panel" data-testid="cad-solidworks">
      {here ? (
        <>
          <ol className="cad-steps-list">
            <li>In SolidWorks, open the robot's top assembly, posed the way it starts a match.</li>
            <li>Press the button. Leave SolidWorks alone until it is done: a whole robot takes a few minutes.</li>
          </ol>
          <div className="action-row">
            <button type="button" className="primary" onClick={() => start("exporter")}>
              Read the open assembly
            </button>
            <button type="button" onClick={() => start("solidworks")}>
              Choose a .fieldlab-robot file
            </button>
          </div>
          {saveNumbers && (
            <label className="cad-tall">
              <span>
                Custom property with your part number <Tip label="About part number properties">If your team keeps its part numbers in a custom property of its own, write its name as SolidWorks shows it, for example FRC PN. Several names go in with commas between them. PartNo, Part Number and Number are always looked at.</Tip>
              </span>
              <input
                aria-label="Custom property with your part number"
                value={numbers ?? kept}
                placeholder="none of our own"
                spellCheck={false}
                onChange={(e) => setNumbers(e.target.value)}
                onBlur={() => {
                  if (numbers === null || numbers === kept) return;
                  void saveNumbers(numbers.split(",")).then((problem) => sayNumbers(problem ?? "Saved. The next export reads it."));
                }}
              />
              {numbersSaid && <small role="status">{numbersSaid}</small>}
            </label>
          )}
        </>
      ) : (
        <>
          <p>{exporter?.system === "mac" ? "SolidWorks runs on Windows only, so this takes a trip to the PC that has it." : "The exporter runs on the Windows PC that has SolidWorks."}</p>
          <ol className="cad-steps-list">
            <li>
              {exporter?.bundled ? (
                <>
                  Save the exporter to a USB stick or a shared folder.{" "}
                  <button type="button" className="quiet" onClick={() => void saveExporter().then((name) => name && setSaved(name))}>
                    Save fieldlab-solidworks.exe
                  </button>
                  {saved && <span role="status"> Saved {saved}.</span>}
                </>
              ) : (
                <>
                  Get <b>fieldlab-solidworks.exe</b> from the Fieldlab release page, where you got this app.
                </>
              )}
            </li>
            <li>On the PC, open the robot's top assembly in SolidWorks and double-click the exporter. Nothing is installed and it never changes your model.</li>
            <li>
              Bring <b>YourRobot.fieldlab-robot</b> back here. It is saved beside the assembly.
            </li>
          </ol>
          <div className="action-row">
            <button type="button" className="primary" onClick={() => start("solidworks")}>
              Choose the .fieldlab-robot file
            </button>
            <small className="note">Or drop it on this page.</small>
          </div>
        </>
      )}
      <p className="note">
        The exporter has not been tried in a real SolidWorks yet. {here ? <>What it did is in <b>solidworks-export-log.txt</b> in the Fieldlab folder after every run from this button, and what it was unsure of is shown in step 2.</> : <>It writes <b>fieldlab-export-log.txt</b> beside the assembly.</>} If something is off, send us that file. It holds no folder names. The .fieldlab-robot file is your whole CAD; the exporter takes the author and folder out of its header.
      </p>
    </div>
  );
}

/** The team's own parts list: loaded once, applied to every robot that is imported. */
export function TeamCard({ team, load, forget, template }: { team: TeamStatus | undefined; load: () => void; forget: () => void; template: () => Promise<string | null> }) {
  const [saved, setSaved] = useState("");
  return (
    <div className="card" data-testid="cad-team">
      <div className="card-head">
        <h3>Your team's parts</h3>
        <Tip label="About a team catalog">A plain list, made in Excel or Sheets, that says what each of your own part numbers or names is: a motor from the built-in catalog, or its own mass, material, wheel size or hardness. Fieldlab then knows your library the way it knows vendor parts.</Tip>
      </div>
      {team ? (
        <>
          <p className="cad-keys">
            <Icon name="check" size={14} />
            <span>
              <b>{team.name}</b>, {team.rows} {team.rows === 1 ? "row" : "rows"}. Used for every robot you bring in.
            </span>
          </p>
            {!!team.skipped?.length && (
              <p className="review" data-testid="cad-team-skipped">
                {team.skipped.length === 1 ? "1 line" : `${team.skipped.length} lines`} that {team.skipped.length === 1 ? "starts" : "start"} with # looked like a row and {team.skipped.length === 1 ? "was" : "were"} skipped as a comment: {team.skipped.slice(0, 3).join(" | ")}. If one is a part whose name starts with #, put the name in quotes or after another column, and load the file again.
              </p>
            )}
          <div className="action-row">
            <button type="button" onClick={load}>
              Load a newer file
            </button>
            <button type="button" className="quiet" onClick={forget}>
              Stop using it
            </button>
          </div>
        </>
      ) : (
        <>
          <p className="note">If your team names parts its own way, load a list that says what each one is. Without one, Fieldlab knows vendor parts by name and guesses the rest from their volume.</p>
          <div className="action-row">
            <button type="button" onClick={load}>
              Load a team catalog
            </button>
            <button type="button" className="quiet" onClick={() => void template().then((name) => name && setSaved(name))}>
              Save an empty one to fill in
            </button>
          </div>
          {saved && (
            <p className="note" role="status">
              Saved {saved}. Open it in Excel or Sheets, add your parts, save it as CSV and load it here.
            </p>
          )}
        </>
      )}
    </div>
  );
}

export function GetRobot({ entries, open, keys, importing, units, choose, remove, start, cancel, dismiss, saveKeys, forgetKeys, zip, first, exporter, saveExporter, saveNumbers, team, loadTeam, forgetTeam, teamTemplate, revises: chosen, setRevises: choosing }: {
  saveNumbers?: (names: string[]) => Promise<string | null>;
  /** Which robot the next import revises, when the page keeps that choice (a dropped file needs it too). */
  revises?: string;
  setRevises?: (id: string) => void;
  /** What this computer can do about SolidWorks. Null until known. */
  exporter?: ExporterInfo | null;
  saveExporter?: () => Promise<string | null>;
  /** The loaded team catalog; undefined hides the card. */
  team?: TeamStatus;
  loadTeam?: () => void;
  forgetTeam?: () => void;
  teamTemplate?: () => Promise<string | null>;
  /** Null while the list is loading. */
  entries: CadEntry[] | null;
  /** The id that is open now. */
  open: string | null;
  keys: OnshapeStatus | null;
  importing: Importing;
  units: UnitSystem;
  choose: (id: string) => void;
  remove: (e: CadEntry) => void;
  start: (s: RobotSource) => void;
  cancel: () => void;
  dismiss: () => void;
  saveKeys: (k: { access: string; secret: string; host: string }) => Promise<boolean>;
  forgetKeys: () => void;
  /** A dropped Pack and Go zip, waiting for the user's answers before anything is uploaded. */
  zip?: string | null;
  /** The way whose form is open at first. */
  first?: Way;
}) {
  const [way, setWay] = useState<Way | null>(first ?? null);
  const [openly, allowPublic] = useState(false);
  const [keep, setKeep] = useState(false);
  // Which robot the next import is a later revision of. Never chosen for the user.
  const [own, setOwn] = useState("");
  const revises = chosen ?? own,
    setRevises = choosing ?? setOwn;
  const earlier = entries?.some((e) => e.id === revises) ? { revises } : {};
  useEffect(() => {
    if (zip) setWay("pack");
  }, [zip]);
  const pick = (w: Way) => {
    dismiss();
    setWay(way === w ? null : w);
  };
  return (
    <>
      <div className="card">
        <div className="card-head">
          <h3>Bring in a robot</h3>
          <Tip label="About bringing in a robot">Pose the robot the way it starts a match before you export it. The file you import is copied to this computer, so matches never need the internet.</Tip>
        </div>
        {importing.busy ? (
          <Progress importing={importing} cancel={cancel} />
        ) : (
          <>
            {importing.trouble && <Problem t={importing.trouble} units={units} close={dismiss} />}
            {!!entries?.length && (
              <label className="cad-revises">
                <span>
                  This is <Tip label="About revisions">Choose the robot you set up before, and its directions, joints, motors and masses come over to the new file. Fieldlab then shows what changed in the CAD and what it could not carry over.</Tip>
                </span>
                <Select aria-label="What the next import is" value={earlier.revises ?? ""} onValueChange={setRevises}>
                  <option value="">a new robot</option>
                  {entries.map((e) => (
                    <option key={e.id} value={e.id}>
                      a new revision of {e.name}
                    </option>
                  ))}
                </Select>
              </label>
            )}
            <button
              type="button"
              className="choice primary"
              onClick={() => {
                dismiss();
                setWay(null);
                start({ source: "step", ...earlier });
              }}
            >
              <b>Choose a STEP file</b>
              <span>Works with every CAD program. You can also drop the file on this page.</span>
              <Icon name="upload" />
            </button>
            <p className="note">In SolidWorks, open the whole robot and use File, Save As, STEP. A STEP file has the shape and part names. You then set what moves, and check the weight.</p>
            <h4 className="cad-more">Other ways in</h4>
            <ul className="cad-ways">
              {ways.map((w) => (
                <li key={w.id}>
                  <button type="button" className="choice" aria-expanded={way === w.id} onClick={() => pick(w.id)}>
                    <b>{w.title}</b>
                    <span>{w.keeps}</span>
                    <Icon name={way === w.id ? "close" : "arrow"} />
                  </button>
                  {way === w.id && w.id === "solidworks" && <SolidWorksPanel exporter={exporter ?? null} start={(source) => start({ source, ...earlier })} saveExporter={saveExporter ?? (async () => null)} saveNumbers={saveNumbers} />}
                  {way === w.id && w.id === "onshape" && (
                    <div className="cad-panel">
                      {keys?.saved ? <Saved host={keys.host} forget={forgetKeys} /> : <KeyForm save={saveKeys} />}
                      <form
                        className="cad-form"
                        onSubmit={(e) => {
                          e.preventDefault();
                          start({ source: "onshape", link: String(new FormData(e.currentTarget).get("link")).trim(), ...earlier });
                        }}
                      >
                        <label className="cad-tall">
                          Link to the assembly
                          <input name="link" type="url" required disabled={!keys?.saved} placeholder="https://cad.onshape.com/documents/..." spellCheck={false} />
                        </label>
                        <div className="action-row">
                          <button className="primary" disabled={!keys?.saved}>
                            Import
                          </button>
                          <small className="note">{keys?.saved ? "Open the assembly tab and copy the whole address. Nothing is uploaded." : "Save your keys first."}</small>
                        </div>
                      </form>
                    </div>
                  )}
                  {way === w.id && w.id === "pack" && (
                    <div className="cad-panel">
                      <p className="review">
                        This uploads the whole zip to <b>your own Onshape account</b>, where Onshape turns it into parts. Fieldlab reads them back and then deletes the upload.
                      </p>
                      {keys?.saved ? <Saved host={keys.host} forget={forgetKeys} /> : <KeyForm save={saveKeys} />}
                      {keys?.saved && <p className="note">For this, the key also needs permission to write and delete documents.</p>}
                      <div className="cad-consent">
                        <Switch name="Allow a public document" label={openly ? "Yes, public is fine" : "No"} on={openly} set={allowPublic} />
                        <p>
                          <b>Allow a public document?</b> A free Onshape account can only make public ones. Anyone could find and copy your robot until the upload is deleted. Leave this off and Fieldlab stops before it uploads anything public.
                        </p>
                      </div>
                      <label>
                        <input type="checkbox" checked={keep} onChange={(e) => setKeep(e.target.checked)} />
                        Keep the converted robot in my Onshape account
                      </label>
                      <div className="action-row">
                        <button type="button" className="primary" disabled={!keys?.saved} onClick={() => {
                            start({ source: "pack", keep, public: openly, ...(zip ? { paths: [zip] } : {}), ...earlier });
                            // The yes was for this upload only.
                            allowPublic(false);
                          }}>
                          {zip ? `Upload ${zip.split(/[\\/]/).pop()}` : "Choose the zip and upload"}
                        </button>
                        {!keys?.saved && <small className="note">Save your keys first.</small>}
                      </div>
                      <p className="note">In SolidWorks use File, Pack and Go, flatten to a single folder, and give the zip the same name as the robot's assembly.</p>
                    </div>
                  )}
                </li>
              ))}
            </ul>
          </>
        )}
      </div>
      <div className="card">
        <div className="card-head">
          <h3>On this computer</h3>
        </div>
        {entries === null ? (
          <p className="note">Looking for robots</p>
        ) : entries.length ? (
          <ul className="cad-robots">
            {entries.map((e) => (
              <li key={e.id} aria-current={e.id === open || undefined}>
                <button type="button" className="cad-robot" onClick={() => choose(e.id)}>
                  <b>{e.name}</b>
                  <span className="m">
                    {sources[e.kind]} · {e.parts} parts · {show(e.mass, "mass", units)} in the CAD
                  </span>
                </button>
                <span className="cad-open">{e.id === open ? "Open" : ""}</span>
                <button type="button" className="icon-button" aria-label={`Remove ${e.name}`} title="Remove from this computer" onClick={() => remove(e)}>
                  <Icon name="close" />
                </button>
              </li>
            ))}
          </ul>
        ) : (
          <p className="empty">No robots yet. Bring one in above.</p>
        )}
      </div>
      {team !== undefined && loadTeam && forgetTeam && teamTemplate && <TeamCard team={team} load={loadTeam} forget={forgetTeam} template={teamTemplate} />}
    </>
  );
}
