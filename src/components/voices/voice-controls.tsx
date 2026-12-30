import { RotateCcw } from "lucide-react";
import type { ReactNode } from "react";
import { Button, IconButton } from "@/components/ui/button";
import { FieldProvider, useFieldIds } from "@/components/ui/field";
import { SettingRow } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import { Slider } from "@/components/ui/slider";
import { interfaceLanguage, t } from "@/i18n";
import { formatNumber } from "@/lib/format";
import { useSection, useSettings } from "@/stores/settings";
import type { DubbingSettings, VoiceTuning } from "@/types";
import { toWords, useCurrentVoice, useSpeechService } from "./describe";
import { VoicePreviewButton } from "./preview-button";

/** The values that the backend starts with. */
export const DEFAULT_TUNING: VoiceTuning = {
  speed: 1,
  pitch: 0,
  volume: 1,
  stability: 0.5,
  similarity: 0.75,
  style: null,
};
export const DEFAULT_PAUSE_MS = 120;

const percent = (value: number) => t("{percent}%", { percent: Math.round(value * 100) });
const times = (value: number) =>
  `${value.toLocaleString(interfaceLanguage(), { minimumFractionDigits: 2, maximumFractionDigits: 2 })}×`;
const signed = (value: number) =>
  value > 0 ? `+${formatNumber(value)}` : value < 0 ? `−${formatNumber(-value)}` : "0";

interface Control {
  name: string;
  description: string;
  control: ReactNode;
}

/** The controls that have an effect on the voice for this language. */
function useControls(language: string): Control[] {
  const [{ tuning, pauseMs }, setDubbing] = useSection("dubbing");
  const { voice, connectionId } = useCurrentVoice(language);
  const capabilities = useSpeechService(connectionId)?.capabilities;
  const set = (change: Partial<VoiceTuning>) => void setDubbing({ tuning: { ...tuning, ...change } });
  const styles = voice?.styles ?? [];

  const controls: (Control | false | undefined)[] = [
    {
      name: t("Speed"),
      description: t("How fast the voice speaks. Languages with long sentences may need a little more."),
      control: <Slider value={tuning.speed} min={0.5} max={2} step={0.05} format={times} onChange={(speed) => set({ speed })} />,
    },
    {
      name: t("Pitch"),
      description: t("Makes the voice lower or higher, in semitones."),
      control: <Slider value={tuning.pitch} min={-6} max={6} step={0.5} format={signed} onChange={(pitch) => set({ pitch })} />,
    },
    {
      name: t("Volume"),
      description: t("The volume of the voice, compared with the original sound."),
      control: <Slider value={tuning.volume} min={0} max={1.5} step={0.05} format={percent} onChange={(volume) => set({ volume })} />,
    },
    {
      name: t("Pause"),
      description: t("Silence between two spoken lines. Long pauses make the voice fall behind the video."),
      control: (
        <Slider
          value={pauseMs}
          min={0}
          max={1500}
          step={20}
          format={(milliseconds) => t("{milliseconds} ms", { milliseconds })}
          onChange={(next) => void setDubbing({ pauseMs: next })}
        />
      ),
    },
    capabilities?.stability && {
      name: t("Stability"),
      description: t("Low sounds livelier and changes from line to line. High sounds more even."),
      control: <Slider value={tuning.stability} min={0} max={1} step={0.05} format={percent} onChange={(stability) => set({ stability })} />,
    },
    capabilities?.similarity && {
      name: t("Similarity"),
      description: t("How closely the result follows the original recording of the voice."),
      control: <Slider value={tuning.similarity} min={0} max={1} step={0.05} format={percent} onChange={(similarity) => set({ similarity })} />,
    },
    // The provider fills the list only for a voice and a model that know styles.
    styles.length > 0 && {
      name: t("Style##how a voice speaks"),
      description: t("The way of speaking, as far as this voice knows it."),
      control: (
        <Select
          value={tuning.style !== null && styles.includes(tuning.style) ? tuning.style : null}
          onChange={(style) => set({ style })}
          options={[
            { value: null, label: t("Natural") },
            ...styles.map((style) => ({ value: style, label: toWords(style) })),
          ]}
        />
      ),
    },
  ];
  return controls.filter((control) => control !== false && control !== undefined);
}

const isDefault = ({ tuning, pauseMs }: DubbingSettings) =>
  pauseMs === DEFAULT_PAUSE_MS &&
  tuning.speed === DEFAULT_TUNING.speed &&
  tuning.pitch === DEFAULT_TUNING.pitch &&
  tuning.volume === DEFAULT_TUNING.volume &&
  tuning.stability === DEFAULT_TUNING.stability &&
  tuning.similarity === DEFAULT_TUNING.similarity &&
  tuning.style === DEFAULT_TUNING.style;

export interface VoiceControlsProps {
  /** Narrow rows without explanations, for the sidebar. The full version belongs into `<Panel padded={false}>`. */
  compact?: boolean;
  /** Without it: the target language of the settings. */
  language?: string;
}

/**
 * Speed, pitch, volume and pause always work. Stability, similarity and style appear only when the
 * provider of the current voice has them. They count for every voice, and also during a session.
 */
export function VoiceControls({ compact, language: wanted }: VoiceControlsProps) {
  const target = useSettings((settings) => settings.translation.targetLanguage);
  const language = wanted ?? target;
  const [dubbing, setDubbing] = useSection("dubbing");
  const { voice } = useCurrentVoice(language);
  const controls = useControls(language);
  const reset = () => void setDubbing({ tuning: DEFAULT_TUNING, pauseMs: DEFAULT_PAUSE_MS });
  const unchanged = isDefault(dubbing);

  if (compact) {
    return (
      // The names decide how wide their column is, and the sliders of all rows begin at the same place.
      <div className="grid min-w-0 grid-cols-[fit-content(7rem)_minmax(0,1fr)] gap-x-2 gap-y-1">
        {controls.map(({ name, description, control }) => (
          <CompactRow key={name} name={name} description={description}>
            {control}
          </CompactRow>
        ))}
        <div className="col-span-2 mt-1 flex min-w-0 items-center gap-2">
          {voice?.installed && <VoicePreviewButton voice={voice} language={language} />}
          <p className="min-w-0 flex-1 truncate text-ink-2 text-xs">{voice?.installed ? voice.name : ""}</p>
          <IconButton
            icon={RotateCcw}
            label={t("Reset the voice controls")}
            size="sm"
            disabled={unchanged}
            onClick={reset}
            className="-mr-1.5"
          />
        </div>
      </div>
    );
  }
  return (
    <>
      {controls.map(({ name, description, control }) => (
        // All tracks end at the same place, although the numbers have different lengths.
        <SettingRow key={name} label={name} description={description} className="[&_output]:min-w-13!">
          {control}
        </SettingRow>
      ))}
      <div className="flex min-w-0 items-center gap-3 border-line border-t px-5 py-3">
        {voice?.installed ? (
          <>
            <VoicePreviewButton voice={voice} language={language} size="md" />
            <p className="min-w-0 flex-1 truncate text-ink-2 text-xs">
              {t("Hear the result with {name}", { name: voice.name })}
            </p>
          </>
        ) : (
          <p className="min-w-0 flex-1 text-ink-3 text-xs">
            {t("Choose a voice that is ready to use to hear the result.")}
          </p>
        )}
        <Button size="sm" variant="ghost" icon={RotateCcw} disabled={unchanged} onClick={reset}>
          {t("Reset")}
        </Button>
      </div>
    </>
  );
}

function CompactRow({ name, description, children }: { name: string; description: string; children: ReactNode }) {
  const ids = useFieldIds(true, false);
  return (
    <div className="col-span-2 grid min-h-8 grid-cols-subgrid items-center [&_output]:min-w-13!">
      <label id={ids.labelId} htmlFor={ids.id} title={description} className="min-w-17 truncate text-ink-2 text-xs">
        {name}
      </label>
      <span id={ids.helpId} hidden>
        {description}
      </span>
      <FieldProvider ids={ids}>{children}</FieldProvider>
    </div>
  );
}
