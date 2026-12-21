import { useState } from "react";
import type { Validation } from "./types";
export function Registration({
  report,
  preview,
  raw,
}: {
  report: Validation;
  preview: () => Promise<Validation>;
  raw: string;
}) {
  const [test, set] = useState<{ text: string; report: Validation }>(),
    [error, fail] = useState("");
  const candidate = test?.text === raw ? test.report : null;
  const v = candidate ?? report,
    g = v.registration;
  return (
    <div className="stacked">
      <h3>
        {candidate ? "Preview" : "Applied"} · CAD {g?.state ?? "unverified"}
      </h3>
      {g?.state === "provisional" && (
        <p className="note" role="note">
          Provisional tag layout. {g.provisional?.note ?? "The tag positions came from the field CAD, not from FIRST."}{" "}
          A layout derived from the CAD always agrees with it, so these numbers prove nothing about the field.
        </p>
      )}
      <p>
        {v.valid ? "Structurally valid" : "Invalid"} ·{" "}
        {v.playable ? "Playable draft" : "Review setup"} · {v.review_status}
      </p>
      {g?.count != null && (
        <>
          <p>
            {g.count} landmarks · RMS {g.rms_mm?.toFixed(2)} mm · max{" "}
            {g.max_mm?.toFixed(2)} mm / {g.max_degrees?.toFixed(2)}°
          </p>
          <details>
            <summary>Alignment details</summary>
            <p>Unmatched tags · {g.unmatched_tags.join(", ") || "none"}</p>
            {g.hidden.map((h) => (
              <p key={h.name}>
                {h.name} · {h.matches} hidden matches
              </p>
            ))}
            {g.landmarks.map((l, i) => (
              <p key={i}>
                Tag {l.tag} / part {l.part} · {l.mm.toFixed(2)} mm ·{" "}
                {l.degrees.toFixed(2)}°
              </p>
            ))}
          </details>
        </>
      )}
      {g?.issues?.map((issue, i) => (
        <p className="review" key={i}>
          {String(issue)}
        </p>
      ))}
      <button
        onClick={async () => {
          try {
            fail("");
            set({ text: raw, report: await preview() });
          } catch (e) {
            set(undefined);
            fail(String(e));
          }
        }}
      >
        Check edits without applying
      </button>
      {error && <p role="alert">{error}</p>}
    </div>
  );
}
