// The running import. It lives outside React, so leaving the page neither stops nor forgets it.
import { invoke } from "@tauri-apps/api/core";
import type { RobotSource } from "./cad";
import { trouble, type Trouble } from "./cadText";

export type Importing = {
  busy: boolean;
  /** What the converter or Onshape is doing now. */
  progress: string;
  started: number;
  trouble: Trouble | null;
  /** The robot the last import made, until the page has opened it. */
  done: string | null;
};
const idle: Importing = { busy: false, progress: "", started: 0, trouble: null, done: null };
let state = idle;
const listeners = new Set<() => void>();
function set(next: Partial<Importing>) {
  state = { ...state, ...next };
  listeners.forEach((f) => f());
}
/** Shown from Cancel until the import has really stopped. */
export const stopping = "Cancelling";
export const importing = {
  get: () => state,
  subscribe(f: () => void) {
    listeners.add(f);
    return () => void listeners.delete(f);
  },
  /** Starts one import. A second one while it runs is ignored: the engine has room for one. */
  async start(source: RobotSource) {
    if (state.busy) return;
    set({ ...idle, busy: true, started: Date.now(), progress: "Starting" });
    const timer = setInterval(() => {
      invoke<string>("robot_progress").then(
        (progress) => state.busy && progress && state.progress !== stopping && set({ progress }),
        // Progress is only a courtesy; the import itself reports what goes wrong.
        () => {},
      );
    }, 400);
    try {
      set({ busy: false, done: await invoke<string>("robot_ingest", { ...source }) });
    } catch (e) {
      set({ busy: false, trouble: trouble(e) });
    } finally {
      clearInterval(timer);
    }
  },
  cancel() {
    set({ progress: stopping });
    void invoke("cancel");
  },
  /** Forgets the last result or message. */
  clear: () => !state.busy && set(idle),
};

/** What a dropped file is, by its name. A zip can only be a Pack and Go. */
export function dropped(paths: string[]): { source: "step" | "solidworks" | "pack"; path: string } | string {
  const known = paths.flatMap((path) => {
    const source = /\.(step|stp)$/i.test(path) ? ("step" as const) : /\.fieldlab-robot$/i.test(path) ? ("solidworks" as const) : /\.zip$/i.test(path) ? ("pack" as const) : null;
    return source ? [{ source, path }] : [];
  });
  if (known.length > 1) return "Drop one robot file at a time.";
  if (known.length) return known[0];
  return paths.some((p) => /\.(sldasm|sldprt)$/i.test(p))
    ? "Fieldlab cannot read a SolidWorks file. In SolidWorks use File, Save As, STEP and drop that here. To keep mates and masses too, use the exporter under Using SolidWorks."
    : "Drop a STEP file (.step or .stp), a .fieldlab-robot file or a SolidWorks Pack and Go zip.";
}

const key = "fieldlab.cad";
/** The robot the page opens with next time. */
export const lastOpen = {
  get() {
    try {
      return localStorage.getItem(key);
    } catch {
      return null;
    }
  },
  set(id: string | null) {
    try {
      if (id) localStorage.setItem(key, id);
      else localStorage.removeItem(key);
    } catch {
      // Blocked storage only loses the shortcut.
    }
  },
};
