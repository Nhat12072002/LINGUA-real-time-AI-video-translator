/** The session controls and the look of the subtitles, as rows of the settings and as fields of a sidebar. */
import { type ReactNode, useState } from "react";
import { CaptureSourcePicker, CaptureSourceSetting } from "@/components/controls/capture-source";
import { ModeControl } from "@/components/controls/mode-control";
import { OverlayControls } from "@/components/controls/overlay-controls";
import { OriginalSoundSetting, OutputDeviceSetting } from "@/components/controls/playback";
import {
  LatencyModeSetting,
  LivePreviewSetting,
  SpeakersSetting,
  VoiceSensitivitySetting,
} from "@/components/controls/recognition";
import { ShortcutRows } from "@/components/controls/shortcut-field";
import { ContextLinesSetting, TranslationStyleSetting } from "@/components/controls/translation";
import { SubtitleAppearance, SubtitleQuickSettings } from "@/components/subtitles/SubtitleAppearance";
import { SubtitleStage } from "@/components/subtitles/SubtitleStage";
import { Panel } from "@/components/ui/panel";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { useSection } from "@/stores/settings";

/** The provider decides which controls of the translation there are. */
function TranslatorSwitch() {
  const [{ service }, setTranslation] = useSection("translation");
  return (
    <SegmentedControl
      label="Translator"
      size="sm"
      value={service.connectionId}
      onChange={(connectionId) => void setTranslation({ service: { connectionId, model: null } })}
      options={[
        { value: "local", label: "Local" },
        { value: "openai", label: "OpenAI" },
      ]}
    />
  );
}

function Rows() {
  return (
    <div className="flex min-w-0 flex-col gap-5">
      <Panel title="Mode" padded={false}>
        <ModeControl />
      </Panel>
      <Panel title="Sound" padded={false}>
        <CaptureSourceSetting />
        <OutputDeviceSetting />
        <OriginalSoundSetting />
      </Panel>
      <Panel title="Recognition and translation" padded={false} actions={<TranslatorSwitch />}>
        <LatencyModeSetting />
        <VoiceSensitivitySetting />
        <LivePreviewSetting />
        <SpeakersSetting />
        <TranslationStyleSetting />
        <ContextLinesSetting />
      </Panel>
      <Panel title="Subtitle window" padded={false}>
        <OverlayControls />
      </Panel>
      <Panel title="Shortcuts" padded={false}>
        <ShortcutRows />
      </Panel>
    </div>
  );
}

const Group = ({ title, children }: { title: string; children: ReactNode }) => (
  <section aria-label={title} className="flex flex-col gap-3.5 border-line border-t pt-4 first:border-t-0 first:pt-0">
    <h3 className="font-semibold">{title}</h3>
    {children}
  </section>
);

function Sidebar() {
  return (
    <aside className="flex flex-col gap-5 rounded-lg border border-line bg-surface p-4">
      <Group title="Mode">
        <ModeControl compact />
      </Group>
      <Group title="Sound">
        <CaptureSourceSetting compact />
        <OutputDeviceSetting compact />
        <OriginalSoundSetting compact />
      </Group>
      <Group title="Subtitles">
        <SubtitleQuickSettings />
      </Group>
      <Group title="Subtitle window">
        <OverlayControls compact />
      </Group>
      <Group title="Advanced">
        <LatencyModeSetting compact />
        <VoiceSensitivitySetting compact />
        <LivePreviewSetting compact />
        <SpeakersSetting compact />
        <TranslationStyleSetting compact />
        <ContextLinesSetting compact />
      </Group>
    </aside>
  );
}

export function ControlsGallery() {
  const [open, setOpen] = useState(true);
  return (
    <div id="controls" className="mx-auto flex max-w-300 flex-col gap-5 px-8 pb-10">
      <header className="flex items-center gap-4">
        <h2 className="font-semibold text-xl">Session controls</h2>
        <CaptureSourcePicker label="Audio source" className="w-64" />
        <SegmentedControl
          label="Shown"
          size="sm"
          value={open ? "controls" : "subtitles"}
          onChange={(value) => setOpen(value === "controls")}
          options={[
            { value: "controls", label: "Controls" },
            { value: "subtitles", label: "Subtitles" },
          ]}
        />
      </header>
      {open ? (
        <div className="grid grid-cols-[minmax(0,1fr)_300px] items-start gap-5">
          <Rows />
          <Sidebar />
        </div>
      ) : (
        <div className="grid grid-cols-2 items-start gap-5">
          <SubtitleAppearance />
          <SubtitleStage className="sticky top-5" />
        </div>
      )}
    </div>
  );
}
