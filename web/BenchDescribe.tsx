/** Describe a mechanism in words: a prompt for the user's own coding agent, and its answer back. */
import { useState } from "react";
import type { Bench, BenchPresets } from "./bench";
import { benchPrompt, MAX_WANT, readBench } from "./benchPrompt";
import { refusal, sentence } from "./benchWords";
import type { Command } from "./CadWorkspace";
import { SaveKit } from "./GameLibrary";
import { Copy, Modal } from "./ui";

export function Describe({ open, close, presets, command, made }: { open: boolean; close: () => void; presets: BenchPresets; command: Command; /** Opens it. The page asks about unsaved changes. */ made: (bench: Bench) => Promise<void> }) {
  const [want, setWant] = useState(""),
    [answer, setAnswer] = useState(""),
    [error, setError] = useState("");
  const read = async () => {
    setError("");
    try {
      const bench = readBench(answer);
      // What the bench refuses can be put right in the sketch, which says what is wrong. What is
      // not a bench at all cannot be opened.
      await command("bench_check", bench).catch((e) => {
        if (!refusal(String(e))) throw new Error(`This is not a mechanism the app can read: ${e instanceof Error ? e.message : e}`);
      });
      close();
      await made(bench);
    } catch (e) {
      setError(sentence(e));
    }
  };
  return (
    <Modal
      open={open}
      close={close}
      title="Describe a mechanism to your coding agent"
      icon="tools"
      testId="bench-describe"
      footer={
        <>
          <span className="grow" />
          <button className="quiet" onClick={close}>
            Cancel
          </button>
          <button className="primary" disabled={!answer.trim()} onClick={() => void read()}>
            Open the sketch
          </button>
        </>
      }
    >
      <ol className="agent-steps">
        <li>
          <label>
            <b>Say what it should do.</b>
            <textarea maxLength={MAX_WANT} value={want} onChange={(e) => setWant(e.target.value)} placeholder="For example: a belt that lifts the ball straight up against a back plate, into a kicker wheel at the top" />
          </label>
          <small className="note">It can use rollers, belts, plates and sprung arms, but not claws that open and close. To size an elevator or a powered arm, use ReCalc.</small>
        </li>
        <li>
          <b>Save the season kit,</b> if your agent does not have it yet. It holds the tool your agent tests with.
          <SaveKit />
        </li>
        <li>
          <b>Copy the prompt</b> and paste it into your coding agent, started in the folder that holds the kit.
          <div className="action-row">
            <Copy key={want} text={benchPrompt(want, presets)} label="Copy prompt" disabled={!want.trim()} />
          </div>
        </li>
        <li>
          <label>
            <b>Paste its answer here.</b>
            <textarea spellCheck={false} value={answer} onChange={(e) => setAnswer(e.target.value)} placeholder='{"version": 1, "name": …' />
          </label>
        </li>
      </ol>
      {error && (
        <p className="alert static" role="alert">
          {error}
        </p>
      )}
    </Modal>
  );
}
