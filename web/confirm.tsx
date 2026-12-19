// In-app confirmation. The desktop WebView may answer window.confirm() with "no" without
// ever showing a box, so every question goes through this sheet instead. `ask` resolves true
// only when the person presses the confirming button.
import { useEffect, useRef, useState } from "react";
import { Modal } from "./ui";

export type Ask = {
  /** The confirming button's label. Default "Continue". */
  yes?: string;
  /** The cancelling button's label. Default "Cancel". */
  no?: string;
  /** Short heading. Default "Are you sure?" */
  title?: string;
  /** Marks a destructive answer (discard, delete, replace). */
  danger?: boolean;
};
type Request = Ask & { question: string; resolve: (yes: boolean) => void };

let show: ((r: Request) => void) | null = null;

/** Asks one question. Without a mounted <ConfirmHost>, it falls back to window.confirm. */
export function ask(question: string, options: Ask = {}): Promise<boolean> {
  if (!show) return Promise.resolve(typeof window !== "undefined" && window.confirm(question));
  const open = show;
  return new Promise((resolve) => open({ ...options, question, resolve }));
}

/** Mount once near the root. Questions asked while one is open wait their turn. */
export function ConfirmHost() {
  const [queue, setQueue] = useState<Request[]>([]);
  const yes = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    show = (r) => setQueue((q) => [...q, r]);
    return () => {
      show = null;
    };
  }, []);
  const current = queue[0];
  useEffect(() => {
    if (current) yes.current?.focus();
  }, [current]);
  const answer = (value: boolean) => {
    if (!current) return;
    current.resolve(value);
    setQueue((q) => q.slice(1));
  };
  return (
    <Modal
      open={!!current}
      close={() => answer(false)}
      title={current?.title ?? "Are you sure?"}
      icon={current?.danger ? "info" : "check"}
      size="small"
      testId="confirm"
      footer={
        <>
          <button className="quiet" onClick={() => answer(false)}>
            {current?.no ?? "Cancel"}
          </button>
          <button ref={yes} className={current?.danger ? "primary danger" : "primary"} onClick={() => answer(true)} data-testid="confirm-yes">
            {current?.yes ?? "Continue"}
          </button>
        </>
      }
    >
      <p className="confirm-question">{current?.question}</p>
    </Modal>
  );
}
