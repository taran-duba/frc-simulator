// The library: games on top (a game is the field, pieces and rules), and the selected game's
// saves under it (a save is your robots, auto paths and setup for that game).
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { agentPrompt } from "./agentPrompt";
import { ask } from "./confirm";
import { GameAdvice, InstalledAdvice } from "./GameAdvice";
import { Icon, Modal, Tip } from "./ui";
import type { Info, SaveEntry } from "./types";

// The exact file samples/rebuilt/season.json was reviewed with (its step_sha256). An Onshape export
// of the same field is a different file and is refused.
const FIELD_STEP = "https://firstfrc.blob.core.windows.net/frc2026/FieldAssets/FE-2026-rev-rebuilt-playing-field.step";

type Props = {
  info: Info;
  locked: boolean;
  op: (name: string, data?: unknown) => Promise<void>;
};
/** Saves the season kit, which holds the command line tool a coding agent works with. */
export function SaveKit({ disabled }: { disabled?: boolean }) {
  const [kit, setKit] = useState("");
  return (
    <>
      <div className="action-row">
        <button
          disabled={disabled}
          onClick={() =>
            void invoke<string>("save_kit")
              .then(setKit)
              .catch((e) => String(e).includes("Cancelled") || setKit("Could not save the kit: " + String(e)))
          }
        >
          Save kit folder…
        </button>
      </div>
      {kit && <small className="note">{kit.startsWith("Could not") ? kit : "Saved to " + kit}</small>}
    </>
  );
}

/** The id the built-in practice field is listed under. */
const PRACTICE = "range";

/** A readable name for a game id: "reefscape-study" reads "Reefscape study". */
export function gameName(id: string | null | undefined) {
  if (!id || id === PRACTICE) return "Practice field";
  const words = id.split(/[-_]/).filter(Boolean);
  return words.map((w, i) => (i ? w : w[0].toUpperCase() + w.slice(1))).join(" ");
}
/** The game id of an installed package name ("id@revision"), or the practice field for none. */
export const gameOf = (pkg: string | null | undefined) => (pkg ? pkg.split("@")[0] : PRACTICE);
/** A game opened from a file has no package, only its season id. */
export const gameOfSave = (x: Pick<SaveEntry, "package" | "season">) => (x.package ? gameOf(x.package) : (x.season ?? PRACTICE));
const revisionOf = (pkg: string) => pkg.split("@")[1] ?? "";

/** Installed packages grouped by game, newest revision first; the practice field last. */
export function games(installed: string[]) {
  const by = new Map<string, string[]>();
  for (const pkg of installed) by.set(gameOf(pkg), [...(by.get(gameOf(pkg)) ?? []), pkg]);
  const list = [...by.entries()]
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([id, pkgs]) => ({ id, packages: pkgs.sort((x, y) => revisionOf(y).localeCompare(revisionOf(x), undefined, { numeric: true })) }));
  return [...list, { id: PRACTICE, packages: [] as string[] }];
}
/** Saves listed under a game; a save whose file could not be read belongs to none. */
export function savesFor(saves: SaveEntry[], id: string) {
  return saves.filter((x) => x.readable && gameOfSave(x) === id);
}
const when = (secs: number | null) => {
  if (!secs) return "";
  const d = new Date(secs * 1000),
    today = new Date().toDateString() === d.toDateString();
  return today ? "Today " + d.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" }) : d.toLocaleDateString([], { month: "short", day: "numeric", year: "numeric" });
};

function NameForm({ label, action, actionLabel, save, placeholder }: { label: string; action: string; actionLabel?: string; save: (name: string) => void; placeholder?: string }) {
  return (
    <form
      className="name-form"
      onSubmit={(e) => {
        e.preventDefault();
        save(String(new FormData(e.currentTarget).get("name")));
        e.currentTarget.reset();
      }}
    >
      <label>
        <span className="sr-only">{label}</span>
        <input type="text" required pattern={"[a-zA-Z0-9_\\-]{1,64}"} name="name" maxLength={64} placeholder={placeholder} title="Letters, numbers, hyphens or underscores. No spaces." />
      </label>
      <button className="primary" aria-label={actionLabel}>
        {action}
      </button>
    </form>
  );
}

function GameArt({ id }: { id: string }) {
  const practice = id === PRACTICE;
  return (
    <svg viewBox="0 0 120 64" className="game-art" aria-hidden="true">
      <rect x="4" y="4" width="112" height="56" rx="4" className={"ga-field" + (practice ? " practice" : "")} />
      {!practice && (
        <>
          <rect x="4" y="4" width="14" height="56" className="ga-blue" />
          <rect x="102" y="4" width="14" height="56" className="ga-red" />
          <line x1="60" y1="4" x2="60" y2="60" className="ga-mid" />
          <circle cx="60" cy="32" r="9" className="ga-goal" />
        </>
      )}
      {practice && (
        <>
          <rect x="22" y="26" width="12" height="12" rx="2" className="ga-bot" />
          <circle cx="86" cy="32" r="10" className="ga-goal" />
          <path d="M36 32 C52 14, 66 14, 76 28" className="ga-path" />
        </>
      )}
    </svg>
  );
}

export function GameLibrary({
  info,
  locked,
  op,
  drops,
  busy,
  ingest,
  refresh,
}: Props & {
  drops: boolean;
  busy: boolean;
  ingest: (kind: "folder" | "zip" | "cad" | "rebuilt") => void;
  refresh: () => void;
}) {
  // Games can be installed from the command line while the app is open.
  useEffect(() => {
    refresh();
    window.addEventListener("focus", refresh);
    return () => window.removeEventListener("focus", refresh);
  }, []);
  const current = info.project.package,
    // A project opened from a file can carry a game that is not installed; it still lists.
    currentGame = current ? gameOf(current) : info.project.season.id === PRACTICE ? PRACTICE : info.project.season.id,
    installed = games(info.installed),
    list = installed.some((g) => g.id === currentGame) ? installed : [{ id: currentGame, packages: [] as string[] }, ...installed],
    saves = info.saves ?? info.projects.map((name) => ({ name, package: null, season: null, readable: false, modified: null })),
    [picked, pick] = useState(currentGame),
    [sheet, open] = useState<"add" | "agent" | "move" | null>(null),
    // A dialog's close event arrives after the next sheet opened; only clear our own sheet.
    shut = (k: "add" | "agent" | "move") => open((s) => (s === k ? null : s)),
    [copied, setCopied] = useState(false),
    [older, showOlder] = useState(false);
  // Opening a game (or a save of another game) shows that game's saves.
  useEffect(() => pick(currentGame), [currentGame]);
  const game = list.find((g) => g.id === picked) ?? list.find((g) => g.id === currentGame)!,
    playing = game.id === currentGame,
    mine = savesFor(saves, game.id),
    orphans = saves.filter((x) => !x.readable || !list.some((g) => g.id === gameOfSave(x))),
    quick = info.quick ?? (info.hasSave ? { name: "project", package: null, season: null, readable: false, modified: null } : null);
  const openGame = (pkg: string | null) => (pkg ? op("open", pkg) : op("range"));
  const saveRow = (x: SaveEntry) => (
    <li key={x.name} className="save-row">
      <Icon name="save" />
      <span className="save-name">
        <b>{x.name}</b>
        <small>
          {when(x.modified)}
          {x.package && game.packages.length > 1 ? " · " + revisionOf(x.package) : ""}
        </small>
      </span>
      {playing && (
        <button
          className="quiet"
          aria-label={"Save over " + x.name}
          onClick={async () =>
            (await ask(`Replace "${x.name}" with what you have now? This cannot be undone.`, { title: "Save over it?", yes: "Save over", danger: true })) &&
            void op("replace_named", { name: x.name, confirmed: true })
          }
        >
          Save over
        </button>
      )}
      <button
        className="quiet"
        aria-label={"Delete " + x.name}
        onClick={async () =>
          (await ask(`Delete "${x.name}"? This cannot be undone.`, { title: "Delete this save?", yes: "Delete", danger: true })) &&
          void op("delete_named", { name: x.name, confirmed: true })
        }
      >
        Delete
      </button>
      <button aria-label={"Open " + x.name} onClick={() => op("load_named", x.name)}>
        Open
      </button>
    </li>
  );
  return (
    <fieldset className="library" disabled={locked}>
      <div className="lib-head">
        <h2>Library</h2>
        <Tip label="How games and saves fit together">
          A <b>game</b> is a field, its pieces and its rules, like REEFSCAPE or the made-up practice field. A <b>save</b> is your robots, auto paths and setup for one game. Saves live under their game.
        </Tip>
        <span className="grow" />
        <button className="icon-button" aria-label="Import or export" title="Move a save to another computer" onClick={() => open("move")}>
          <Icon name="upload" />
        </button>
      </div>
      {quick && (
        <div className="continue">
          <Icon name="play" />
          <span>
            <b>Quick save</b>
            <small>
              {gameName(gameOfSave(quick))}
              {quick.modified ? " · " + when(quick.modified) : ""}
            </small>
          </span>
          <button aria-label="Open last quick save" onClick={() => op("load")}>
            Continue
          </button>
        </div>
      )}
      <p className="lib-label">Games</p>
      <div className="game-grid" role="listbox" aria-label="Games">
        {list.map((g) => (
          <button
            key={g.id}
            role="option"
            aria-selected={g.id === game.id}
            aria-label={"Game " + gameName(g.id)}
            data-game={g.id}
            className={"game-card" + (g.id === game.id ? " picked" : "")}
            onClick={() => {
              pick(g.id);
              showOlder(false);
            }}
          >
            <GameArt id={g.id} />
            <b>{gameName(g.id)}</b>
            <small>
              {g.id === currentGame ? (
                <span className="playing">● Open now</span>
              ) : g.id === PRACTICE ? (
                "Built in, made up"
              ) : (
                revisionOf(g.packages[0])
              )}
              {savesFor(saves, g.id).length ? ` · ${savesFor(saves, g.id).length} saved` : ""}
            </small>
          </button>
        ))}
        <button className="game-card add" aria-label="Add a game" onClick={() => open("add")}>
          <span className="add-plus">
            <Icon name="plus" size={22} />
          </span>
          <b>Add a game</b>
          <small>From a folder or field CAD</small>
        </button>
      </div>
      <section className="game-detail">
        <div className="detail-head">
          <div>
            <p className="lib-label">{playing ? "Open now" : "Selected"}</p>
            <h3>{gameName(game.id)}</h3>
          </div>
          <span className="grow" />
          {playing ? (
            <button
              className="quiet"
              aria-label={"Open game " + (current ?? "Practice field")}
              hidden={!current && currentGame !== PRACTICE}
              onClick={async () => (await ask("This restarts the game from its original files. Unsaved changes are lost.", { title: "Reload the game?", yes: "Reload", danger: true })) && void openGame(current)}
            >
              Reload original
            </button>
          ) : game.packages.length || game.id === PRACTICE ? (
            <button className="primary" aria-label={"Open game " + (game.packages[0] ?? "Practice field")} onClick={() => openGame(game.packages[0] ?? null)}>
              Open this game
            </button>
          ) : null}
        </div>
        {!playing && <p className="lead-sm">Opening a game starts it fresh. Save what you have first if you want to keep it.</p>}
        {game.packages.length > 1 && (
          <div className="versions">
            <button className="quiet" aria-expanded={older} onClick={() => showOlder(!older)}>
              {game.packages.length - 1} older {game.packages.length === 2 ? "version" : "versions"}
            </button>
            {older &&
              game.packages.slice(1).map((pkg) => (
                <button key={pkg} className={"version" + (pkg === current ? " on" : "")} aria-label={"Open game " + pkg} onClick={() => openGame(pkg)}>
                  {revisionOf(pkg)}
                  {pkg === current ? " · open" : ""}
                </button>
              ))}
          </div>
        )}
        {game.id !== PRACTICE && (playing || game.packages.length > 0) && (
          <div className="game-advice">
            <p className="lib-label">Advice on this game</p>
            {playing ? (
              <GameAdvice state={info.validation} />
            ) : (
              <InstalledAdvice name={game.packages[0]} call={(name, data) => invoke("command", { op: name, data })} />
            )}
          </div>
        )}
        {playing && (
          <div className="save-now">
            <p className="lib-label">Save what you have now</p>
            <NameForm label="Save name" action="Save" actionLabel="Save under this name" placeholder="e.g. worlds-strategy" save={(name) => void op("create_named", { name })} />
          </div>
        )}
        <p className="lib-label">
          Saves for {gameName(game.id)} <span className="m">{mine.length}</span>
        </p>
        {mine.length ? (
          <ul className="saves">{mine.map(saveRow)}</ul>
        ) : (
          <p className="empty-saves">{playing ? "Nothing saved for this game yet. Name your setup above to keep it." : "Nothing saved for this game yet."}</p>
        )}
        {orphans.length > 0 && (
          <details className="orphans">
            <summary>
              {orphans.length} {orphans.length === 1 ? "save" : "saves"} for games not installed
            </summary>
            <ul className="saves">{orphans.map(saveRow)}</ul>
          </details>
        )}
      </section>
      <Modal open={sheet === "add"} close={() => shut("add")} title="Add a game" icon="plus" size="small">
        <div className="add-options">
          <button className="tool wide" disabled={busy} onClick={() => (open(null), ingest("rebuilt"))}>
            <Icon name="download" size={20} />
            <b>Add the REBUILT sample game…</b>
            <span>Pick the official field .step. Rules and tags are built in</span>
          </button>
          <button
            className="tool wide"
            onClick={() => void invoke("open_url", { url: FIELD_STEP }).catch(() => undefined)}
          >
            <Icon name="file" size={20} />
            <b>Get the field CAD from FIRST</b>
            <span>Opens the 36 MB REBUILT .step in your browser. If it shows as text, save the page and keep the .step name</span>
          </button>
          <button className="tool wide" disabled={busy} onClick={() => (open(null), ingest("folder"))}>
            <Icon name="file" size={20} />
            <b>Install game folder…</b>
            <span>A finished season folder</span>
          </button>
          <button className="tool wide" disabled={busy} onClick={() => (open(null), ingest("zip"))}>
            <Icon name="download" size={20} />
            <b>Install game .zip…</b>
            <span>A finished season folder, zipped</span>
          </button>
          <button className="tool wide" disabled={busy} onClick={() => (open(null), ingest("cad"))}>
            <Icon name="build" size={20} />
            <b>Import from CAD…</b>
            <span>The field .step, the season .json and the WPILib tag .json together</span>
          </button>
          <button className="tool wide" disabled={busy} onClick={() => open("agent")}>
            <Icon name="tools" size={20} />
            <b>Make a new game with a coding agent…</b>
            <span>Your agent reads the manual and CAD and writes the season for you</span>
          </button>
          {drops && <p className="note">You can also drop a game folder, a .zip or the three CAD files on this window.</p>}
        </div>
      </Modal>
      <Modal open={sheet === "agent"} close={() => shut("agent")} title="Make a new game with a coding agent" icon="tools" testId="agent-kit">
        <ol className="agent-steps">
          <li>
            <b>Save the season kit.</b> It holds the tools your agent uses to build and check the game.
            <SaveKit disabled={busy} />
          </li>
          <li>
            <b>Copy the prompt.</b>
            <div className="action-row">
              <button onClick={() => void navigator.clipboard?.writeText(agentPrompt).then(() => setCopied(true))}>
                {copied ? "Copied" : "Copy prompt"}
              </button>
            </div>
          </li>
          <li>
            <b>Put these in one folder, start your coding agent there and paste the prompt:</b>
            <ul>
              <li>the season kit folder</li>
              <li>the official field CAD (.step)</li>
              <li>the game manual and any team updates</li>
              <li>the WPILib AprilTag layout (.json), if it is out yet</li>
            </ul>
          </li>
          <li>
            <b>Install what it exports.</b> It writes a game folder and a .zip into its export folder.
            <div className="action-row">
              <button disabled={busy} onClick={() => (open(null), ingest("folder"))}>Install game folder…</button>
              <button disabled={busy} onClick={() => (open(null), ingest("zip"))}>Install game .zip…</button>
            </div>
          </li>
        </ol>
      </Modal>
      <Modal open={sheet === "move"} close={() => shut("move")} title="Move to another computer" icon="upload">
        <div className="move-grid">
          <div className="move-card">
            <b>Folder</b>
            <small>Includes the game, so it opens on any computer with Fieldlab. Only share field assets you may redistribute.</small>
            <div className="action-row">
              <button onClick={() => op("write_bundle")}>Export folder…</button>
              <button onClick={() => op("read_bundle")}>Open folder…</button>
            </div>
          </div>
          <div className="move-card">
            <b>File</b>
            <small>Smaller, but the other computer needs the same game installed.</small>
            <div className="action-row">
              <button onClick={() => op("write_project")}>Export file…</button>
              <button onClick={() => op("read_project")}>Open file…</button>
            </div>
          </div>
        </div>
      </Modal>
    </fieldset>
  );
}

export function NewRevision({ locked, op }: Omit<Props, "info">) {
  return (
    <details>
      <summary>Save as a new version of this game</summary>
      <p>Adds a copy with your applied rule and field changes to the library and opens it from the start. The original stays as it is.</p>
      <fieldset disabled={locked}>
        <NameForm label="Version name" action="Save version" save={(name) => void op("new_revision", name)} />
      </fieldset>
    </details>
  );
}
