/** Step 1 of From CAD: the robots on this computer, and four ways to bring one in. */
import { useEffect, useState, type FormEvent } from "react";
import type { CadEntry, OnshapeStatus, RobotSource } from "./cad";
import { sources, type Trouble } from "./cadText";
import { inUnits } from "./engineText";
import { stopping, type Importing } from "./cadImport";
import { Icon, Switch, Tip } from "./ui";
import { show, type UnitSystem } from "./units";

export type Way = "onshape" | "solidworks" | "pack" | "step";
/** Each way in, with what survives it. Order is from most kept to least. */
export const ways: { id: Way; title: string; keeps: string }[] = [
  { id: "onshape", title: "Onshape link", keeps: "Keeps moving joints, masses and colors." },
  { id: "solidworks", title: "SolidWorks file", keeps: "Keeps moving joints and masses. Needs the file our exporter makes on a computer with SolidWorks." },
  { id: "pack", title: "SolidWorks zip through Onshape", keeps: "Shape and part names only. For a Pack and Go zip when nobody near you has SolidWorks." },
  { id: "step", title: "STEP file", keeps: "Shape and part names only. Every CAD program can save one." },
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

export function GetRobot({ entries, open, keys, importing, units, choose, remove, start, cancel, dismiss, saveKeys, forgetKeys, zip, first }: {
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
  useEffect(() => {
    if (zip) setWay("pack");
  }, [zip]);
  const pick = (w: Way) => {
    dismiss();
    if (w === "step" || w === "solidworks") {
      setWay(null);
      start({ source: w });
    } else setWay(way === w ? null : w);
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
            <ul className="cad-ways">
              {ways.map((w) => {
                const form = w.id === "onshape" || w.id === "pack";
                return (
                  <li key={w.id}>
                    <button type="button" className="choice" aria-expanded={form ? way === w.id : undefined} onClick={() => pick(w.id)}>
                      <b>{w.title}</b>
                      <span>{w.keeps}</span>
                      <Icon name={form ? (way === w.id ? "close" : "arrow") : "upload"} />
                    </button>
                    {way === w.id && w.id === "onshape" && (
                      <div className="cad-panel">
                        {keys?.saved ? <Saved host={keys.host} forget={forgetKeys} /> : <KeyForm save={saveKeys} />}
                        <form
                          className="cad-form"
                          onSubmit={(e) => {
                            e.preventDefault();
                            start({ source: "onshape", link: String(new FormData(e.currentTarget).get("link")).trim() });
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
                              start({ source: "pack", keep, public: openly, ...(zip ? { paths: [zip] } : {}) });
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
                );
              })}
            </ul>
            <p className="note">You can also drop a file on this page.</p>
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
    </>
  );
}
