import { describe, expect, it } from "vitest";
import { defaultSettings } from "@/test/backend";
import { DEFAULT_SUBTITLES, drawnWeight, FONTS, isDefault, PRESETS, presetOf, WEIGHT_NAMES } from "./appearance";

it("has the defaults of the backend", () => {
  // Compared like in the application, because the backend keeps fractions with less precision.
  expect(isDefault(defaultSettings().subtitles)).toBe(true);
  expect(presetOf(DEFAULT_SUBTITLES)?.name).toBe("Classic");
});

describe("presets", () => {
  it.each(PRESETS)("$name uses a font and a weight that exist", ({ look }) => {
    expect(FONTS.map((font) => font.family)).toContain(look.fontFamily);
    expect(drawnWeight(look.fontFamily, look.fontWeight)).toBe(look.fontWeight);
  });

  it("are recognised with the lower precision of the backend and with another size", () => {
    const saved = { ...DEFAULT_SUBTITLES, backgroundOpacity: Math.fround(0.55), fontSize: 48 };
    expect(presetOf(saved)?.id).toBe("classic");
    expect(isDefault(saved)).toBe(false);
    expect(presetOf({ ...saved, textColor: "#FF0000" })).toBeUndefined();
  });
});

describe("the weight that is drawn", () => {
  it.each([
    ["Be Vietnam Pro", 500, 500],
    ["Arial", 600, 700],
    ["Arial", 900, 700],
    ["Arial", 500, 400],
    ["Segoe UI", 500, 400],
    ["Segoe UI", 800, 900],
    ["A font of the user", 300, 400],
  ])("%s at %i is %i", (family, wanted, drawn) => {
    expect(drawnWeight(family, wanted)).toBe(drawn);
  });

  it("always has a name", () => {
    for (const { weights } of FONTS) for (const weight of weights) expect(WEIGHT_NAMES[weight]).toBeDefined();
  });
});
