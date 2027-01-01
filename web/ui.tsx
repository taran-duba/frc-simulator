// Shared interface pieces: a modal sheet, an info tip, line icons, an on/off switch and the small
// SVG charts the results views draw. Nothing here knows about the simulation.
import { useEffect, useId, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";

// --- Icons --------------------------------------------------------------------------------
// 24×24 line drawings at one stroke weight, drawn at 16 px by default.
const paths = {
  drive: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 14a2 2 0 1 0 0-4 2 2 0 0 0 0 4zM3.5 10.5l6.6 1M20.5 10.5l-6.6 1M12 14v7",
  recenter: "M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5M12 13a1 1 0 1 0 0-2 1 1 0 0 0 0 2z",
  build: "M14.7 6.3a4 4 0 0 0-5.4 5.4L3 18l3 3 6.3-6.3a4 4 0 0 0 5.4-5.4l-2.6 2.6-2.4-.6-.6-2.4z",
  compare: "M4 20V10M10 20V4M16 20v-7M22 20H2",
  play: "M7 4l13 8-13 8z",
  pause: "M7 4h3v16H7zM14 4h3v16h-3z",
  step: "M6 4l10 8-10 8zM18 4v16",
  reset: "M3 12a9 9 0 1 0 3-6.7L3 8M3 3v5h5",
  keyboard: "M3 6h18v12H3zM7 10h.01M11 10h.01M15 10h.01M7 14h10",
  gamepad: "M6 9h12a4 4 0 0 1 3.9 4.8l-.8 3.5a2.2 2.2 0 0 1-3.8 1l-2.4-2.3H9.1l-2.4 2.3a2.2 2.2 0 0 1-3.8-1l-.8-3.5A4 4 0 0 1 6 9zM8 12v3M6.5 13.5h3M16 13h.01M18 14.5h.01",
  target: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM12 12h.01",
  align: "M4 12h10M10 8l4 4-4 4M18 5v14",
  info: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 11v5M12 8h.01",
  close: "M6 6l12 12M18 6L6 18",
  history: "M3 12a9 9 0 1 0 3-6.7L3 8M3 3v5h5M12 7v5l3 2",
  download: "M12 3v12M7 10l5 5 5-5M4 21h16",
  upload: "M12 21V9M7 14l5-5 5 5M4 3h16",
  tools: "M4 6h10M18 6h2M4 12h4M12 12h8M4 18h12M20 18h0M16 4v4M10 10v4M18 16v4",
  list: "M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01",
  plus: "M12 5v14M5 12h14",
  home: "M3 11l9-7 9 7M5 10v10h14V10",
  save: "M5 3h11l3 3v15H5zM8 3v5h8V3M8 21v-7h8v7",
  flag: "M5 21V4M5 4h11l-2 4 2 4H5",
  arrow: "M5 12h14M13 6l6 6-6 6",
  back: "M19 12H5M11 6l-6 6 6 6",
  check: "M5 12l5 5 9-10",
  route: "M6 19a2 2 0 1 0 0-.01M18 5a2 2 0 1 0 0-.01M6 17V9a4 4 0 0 1 4-4h6M18 7v8a4 4 0 0 1-4 4H8",
  chart: "M4 20V4M4 20h16M8 16v-4M12 16V8M16 16v-6",
  file: "M6 3h8l4 4v14H6zM14 3v4h4",
  sun: "M12 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4",
  moon: "M20 14.5A8 8 0 0 1 9.5 4 8 8 0 1 0 20 14.5z",
  desktop: "M3 4h18v12H3zM8 20h8M12 16v4",
  search: "M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM16 16l5 5",
  log: "M4 5h16M4 10h16M4 15h10M4 20h7",
} as const;
export type IconName = keyof typeof paths;
export function Icon({ name, size = 16, className }: { name: IconName; size?: number; className?: string }) {
  return (
    <svg
      className={"icon" + (className ? " " + className : "")}
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={2}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
    >
      <path d={paths[name]} />
    </svg>
  );
}

// --- Copy ---------------------------------------------------------------------------------
/** Copies text and says whether it worked. */
export function Copy({ text, label, className, disabled }: { text: string; label: string; className?: string; disabled?: boolean }) {
  const [said, say] = useState("");
  return (
    <button
      className={className}
      disabled={disabled}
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

// --- Modal --------------------------------------------------------------------------------
/**
 * A modal sheet on the native dialog element: Escape and the close button close it, focus stays
 * inside while it is open. Its content stays in the document while closed, hidden by the dialog,
 * so what it says is still part of the page's text.
 */
export function Modal({
  open,
  close,
  title,
  icon,
  size = "medium",
  footer,
  children,
  testId,
}: {
  open: boolean;
  close: () => void;
  title: ReactNode;
  icon?: IconName;
  size?: "small" | "medium" | "large";
  footer?: ReactNode;
  children: ReactNode;
  testId?: string;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const id = useId();
  useEffect(() => {
    const d = ref.current;
    if (!d) return;
    if (open && !d.open) d.showModal?.();
    if (!open && d.open) d.close();
  }, [open]);
  return (
    <dialog
      ref={ref}
      className={"modal " + size}
      aria-labelledby={id}
      data-testid={testId}
      onClose={close}
      // A click on the backdrop (the dialog box itself, outside the sheet) closes it.
      onClick={(e) => e.target === e.currentTarget && close()}
    >
      <div className="modal-sheet">
        <header className="modal-head">
          {icon && <Icon name={icon} size={18} />}
          <h2 id={id}>{title}</h2>
          <span className="grow" />
          <button type="button" className="icon-button" aria-label="Close sheet" onClick={close}>
            <Icon name="close" />
          </button>
        </header>
        <div className="modal-body">{children}</div>
        {footer && <footer className="modal-foot">{footer}</footer>}
      </div>
    </dialog>
  );
}

// --- Info tip -----------------------------------------------------------------------------
/**
 * A small "i" button; its explanation shows on hover or keyboard focus. Near a window edge the
 * bubble opens toward the middle so it is never cut off.
 */
export function Tip({ children, label = "More about this" }: { children: ReactNode; label?: string }) {
  const id = useId();
  const anchor = useRef<HTMLButtonElement>(null);
  const [at, setAt] = useState<{ left: number; top: number; below: boolean } | null>(null);
  // Open tips render into the page body at fixed coordinates, so a scrolling sidebar or a
  // clipped panel never cuts them off. Closed, the text stays in place for screen readers.
  const show = () => {
    const b = anchor.current?.getBoundingClientRect();
    if (!b) return;
    const below = b.top < 120;
    setAt({ left: b.left + b.width / 2, top: below ? b.bottom + 6 : b.top - 6, below });
  };
  const tip = useRef<HTMLSpanElement>(null);
  // Centre on the button, then keep the whole tip 8 px inside the window.
  useLayoutEffect(() => {
    const el = tip.current;
    if (!at || !el) return;
    const w = el.offsetWidth;
    el.style.left = Math.max(8, Math.min(at.left - w / 2, window.innerWidth - w - 8)) + "px";
  }, [at]);
  const hide = () => setAt(null);
  useEffect(() => {
    if (!at) return;
    const close = () => setAt(null);
    window.addEventListener("scroll", close, true);
    window.addEventListener("resize", close);
    return () => {
      window.removeEventListener("scroll", close, true);
      window.removeEventListener("resize", close);
    };
  }, [at]);
  const body = (
    <span
      ref={tip}
      role="tooltip"
      id={id}
      className={"tip-body" + (at ? " open" + (at.below ? " below" : "") : "")}
      style={at ? { left: at.left, top: at.top } : undefined}
    >
      {children}
    </span>
  );
  return (
    <span className="tip" onPointerEnter={show} onPointerLeave={hide} onFocus={show} onBlur={hide}>
      <button
        ref={anchor}
        type="button"
        className="tip-button"
        aria-label={label}
        aria-describedby={id}
        onKeyDown={(e) => e.key === "Escape" && hide()}
      >
        <Icon name="info" size={14} />
      </button>
      {at ? createPortal(body, document.body) : body}
    </span>
  );
}

// --- Switch -------------------------------------------------------------------------------
/** An on/off switch with an icon and a label; it reads as a checkbox to assistive technology. */
export function Switch({
  on,
  set,
  label,
  icon,
  disabled,
  title,
  compact,
  name,
}: {
  /** The accessible name when the visible label is only "On" or "Off". */
  name?: string;
  on: boolean;
  set: (on: boolean) => void;
  label: string;
  icon?: IconName;
  disabled?: boolean;
  title?: string;
  compact?: boolean;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      aria-label={name}
      disabled={disabled}
      title={title}
      className={"switch" + (on ? " is-on" : "") + (compact ? " compact" : "")}
      onClick={() => set(!on)}
    >
      {icon && <Icon name={icon} />}
      <span className="switch-label">{label}</span>
      <span className="switch-track" aria-hidden="true">
        <i />
      </span>
    </button>
  );
}

/** Key caps for a control hint: each key in its own cap, then what it does. */
export function Keys({ keys, does }: { keys: string[]; does: string }) {
  return (
    <span className="keyhint">
      {keys.map((k) => (
        <kbd key={k}>{k}</kbd>
      ))}
      <span>{does}</span>
    </span>
  );
}

// --- Charts -------------------------------------------------------------------------------
export type Bar = { label: string; value: number; tone?: "blue" | "red" | "ink" | "muted"; note?: string; /** The value as text, when it needs formatting. */ shown?: string };
/**
 * Horizontal bars, labels at left and the value at the end of each bar. One scale for all rows,
 * starting at zero; when a value is negative the zero line moves in and bars grow either way.
 */
export function Bars({ rows, title, unit = "", max }: { rows: Bar[]; title: string; unit?: string; max?: number }) {
  const hi = Math.max(max ?? 0, 0, ...rows.map((r) => r.value)),
    lo = Math.min(0, ...rows.map((r) => r.value)),
    span = hi - lo || 1,
    zero = (-lo / span) * 100;
  return (
    <figure className="bars" role="img" aria-label={title + ": " + rows.map((r) => `${r.label} ${r.shown ?? r.value}${unit ? " " + unit : ""}`).join(", ")}>
      {rows.map((r) => (
        <div className="bar-row" key={r.label}>
          <span className="bar-label">{r.label}</span>
          <span className="bar-track">
            {lo < 0 && <i className="bar-zero" style={{ left: zero + "%" }} />}
            <i
              className={"bar-fill " + (r.tone ?? "ink")}
              style={{ left: (r.value < 0 ? zero - (-r.value / span) * 100 : zero) + "%", width: (Math.abs(r.value) / span) * 100 + "%" }}
            />
          </span>
          <span className="bar-value m">
            {r.shown ?? r.value}
            {r.note && <small> {r.note}</small>}
          </span>
        </div>
      ))}
    </figure>
  );
}

/** Blue against red per row: two bars growing out from a center line. */
export function Versus({ rows, title }: { rows: { label: string; blue: number; red: number }[]; title: string }) {
  const top = Math.max(1, ...rows.flatMap((r) => [Math.abs(r.blue), Math.abs(r.red)]));
  return (
    <figure className="versus" role="img" aria-label={title + ": " + rows.map((r) => `${r.label} blue ${r.blue}, red ${r.red}`).join("; ")}>
      {rows.map((r) => (
        <div className="vs-row" key={r.label}>
          <span className="vs-value m blue-ink">{r.blue}</span>
          <span className="vs-track left">
            <i className="bar-fill blue" style={{ width: (Math.abs(r.blue) / top) * 100 + "%" }} />
          </span>
          <span className="vs-label">{r.label}</span>
          <span className="vs-track">
            <i className="bar-fill red" style={{ width: (Math.abs(r.red) / top) * 100 + "%" }} />
          </span>
          <span className="vs-value m red-ink">{r.red}</span>
        </div>
      ))}
    </figure>
  );
}

/** A thin meter for a count out of a total. */
export function Meter({ value, max, label, tone = "ink" }: { value: number; max: number; label: string; tone?: Bar["tone"] }) {
  return (
    <span className="meter" role="meter" aria-label={label} aria-valuemin={0} aria-valuemax={max} aria-valuenow={value}>
      <i className={"bar-fill " + tone} style={{ width: (max > 0 ? Math.min(1, value / max) : 0) * 100 + "%" }} />
    </span>
  );
}

/** One number with a small label under it. */
export function Stat({ value, label, tone }: { value: ReactNode; label: string; tone?: "blue" | "red" }) {
  return (
    <div className={"stat" + (tone ? " " + tone : "")}>
      <b className="m">{value}</b>
      <span>{label}</span>
    </div>
  );
}
