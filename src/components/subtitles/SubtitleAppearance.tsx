import { RotateCcw } from "lucide-react";
import { Setting } from "@/components/controls/setting";
import { Button } from "@/components/ui/button";
import { Panel } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import { t, tr } from "@/i18n";
import { cn } from "@/lib/cn";
import { navigate } from "@/stores/router";
import { DEFAULT_SUBTITLES, isDefault, PRESETS, presetOf } from "./appearance";
import {
  AlignSetting,
  BackgroundOpacitySetting,
  ColorSetting,
  DelaySetting,
  FontSetting,
  FontSizeSetting,
  HoldSetting,
  LinesSetting,
  OrderSetting,
  OutlineWidthSetting,
  SpeakerNamesSetting,
  useSubtitles,
  WeightSetting,
  WidthSetting,
} from "./fields";
import { applyLook, choosePreset, SubtitlePresets } from "./SubtitlePresets";

/** Everything about the look of the subtitles, in panels. Put `SubtitleStage` next to it. */
export function SubtitleAppearance({ className }: { className?: string }) {
  return (
    <div className={cn("flex min-w-0 flex-col gap-5", className)}>
      <Panel title={t("Style")} actions={<ResetButton />}>
        <SubtitlePresets />
      </Panel>
      <Panel title={t("Text")} padded={false}>
        <FontSizeSetting />
        <FontSetting />
        <WeightSetting />
        <ColorSetting name="textColor" />
        <ColorSetting name="originalColor" />
      </Panel>
      <Panel title={t("Outline and background")} padded={false}>
        <OutlineWidthSetting />
        <ColorSetting name="outlineColor" />
        <BackgroundOpacitySetting />
        <ColorSetting name="backgroundColor" />
      </Panel>
      <Panel title={t("Layout")} padded={false}>
        <OrderSetting />
        <AlignSetting />
        <WidthSetting />
        <LinesSetting />
        <SpeakerNamesSetting />
      </Panel>
      <Panel title={t("Timing")} padded={false}>
        <DelaySetting />
        <HoldSetting />
      </Panel>
    </div>
  );
}

function ResetButton() {
  const [subtitles] = useSubtitles();
  return (
    <Button
      size="sm"
      variant="ghost"
      icon={RotateCcw}
      disabled={isDefault(subtitles)}
      onClick={() => applyLook(subtitles, DEFAULT_SUBTITLES, t("The default look is back"))}
    >
      {t("Reset to default")}
    </Button>
  );
}

const CUSTOM = "custom";

/** What people change most often while they watch, for a narrow sidebar. */
export function SubtitleQuickSettings() {
  const [subtitles] = useSubtitles();
  const presets = PRESETS.map(({ id, name }) => ({ value: id, label: tr(name) }));
  const active = presetOf(subtitles);
  return (
    <>
      <Setting compact label={t("Style")}>
        <Select
          value={active?.id ?? CUSTOM}
          options={active ? presets : [{ value: CUSTOM, label: t("Custom") }, ...presets]}
          onChange={(id) => choosePreset(subtitles, id)}
        />
      </Setting>
      <FontSizeSetting compact />
      <BackgroundOpacitySetting compact />
      <OrderSetting compact />
      <SpeakerNamesSetting compact />
      <DelaySetting compact />
      <Button size="sm" onClick={() => navigate({ page: "settings", section: "subtitles" })} className="self-start">
        {t("All subtitle settings")}
      </Button>
    </>
  );
}
