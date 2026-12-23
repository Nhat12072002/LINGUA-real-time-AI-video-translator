/** The voice parts at the sizes where the pages use them: `?gallery=voices&scenario=voices-many&part=library`. */
import { type ReactNode, useState } from "react";
import { createRoot } from "react-dom/client";
import { Panel, SettingRow } from "@/components/ui/panel";
import { Toaster } from "@/components/ui/toaster";
import { TooltipProvider } from "@/components/ui/tooltip";
import { SpeakerVoices } from "@/components/voices/speaker-voices";
import { VoiceComparison } from "@/components/voices/voice-comparison";
import { VoiceControls } from "@/components/voices/voice-controls";
import { VoiceLibrary } from "@/components/voices/voice-library";
import { LanguageVoicePicker } from "@/components/voices/voice-picker";
import { VoiceRow } from "@/components/voices/voice-row";
import { followTheme } from "@/lib/theme";
import { start } from "@/stores/start";
import { useVoices, voiceKey } from "@/stores/voices";
import type { VoiceRef } from "@/types";

/** As wide as the settings in the sidebar of the Live Translator. */
const Sidebar = ({ title, children }: { title: string; children: ReactNode }) => (
  <Panel title={title} className="w-75">
    {children}
  </Panel>
);

function Favorites() {
  const { voices } = useVoices();
  return voices
    ?.filter((voice) => voice.favorite)
    .slice(0, 5)
    .map((voice) => <VoiceRow key={voiceKey(voice)} voice={voice} language="vi" />);
}

function Comparison() {
  const [voices, setVoices] = useState<VoiceRef[]>([
    { connectionId: "local", voiceId: "F1" },
    { connectionId: "elevenlabs", voiceId: "xK9d" },
    { connectionId: "openai", voiceId: "onyx" },
  ]);
  return <VoiceComparison voices={voices} onChange={setVoices} language="vi" />;
}

function Parts() {
  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto flex max-w-300 items-start gap-5 p-8">
        <div className="flex min-w-0 flex-1 flex-col gap-5">
          <Panel title="Voice" padded={false}>
            <SettingRow label="Voice for Vietnamese" description="Speaks the translation of every line.">
              <LanguageVoicePicker preview={false} />
            </SettingRow>
            <VoiceControls />
          </Panel>
          <Panel title="Speakers">
            <SpeakerVoices />
          </Panel>
          <Panel title="Comparison">
            <Comparison />
          </Panel>
        </div>
        <div className="flex shrink-0 flex-col gap-5">
          <Sidebar title="Voice">
            <div className="flex flex-col gap-4">
              <LanguageVoicePicker label="Voice" preview={false} />
              <VoiceControls compact />
            </div>
          </Sidebar>
          <Sidebar title="Speakers">
            <SpeakerVoices />
          </Sidebar>
          <Sidebar title="Favourite voices">
            <Favorites />
          </Sidebar>
        </div>
      </div>
    </div>
  );
}

export async function showVoices(part: string | null) {
  followTheme();
  await start();
  const root = document.getElementById("root");
  if (!root) return;
  createRoot(root).render(
    <TooltipProvider>
      {part === "library" ? (
        <div className="h-full px-8 py-6">
          <VoiceLibrary />
        </div>
      ) : (
        <Parts />
      )}
      <Toaster />
    </TooltipProvider>,
  );
}
