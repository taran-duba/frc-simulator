import { expect, test } from "vitest";
import { read } from "./Select";

test("reads option and optgroup children like a native select", () => {
  const groups = read(
    <>
      <option value="">Highest available</option>
      {false && <option>Hidden</option>}
      <option>Fire</option>
      <optgroup label="Follow">
        {[0, 1].map((i) => (
          <option key={i} value={"follow" + i}>
            Follow · B{i + 1}
          </option>
        ))}
      </optgroup>
      <option value={2}>2×</option>
    </>,
  );
  expect(groups.map((g) => [g.label, g.options.map((o) => o.value)])).toEqual([
    [undefined, ["", "Fire"]],
    ["Follow", ["follow0", "follow1"]],
    [undefined, ["2"]],
  ]);
});
