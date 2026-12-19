import { describe, expect, test } from "vitest";

// macOS file systems are case-insensitive by default. An import such as "./Fidelity" probes
// ".ts" before ".tsx", so a module Fidelity.tsx next to fidelity.ts can resolve to the wrong file
// on the owner's Mac while every Linux check passes. Module names in web/ must therefore differ
// by more than letter case.
describe("web module file names", () => {
  test("no two modules differ only by letter case", () => {
    // Lazy glob: only the matching paths are listed, no module is loaded.
    const files = Object.keys(import.meta.glob("./*.{ts,tsx}")).map((p) => p.slice(2));
    expect(files).toContain("main.tsx"); // the glob lists every module except this file
    const seen = new Map<string, string>();
    const clashes: string[] = [];
    for (const file of files) {
      const m = /^(.*?)(\.test)?\.(ts|tsx)$/.exec(file);
      if (!m || file.endsWith(".d.ts")) continue;
      const key = (m[1] + (m[2] ?? "")).toLowerCase();
      const stem = m[1] + (m[2] ?? "");
      const other = seen.get(key);
      if (other !== undefined && other !== stem) clashes.push(`${other} / ${stem}`);
      else seen.set(key, stem);
    }
    expect(clashes).toEqual([]);
  });
});
