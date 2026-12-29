import { Blocks } from "lucide-react";
import { useRef, useState } from "react";
import { Page } from "@/components/page";
import { Button } from "@/components/ui/button";
import { Panel } from "@/components/ui/panel";
import { SpeakerVoices } from "@/components/voices/speaker-voices";
import { VoiceControls } from "@/components/voices/voice-controls";
import { VoiceLibrary } from "@/components/voices/voice-library";
import { t } from "@/i18n";
import { navigate } from "@/stores/router";
import { useSession } from "@/stores/session";
import { useSettings } from "@/stores/settings";
import { useVoices } from "@/stores/voices";
import { ChosenVoices } from "./chosen-voices";
import { CurrentVoice } from "./current-voice";
import { WindowsVoices } from "./windows-voices";

export default function VoicesPage() {
  const target = useSettings((settings) => settings.translation.targetLanguage);
  const [picked, setPicked] = useState<string | null>();
  const shown = picked === undefined ? target : picked;
  const language = shown ?? target;
  const { voices, error } = useVoices();
  // Without a list there is nothing to choose, and the library says what to do.
  const hasChoice = voices ? voices.length > 0 : !error;
  return (
    <Page
      title={t("Voice Library")}
      description={t("Listen to voices, compare them and choose who speaks your translation.")}
      actions={
        hasChoice && (
          <Button icon={Blocks} onClick={() => navigate({ page: "settings", section: "speech" })}>
            {t("Voice providers")}
          </Button>
        )
      }
      layout="fill"
      className="flex gap-5"
    >
      <div className="min-w-0 flex-1">
        <VoiceLibrary shownLanguage={shown} onShownLanguageChange={setPicked} />
      </div>
      {hasChoice && <Sidebar language={language} onShowLanguage={setPicked} />}
    </Page>
  );
}

function Sidebar({ language, onShowLanguage }: { language: string; onShowLanguage: (language: string) => void }) {
  const { running } = useSession();
  const voiceOn = useSettings((settings) => settings.features.voice);
  const identify = useSettings((settings) => settings.recognition.identifySpeakers);
  const showSpeakers = running && voiceOn && identify;
  const aside = useRef<HTMLElement>(null);
  const show = (next: string) => {
    onShowLanguage(next);
    // The button that was pressed disappears, and the voice of the language stands at the top.
    aside.current?.focus({ preventScroll: true });
    aside.current?.scrollTo({ top: 0 });
  };
  return (
    <aside
      ref={aside}
      tabIndex={-1}
      aria-label={t("Your voices")}
      className="-mr-3 flex w-71 shrink-0 flex-col gap-4 overflow-y-auto rounded-lg pr-3 min-[1120px]:w-78 *:shrink-0"
    >
      <CurrentVoice language={language} onShowLanguage={show} speakersShown={showSpeakers} />
      {showSpeakers && (
        <Panel title={t("Speakers of this session")}>
          <SpeakerVoices />
        </Panel>
      )}
      <Panel title={t("Voice controls")} description={t("They count for every voice.")}>
        <VoiceControls compact language={language} />
      </Panel>
      <ChosenVoices shown={language} onShowLanguage={show} />
      <WindowsVoices />
    </aside>
  );
}
