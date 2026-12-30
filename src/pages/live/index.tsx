import { PanelRight, Play, Square } from "lucide-react";
import { useRef } from "react";
import { SpeedOffer } from "@/components/models/speed-offer";
import { Page } from "@/components/page";
import type { TranscriptHandle } from "@/components/transcript/transcript-list";
import { Button, IconButton } from "@/components/ui/button";
import { Tooltip } from "@/components/ui/tooltip";
import { AiVoiceNote } from "@/components/voices/ai-voice-note";
import { t } from "@/i18n";
import { onFirstClick } from "@/lib/click";
import { cn } from "@/lib/cn";
import { useBackend } from "@/stores/backend";
import { useSession } from "@/stores/session";
import { useSettings } from "@/stores/settings";
import { useSetup } from "@/stores/setup";
import { Dialogue } from "./dialogue";
import { HiddenSubtitles } from "./hidden-subtitles";
import { Needs } from "./needs";
import { NothingToTranslate } from "./nothing-to-translate";
import { Performance } from "./performance";
import { Problems } from "./problems";
import { Sidebar } from "./sidebar";
import { useSidebar } from "./sidebar-state";
import { useSound } from "./sound";
import { Stage, useStartKeys } from "./stage";
import { Timeline } from "./timeline";
import { Toolbar } from "./toolbar";

export default function LivePage() {
  const { running, active } = useSession();
  const { missing } = useSetup();
  const sound = useSound(running);
  const { isOpen, toggle } = useSidebar();
  const isEmpty = useBackend((backend) => backend.lineIds.length === 0);
  const hasVoice = useSettings((settings) => settings.features.voice);
  const transcript = useRef<TranscriptHandle>(null);
  // A dialogue that is already there is worth more room than the way to the next one.
  const showsNeeds = !active && isEmpty && missing.length > 0;
  return (
    <div className="flex h-full">
      <div className="min-w-0 flex-1">
        <Page
          layout="fill"
          title={t("Live Translator")}
          description={t("Translates what you hear, while you watch.")}
          className="flex flex-col gap-3"
          actions={
            <>
              <IconButton
                icon={PanelRight}
                label={isOpen ? t("Hide the controls") : t("Show the controls")}
                pressed={isOpen}
                className={isOpen ? "bg-hover text-ink" : undefined}
                onClick={toggle}
              />
              <StartButton />
            </>
          }
        >
          <Toolbar showMode={!isOpen} />
          <Stage sound={sound} />
          <Problems sound={sound} showNeeds={!showsNeeds} />
          <HiddenSubtitles />
          <NothingToTranslate />
          {!active && <SpeedOffer className="shrink-0" />}
          {showsNeeds ? <Needs /> : <Dialogue sound={sound} transcript={transcript} />}
          <Timeline onGoTo={(id) => transcript.current?.goTo(id)} />
          <Performance />
          {hasVoice && !isOpen && <AiVoiceNote className="shrink-0" />}
        </Page>
      </div>
      {isOpen && <Sidebar />}
    </div>
  );
}

/** As wide as its longest text, so that no other button moves under the mouse when the text changes. */
const START_WIDTH = "min-w-45";

function StartButton() {
  const { starting, stopping, active, start, stop } = useSession();
  const { missing } = useSetup();
  const keys = useStartKeys();
  if (!active) {
    return (
      <Tooltip label={keys && t("Start")} shortcut={keys}>
        {/* The page says what is missing. */}
        <Button
          variant="primary"
          size="lg"
          icon={Play}
          disabled={missing.length > 0}
          className={START_WIDTH}
          onClick={onFirstClick(() => void start())}
        >
          {t("Start translating")}
        </Button>
      </Tooltip>
    );
  }
  return (
    <Tooltip label={keys && (starting ? t("Cancel") : t("Stop"))} shortcut={keys}>
      <Button
        variant={starting ? "secondary" : "danger"}
        size="lg"
        icon={starting ? undefined : Square}
        busy={stopping}
        className={cn(START_WIDTH, !stopping && "[&_svg]:size-3.5 [&_svg]:fill-current")}
        onClick={onFirstClick(() => void stop())}
      >
        {starting ? t("Cancel") : stopping ? t("Stopping") : t("Stop")}
      </Button>
    </Tooltip>
  );
}
