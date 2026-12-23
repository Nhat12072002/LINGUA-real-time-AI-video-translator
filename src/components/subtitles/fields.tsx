/** The controls for the look of the subtitles. The full form and the sidebar share them. */
import { useEffect } from "react";
import { type CompactProps, Setting } from "@/components/controls/setting";
import { ColorField } from "@/components/ui/color-field";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Select } from "@/components/ui/select";
import { Slider } from "@/components/ui/slider";
import { Switch } from "@/components/ui/switch";
import { useSection } from "@/stores/settings";
import type { SubtitleAlign, SubtitleSettings } from "@/types";
import { drawnWeight, FONT_SIZE, FONTS, WEIGHT_NAMES, weightsOf } from "./appearance";
import { endPreview, previewSubtitles } from "./preview";

export const useSubtitles = () => useSection("subtitles");

type NumberName = {
  [K in keyof SubtitleSettings]: SubtitleSettings[K] extends number ? K : never;
}[keyof SubtitleSettings];

interface LiveSliderProps extends CompactProps {
  name: NumberName;
  label: string;
  description?: string;
  min: number;
  max: number;
  step?: number;
  /** One step of the slider in the unit of the setting. Percentages are fractions in the settings. */
  unit?: number;
  format: (value: number) => string;
}

/** The preview follows while the slider moves. The value is saved when it is released. */
function LiveSlider({ name, label, description, compact, unit = 1, ...slider }: LiveSliderProps) {
  const [subtitles, setSubtitles] = useSubtitles();
  // Fractions come back with less precision, so 55% would become 55.0000011920929%.
  const value = Math.round((subtitles[name] / unit) * 10) / 10;
  const change = (next: number): Partial<SubtitleSettings> => ({ [name]: next * unit });
  useEffect(() => endPreview, []);
  return (
    <Setting compact={compact} label={label} description={description}>
      <Slider
        {...slider}
        value={value}
        onSlide={(next) => (next === value ? endPreview() : previewSubtitles(change(next)))}
        onChange={(next) => {
          void setSubtitles(change(next));
          endPreview();
        }}
      />
    </Setting>
  );
}

const pixels = (value: number) => `${value} px`;
const percent = (value: number) => `${value}%`;
const seconds = (value: number) => (value === 0 ? "None" : `${value.toFixed(1)} s`);

export const FontSizeSetting = ({ compact }: CompactProps) => (
  <LiveSlider compact={compact} name="fontSize" label="Text size" {...FONT_SIZE} format={pixels} />
);

export const OutlineWidthSetting = () => (
  <LiveSlider
    name="outlineWidth"
    label="Outline"
    description="Keeps the letters readable on a bright picture."
    min={0}
    max={6}
    step={0.5}
    format={(value) => (value === 0 ? "None" : pixels(value))}
  />
);

export const BackgroundOpacitySetting = ({ compact }: CompactProps) => (
  <LiveSlider
    compact={compact}
    name="backgroundOpacity"
    label="Background"
    description="How much the box behind the text covers the video."
    min={0}
    max={100}
    step={5}
    unit={0.01}
    format={(value) => (value === 0 ? "None" : percent(value))}
  />
);

export const WidthSetting = () => (
  <LiveSlider
    name="maxWidth"
    label="Longest line"
    description="Part of the subtitle window that a line may fill."
    min={40}
    max={100}
    format={percent}
  />
);

export const DelaySetting = ({ compact }: CompactProps) => (
  <LiveSlider
    compact={compact}
    name="delayMs"
    label="Delay"
    description="Waits before a subtitle appears. Helps when the video is behind its sound."
    min={0}
    max={5}
    step={0.1}
    unit={1000}
    format={seconds}
  />
);

export const HoldSetting = () => (
  <LiveSlider
    name="holdMs"
    label="Stay on screen"
    description="How long the last subtitle stays when nobody speaks."
    min={1}
    max={15}
    step={0.5}
    unit={1000}
    format={seconds}
  />
);

const known = (family: string) => FONTS.some((font) => font.family === family);

export function FontSetting() {
  const [{ fontFamily, fontWeight }, setSubtitles] = useSubtitles();
  const fonts = known(fontFamily) ? FONTS : [...FONTS, { family: fontFamily, description: "Your own choice" }];
  return (
    <Setting label="Font" description="All of them have every Vietnamese letter.">
      <Select
        value={fontFamily}
        options={fonts.map(({ family, description }) => ({
          value: family,
          label: family,
          description,
          icon: (
            <span aria-hidden className="w-5 text-center text-md" style={{ fontFamily: `"${family}"` }}>
              Aa
            </span>
          ),
        }))}
        // The weight changes with it when the new font does not have the old one.
        onChange={(family) => void setSubtitles({ fontFamily: family, fontWeight: drawnWeight(family, fontWeight) })}
      />
    </Setting>
  );
}

export function WeightSetting() {
  const [{ fontFamily, fontWeight }, setSubtitles] = useSubtitles();
  return (
    <Setting label="Weight">
      <Select
        value={drawnWeight(fontFamily, fontWeight)}
        options={weightsOf(fontFamily).map((weight) => ({ value: weight, label: WEIGHT_NAMES[weight] ?? String(weight) }))}
        onChange={(weight) => void setSubtitles({ fontWeight: weight })}
      />
    </Setting>
  );
}

type ColorName = "textColor" | "originalColor" | "outlineColor" | "backgroundColor";

const COLORS: Record<ColorName, { label: string; presets: readonly string[] }> = {
  textColor: { label: "Translation colour", presets: ["#FFFFFF", "#FFE27A", "#A8F0E6", "#10131B"] },
  originalColor: { label: "Original colour", presets: ["#C9CEDA", "#F1EDE2", "#FFE600", "#3B4355"] },
  outlineColor: { label: "Outline colour", presets: ["#000000", "#1A1D26", "#FFFFFF"] },
  backgroundColor: { label: "Background colour", presets: ["#0B0D12", "#000000", "#1D2440", "#EEF1F8"] },
};

export function ColorSetting({ name }: { name: ColorName }) {
  const [subtitles, setSubtitles] = useSubtitles();
  const { label, presets } = COLORS[name];
  const useless =
    (name === "outlineColor" && subtitles.outlineWidth === 0 && "There is no outline right now.") ||
    (name === "backgroundColor" && subtitles.backgroundOpacity === 0 && "There is no background right now.");
  return (
    <Setting label={label} note={useless}>
      <ColorField
        value={subtitles[name]}
        presets={presets}
        onChange={(color) => void setSubtitles({ [name]: color })}
        className="justify-end"
      />
    </Setting>
  );
}

const ALIGNMENTS: { value: SubtitleAlign; label: string }[] = [
  { value: "left", label: "Left" },
  { value: "center", label: "Centre" },
  { value: "right", label: "Right" },
];

export function AlignSetting() {
  const [{ align }, setSubtitles] = useSubtitles();
  return (
    <Setting label="Alignment">
      <SegmentedControl value={align} options={ALIGNMENTS} onChange={(next) => void setSubtitles({ align: next })} />
    </Setting>
  );
}

const ROWS = ["1", "2", "3", "4"].map((value) => ({ value, label: value }));

export function LinesSetting() {
  const [{ maxLines }, setSubtitles] = useSubtitles();
  return (
    <Setting
      label="Lines for each language"
      description="A longer text gets a little smaller first. Then only its end is shown."
    >
      <SegmentedControl
        value={String(maxLines)}
        options={ROWS}
        onChange={(rows) => void setSubtitles({ maxLines: Number(rows) })}
      />
    </Setting>
  );
}

export function OrderSetting({ compact }: CompactProps) {
  const [{ translationFirst }, setSubtitles] = useSubtitles();
  return (
    <Setting compact={compact} label="On top" description="Which language comes first when both are shown.">
      <SegmentedControl
        value={translationFirst ? "translation" : "original"}
        options={[
          { value: "translation", label: "Translation" },
          { value: "original", label: "Original" },
        ]}
        onChange={(first) => void setSubtitles({ translationFirst: first === "translation" })}
        size={compact ? "sm" : "md"}
        stretch={compact}
      />
    </Setting>
  );
}

export function SpeakerNamesSetting({ compact }: CompactProps) {
  const [{ showSpeakers }, setSubtitles] = useSubtitles();
  return (
    <Setting
      compact={compact}
      inline
      label="Speaker names"
      description="Shows who is speaking above each subtitle, when LINGUA can tell."
    >
      <Switch checked={showSpeakers} onChange={(on) => void setSubtitles({ showSpeakers: on })} />
    </Setting>
  );
}
