/** The choices for the look of subtitles: fonts, weights, limits and presets. */
import { type Message, msg } from "@/i18n";
import type { SubtitleSettings } from "@/types";

/** The same values as in the backend. A test compares them. */
export const DEFAULT_SUBTITLES: SubtitleSettings = {
  fontFamily: "Be Vietnam Pro",
  fontSize: 30,
  fontWeight: 600,
  textColor: "#FFFFFF",
  originalColor: "#C9CEDA",
  outlineColor: "#000000",
  outlineWidth: 1.5,
  backgroundColor: "#0B0D12",
  backgroundOpacity: 0.55,
  align: "center",
  maxWidth: 92,
  maxLines: 2,
  translationFirst: true,
  showSpeakers: false,
  delayMs: 0,
  holdMs: 5000,
};

/** The buttons of the subtitle window have the same limits. */
export const FONT_SIZE = { min: 14, max: 96 };

export interface SubtitleFont {
  family: string;
  description: Message;
  /** What the font files really contain. The browser would draw any other weight with one of these. */
  weights: readonly number[];
}

/**
 * Every font here has all Vietnamese letters in every listed weight. Georgia, Trebuchet MS, Bahnschrift and
 * Arial Black lack some of them, and the letters that are missing would come from another font.
 */
export const FONTS: readonly SubtitleFont[] = [
  { family: "Be Vietnam Pro", description: msg("Comes with LINGUA"), weights: [300, 400, 500, 600, 700, 800, 900] },
  { family: "Segoe UI", description: msg("The font of Windows"), weights: [300, 400, 600, 700, 900] },
  { family: "Arial", description: msg("Neutral and familiar"), weights: [400, 700] },
  { family: "Verdana", description: msg("Wide, clear from far away"), weights: [400, 700] },
  { family: "Tahoma", description: msg("Narrow, for long lines"), weights: [400, 700] },
  { family: "Calibri", description: msg("Soft and compact"), weights: [300, 400, 700] },
  { family: "Cambria", description: msg("With serifs, sturdy"), weights: [400, 700] },
  { family: "Times New Roman", description: msg("With serifs, like a book"), weights: [400, 700] },
];

export const WEIGHT_NAMES: Readonly<Record<number, Message>> = {
  300: msg("Light##the weight of a font"),
  400: msg("Regular"),
  500: msg("Medium"),
  600: msg("Semibold"),
  700: msg("Bold"),
  800: msg("Extra bold"),
  900: msg("Black"),
};

/** A font from an older version or from another computer keeps working. It is only not known. */
export const weightsOf = (family: string) =>
  FONTS.find((font) => font.family === family)?.weights ?? [400, 700];

/** The weight of the font that the browser draws for a wish. Follows the matching rules of CSS. */
export function drawnWeight(family: string, wanted: number): number {
  const weights = weightsOf(family);
  const lighter = weights.filter((weight) => weight <= wanted).toReversed();
  const bolder = weights.filter((weight) => weight >= wanted);
  const upToMedium = wanted >= 400 && wanted <= 500 ? bolder.filter((weight) => weight <= 500) : [];
  const order = wanted > 500 ? [...bolder, ...lighter] : [...upToMedium, ...lighter, ...bolder];
  return order[0] ?? wanted;
}

type Look = Pick<
  SubtitleSettings,
  | "fontFamily"
  | "fontWeight"
  | "textColor"
  | "originalColor"
  | "outlineColor"
  | "outlineWidth"
  | "backgroundColor"
  | "backgroundOpacity"
>;

/** Only the part of the settings that a preset changes. */
export const lookOf = (settings: SubtitleSettings): Look => ({
  fontFamily: settings.fontFamily,
  fontWeight: settings.fontWeight,
  textColor: settings.textColor,
  originalColor: settings.originalColor,
  outlineColor: settings.outlineColor,
  outlineWidth: settings.outlineWidth,
  backgroundColor: settings.backgroundColor,
  backgroundOpacity: settings.backgroundOpacity,
});

export interface SubtitlePreset {
  id: string;
  name: Message;
  /** Size, place and timing are not part of it, because they depend on the screen and the reader. */
  look: Look;
}

export const PRESETS: readonly SubtitlePreset[] = [
  {
    id: "classic",
    name: msg("Classic"),
    look: {
      fontFamily: "Be Vietnam Pro",
      fontWeight: 600,
      textColor: "#FFFFFF",
      originalColor: "#C9CEDA",
      outlineColor: "#000000",
      outlineWidth: 1.5,
      backgroundColor: "#0B0D12",
      backgroundOpacity: 0.55,
    },
  },
  {
    id: "cinema",
    name: msg("Cinema"),
    look: {
      fontFamily: "Be Vietnam Pro",
      fontWeight: 600,
      textColor: "#FFE27A",
      originalColor: "#F1EDE2",
      outlineColor: "#14100A",
      outlineWidth: 2.5,
      backgroundColor: "#000000",
      backgroundOpacity: 0,
    },
  },
  {
    id: "high-contrast",
    name: msg("High contrast"),
    look: {
      fontFamily: "Arial",
      fontWeight: 700,
      textColor: "#FFFFFF",
      originalColor: "#FFE600",
      outlineColor: "#000000",
      outlineWidth: 0,
      backgroundColor: "#000000",
      backgroundOpacity: 1,
    },
  },
  {
    id: "glass",
    name: msg("Glass"),
    look: {
      fontFamily: "Segoe UI",
      fontWeight: 600,
      textColor: "#10131B",
      originalColor: "#3B4355",
      outlineColor: "#FFFFFF",
      outlineWidth: 0,
      backgroundColor: "#EEF1F8",
      backgroundOpacity: 0.8,
    },
  },
  {
    id: "minimal",
    name: msg("Minimal"),
    look: {
      fontFamily: "Be Vietnam Pro",
      fontWeight: 500,
      textColor: "#FFFFFF",
      originalColor: "#E8EBF2",
      outlineColor: "#10131A",
      outlineWidth: 1.5,
      backgroundColor: "#000000",
      backgroundOpacity: 0,
    },
  },
];

/** The backend keeps fractions with less precision, so 0.55 comes back as 0.550000011920929. */
const same = (a: unknown, b: unknown) =>
  typeof a === "number" && typeof b === "number" ? Math.abs(a - b) < 0.001 : a === b;

function contains(settings: SubtitleSettings, values: Partial<SubtitleSettings>): boolean {
  const current = new Map<string, unknown>(Object.entries(settings));
  return Object.entries(values).every(([name, value]) => same(current.get(name), value));
}

/** The preset that these settings show, or `undefined` for a look of the user's own. */
export const presetOf = (settings: SubtitleSettings) => PRESETS.find((preset) => contains(settings, preset.look));

export const isDefault = (settings: SubtitleSettings) => contains(settings, DEFAULT_SUBTITLES);
