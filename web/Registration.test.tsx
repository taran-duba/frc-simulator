import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { Registration } from "./Registration";
import type { Validation } from "./types";

const report = (state: string, provisional?: { source: string; note: string }): Validation =>
  ({
    valid: true,
    playable: true,
    review_status: "Human review required",
    error: null,
    scope: "",
    coverage: [],
    registration: { state, count: 3, max_mm: 0, rms_mm: 0, max_degrees: 0, unmatched_tags: [], hidden: [], landmarks: [], provisional },
  }) as unknown as Validation;

describe("registration", () => {
  it("says a CAD-derived layout proves nothing about alignment", () => {
    const html = renderToStaticMarkup(
      <Registration raw="{}" preview={async () => report("provisional")} report={report("provisional", { source: "cad", note: "Derived from the field CAD." })} />,
    );
    expect(html).toContain("CAD provisional");
    expect(html).toContain("Provisional tag layout. Derived from the field CAD.");
    expect(html).toContain("prove nothing");
  });
  it("shows no provisional note for an official layout", () => {
    const html = renderToStaticMarkup(<Registration raw="{}" preview={async () => report("aligned")} report={report("aligned")} />);
    expect(html).toContain("CAD aligned");
    expect(html).not.toContain("Provisional");
  });
});
