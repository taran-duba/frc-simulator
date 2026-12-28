import { expect, test } from "vitest";

// Chromium 150+ returns promises from scrolling methods. An effect that returns one makes React
// call it as the cleanup, which blanked the whole app on Windows.
test("no effect returns the result of a scroll call", () => {
  const files = import.meta.glob("./*.tsx", { query: "?raw", import: "default", eager: true }) as Record<string, string>;
  expect(Object.keys(files).length).toBeGreaterThan(20);
  for (const [name, text] of Object.entries(files))
    expect(/use(Layout)?Effect\(\s*\(\)\s*=>\s*[^{\s][^\n]*scroll/i.test(text), name).toBe(false);
});
