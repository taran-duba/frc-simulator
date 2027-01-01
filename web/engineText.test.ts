import { describe, expect, it } from "vitest";
import { inUnits } from "./engineText";

describe("engine sentences in the person's units", () => {
  it("converts masses, lengths and speeds", () => {
    expect(inUnits("The parts added up: 20.0 kg from vendor weights, 6.8 kg guessed.", "imperial")).toBe("The parts added up: 44.1 lb from vendor weights, 15 lb guessed.");
    expect(inUnits("The tread is squashed all the way (6.4 mm).", "imperial")).toBe("The tread is squashed all the way (0.25 in).");
    expect(inUnits("Pieces left at 8.25 m/s on average.", "imperial")).toBe("Pieces left at 27.1 ft/s on average.");
    expect(inUnits("the robot measures 2.40 m long, 0.80 m wide", "imperial")).toBe("the robot measures 94.5 in long, 31.5 in wide");
  });
  it("uses the app's metric units too", () => {
    expect(inUnits("a 150 mm piece, 0.80 m wide, 6.8 kg", "metric")).toBe("a 15 cm piece, 80 cm wide, 6.8 kg");
  });
  it("converts both ends of a range", () => {
    expect(inUnits("bumper depth must be 0 to 0.3 m", "imperial")).toBe("bumper depth must be 0 to 11.8 in");
  });
  it("leaves other units and plain numbers alone", () => {
    const text = "It draws 40 A at 12 V, 70 N to squash it by 10%, 3 motors, 2 minutes, 5.2 to 1 and 9 m² or 9 kg/m.";
    expect(inUnits(text, "imperial")).toBe(text);
  });
  it("writes percentages like the rest of the app", () => {
    expect(inUnits("52 N new and 70 to 102 N aged at 10 % squash", "metric")).toBe("52 N new and 70 to 102 N aged at 10% squash");
  });
  it("never rewrites a name", () => {
    expect(inUnits('Spacer 5 mm reaches 10 cm past the front, from the bench "Gap 40 mm".', "imperial", ["Spacer 5 mm", "Rail"])).toBe('Spacer 5 mm reaches 3.9 in past the front, from the bench "Gap 40 mm".');
  });
});
