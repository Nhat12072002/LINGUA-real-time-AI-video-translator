import { useMemo } from "react";
import { ChoiceCards } from "@/components/controls/choice-cards";
import { t, tr } from "@/i18n";
import { cn } from "@/lib/cn";
import { showNotice } from "@/lib/notify";
import { sampleLine } from "@/overlay/samples";
import { updateSection, useSettings } from "@/stores/settings";
import type { SubtitleSettings } from "@/types";
import { DEFAULT_SUBTITLES, lookOf, PRESETS, presetOf } from "./appearance";
import { useShownSubtitles } from "./preview";
import { type SubtitleLine, SubtitleView } from "./SubtitleView";
import "./stage.css";

const CUSTOM = "custom";

/** Takes over a finished look. `before` comes back when the user wants to undo it. */
export function applyLook(before: Partial<SubtitleSettings>, change: Partial<SubtitleSettings>, title: string) {
  void updateSection("subtitles", change);
  showNotice(
    { level: "info", title, message: t("The look you had was replaced."), code: null },
    { label: t("Undo"), onClick: () => void updateSection("subtitles", before) },
  );
}

export function choosePreset(before: SubtitleSettings, id: string) {
  const preset = PRESETS.find((other) => other.id === id);
  if (!preset) return;
  if (presetOf(before)) void updateSection("subtitles", preset.look);
  // A size that is changed later must survive the undo.
  else applyLook(lookOf(before), preset.look, t("{preset} is on", { preset: tr(preset.name) }));
}

/** Finished looks as small pictures, drawn by the same component as the subtitle window. */
export function SubtitlePresets({ className }: { className?: string }) {
  const settings = useSettings((all) => all);
  const shown = useShownSubtitles();
  // Both languages show the whole look, also while one of them is switched off.
  const line = useMemo(() => {
    const features = { ...settings.features, originalSubtitles: true, translatedSubtitles: true };
    return sampleLine({ ...settings, features });
  }, [settings]);
  const active = presetOf(shown);
  const pictures = PRESETS.map(({ id, name, look }) => ({
    value: id,
    label: tr(name),
    picture: <Picture line={line} settings={look} />,
  }));
  const own = { value: CUSTOM, label: t("Custom"), picture: <Picture line={line} settings={shown} /> };
  return (
    <ChoiceCards
      label={t("Preset")}
      value={active?.id ?? CUSTOM}
      onChange={(id) => choosePreset(settings.subtitles, id)}
      // "Custom" is a state and not a choice, so it exists only while no preset fits.
      options={active ? pictures : [...pictures, own]}
      bleed
      className={cn("grid-cols-[repeat(auto-fill,minmax(150px,1fr))]", className)}
    />
  );
}

/** Everything but the look is the same in all pictures, so that they can be compared. */
const FRAME = { fontSize: 30, maxLines: 2, maxWidth: 100, align: "center", showSpeakers: false } as const;

function Picture({ line, settings }: { line: SubtitleLine | null; settings: Partial<SubtitleSettings> }) {
  const all = useMemo(() => ({ ...DEFAULT_SUBTITLES, ...settings, ...FRAME }), [settings]);
  return (
    <span aria-hidden className="stage block h-24 w-full p-2" data-scene="dark">
      {line && <SubtitleView lines={[line]} settings={all} scale={0.42} />}
    </span>
  );
}
