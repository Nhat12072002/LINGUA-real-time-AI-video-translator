import { ArrowLeft, ArrowRight, Play } from "lucide-react";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { InterfaceLanguageSelect } from "@/components/interface-language";
import { useModelSet } from "@/components/models/download-panel";
import { connectionName, joinWords } from "@/components/providers/services";
import { Page } from "@/components/page";
import { Button } from "@/components/ui/button";
import { t } from "@/i18n";
import { languagePair } from "@/i18n/names";
import { onFirstClick } from "@/lib/click";
import { useBackend } from "@/stores/backend";
import { useLanguage } from "@/stores/hooks";
import { navigate, resetRouter, type Route } from "@/stores/router";
import { useSession } from "@/stores/session";
import { updateSection, useSettings } from "@/stores/settings";
import { useSetup } from "@/stores/setup";
import type { ServiceState } from "@/types";
import { LanguagesStep } from "./languages-step";
import { usePlace } from "./place";
import { PlaceStep } from "./place-step";
import { ReadyStep } from "./ready-step";
import { Step } from "./step";
import { DownloadNote, type StepEntry, StepList } from "./step-list";
import { VoiceStep } from "./voice-step";
import { useModelArrives, useWantedModels } from "./wanted-models";

const STEPS = ["languages", "place", "voice", "ready"] as const;
type StepName = (typeof STEPS)[number];

/** Whoever opens the setup again because something is missing should see that at once. */
const firstStep = (setupDone: boolean, ready: boolean): StepName => (setupDone && !ready ? "place" : "languages");

/** Another display language draws the whole window again. The choice stands on the first step, and so it stays there. */
let languageChanged = false;

export default function SetupPage() {
  const setupDone = useSettings((settings) => settings.general.setupDone);
  const { ready, missing, status } = useSetup();
  const { active, start } = useSession();
  const [step, setStep] = useState<StepName>(() =>
    languageChanged ? "languages" : firstStep(setupDone, status === null || ready),
  );
  const [moved, setMoved] = useState(false);
  const place = usePlace();
  const wanted = useWantedModels();
  const models = [...wanted.models, ...wanted.extras];
  const { sum } = useModelSet(models);
  const arrives = useArrives();
  const content = useRef<HTMLDivElement>(null);
  const summaries = useSummaries();

  useEffect(() => {
    languageChanged = false;
  }, []);
  useEffect(() => {
    if (content.current) content.current.scrollTop = 0;
  }, [step]);

  function open(next: StepName) {
    setMoved(true);
    setStep(next);
  }

  /** Nothing waits for the answer: every choice is saved already, and only this visit ends here. */
  function leave(route: Route) {
    if (setupDone) return navigate(route);
    void updateSection("general", { setupDone: true });
    resetRouter(route);
  }

  function translate() {
    leave({ page: "live" });
    void start();
  }

  const position = STEPS.indexOf(step);
  const [back, next] = [STEPS[position - 1], STEPS[position + 1]];
  const canStart = ready && !active;
  const loading = missing.length > 0 && missing.every(arrives);
  const showsDownload = step === "ready" || (step === "place" && place.place === "local");
  const waiting = sum.active > 0 ? [] : missing.filter((state) => state.missingModels.length > 0);
  // Whatever makes LINGUA ready is the main action. "Continue" and "Go to the dashboard" then step back.
  const hasMainAction =
    step === "place"
      ? place.place === "local"
        ? waiting.length > 0
        : // The lists of the accounts leave the voice to its own step.
          place.accounts.length === 0 || waiting.some((state) => state.service !== "speech")
      : step === "ready" && (canStart || waiting.length > 0);

  const texts: Record<StepName, { title: string; description: ReactNode }> = {
    languages: {
      title: t("What should LINGUA translate?"),
      description: t(
        "LINGUA listens to the sound of this computer and shows the translation above the video, in every browser and every player.",
      ),
    },
    place: {
      title: t("Where should LINGUA work?"),
      description: t("Most people start with this computer. You can change it at any time in the settings."),
    },
    voice: {
      title: t("Do you want to hear the translation?"),
      description: t("Subtitles are enough for many people. The voice is an extra, and you can add it later."),
    },
    ready: readyTexts({ ready, active, loading, missing: missing.length }),
  };

  const entries: StepEntry<StepName>[] = [
    { id: "languages", label: t("Languages"), summary: summaries.languages },
    {
      id: "place",
      label: t("Where it works"),
      ...summarize(missing.filter((state) => state.service !== "speech"), arrives, summaries.providers),
    },
    {
      id: "voice",
      label: t("Voice"),
      ...summarize(missing.filter((state) => state.service === "speech"), arrives, summaries.voice),
    },
    { id: "ready", label: t("Good to know"), summary: t("Shortcuts and privacy") },
  ];

  return (
    <Page
      layout="fill"
      title={setupDone ? t("Setup") : t("Welcome to LINGUA")}
      description={
        setupDone
          ? t("Every choice counts at once. You can leave whenever you want.")
          : t("Four short steps, and you can skip each of them.")
      }
      actions={
        <>
          {step === "languages" && (
            <InterfaceLanguageSelect
              concrete
              label={t("Display language")}
              className="w-48"
              onShown={() => {
                languageChanged = true;
              }}
            />
          )}
          {!setupDone && next && (
            <Button variant="ghost" onClick={() => leave({ page: "dashboard" })}>
              {ready ? t("Skip the rest") : t("Set up later")}
            </Button>
          )}
        </>
      }
      className="flex gap-8"
    >
      <aside className="-ml-2.5 flex w-56 shrink-0 flex-col gap-6">
        <StepList steps={entries} current={step} onChange={open} />
        {!showsDownload && <DownloadNote models={models} />}
      </aside>
      <div className="-mr-8 -mb-6 flex min-w-0 flex-1 flex-col">
        <div ref={content} className="min-h-0 flex-1 overflow-y-auto pr-8 pb-6 pl-1">
          <Step key={step} takesFocus={moved} {...texts[step]}>
            {step === "languages" && <LanguagesStep />}
            {step === "place" && <PlaceStep control={place} wanted={wanted} />}
            {step === "voice" && <VoiceStep />}
            {step === "ready" && <ReadyStep wanted={wanted} />}
          </Step>
        </div>
        <footer className="flex shrink-0 items-center gap-2 border-line border-t py-4 pr-8 pl-1">
          {back && (
            <Button variant="ghost" icon={ArrowLeft} className="-ml-3.5" onClick={onFirstClick(() => open(back))}>
              {t("Back")}
            </Button>
          )}
          <span className="flex-1" />
          {next ? (
            <>
              {canStart && (
                <Button icon={Play} onClick={translate}>
                  {t("Start translating")}
                </Button>
              )}
              <Button variant={hasMainAction ? "secondary" : "primary"} onClick={onFirstClick(() => open(next))}>
                {t("Continue")}
                <ArrowRight aria-hidden />
              </Button>
            </>
          ) : (
            <>
              <Button variant={hasMainAction ? "secondary" : "primary"} onClick={() => leave({ page: "dashboard" })}>
                {t("Go to the dashboard")}
              </Button>
              {canStart && (
                <Button variant="primary" icon={Play} onClick={translate}>
                  {t("Start translating")}
                </Button>
              )}
            </>
          )}
        </footer>
      </div>
    </Page>
  );
}

type Arrives = (state: ServiceState) => boolean;

/** Whether a service lacks nothing but models, and all of them are on their way. */
function useArrives(): Arrives {
  const modelArrives = useModelArrives();
  return ({ missingModels }) => missingModels.length > 0 && missingModels.every(modelArrives);
}

function readyTexts({ ready, active, loading, missing }: { ready: boolean; active: boolean; loading: boolean; missing: number }) {
  if (active) {
    return { title: t("LINGUA is translating"), description: t("Play a video. Your changes here count at once.") };
  }
  if (ready) {
    return {
      title: t("Everything is ready"),
      description: t("Start translating, then play a video in your browser or in a player."),
    };
  }
  if (loading) {
    return {
      title: t("Almost ready"),
      description: t(
        "You can start as soon as the download has finished. Look around meanwhile, it goes on in the background.",
      ),
    };
  }
  if (missing > 0) {
    return {
      title: t("Something is still missing"),
      description: t("LINGUA cannot translate before this is done. You can also do it later."),
    };
  }
  return { title: t("Good to know"), description: t("What helps you while you watch.") };
}

/** What is chosen in a step, or what it still needs. */
function summarize(missing: readonly ServiceState[], arrives: Arrives, choice: string) {
  if (missing.length === 0) return { summary: choice };
  if (missing.every(arrives)) return { summary: t("Downloading") };
  const onlyModels = missing.every((state) => state.missingModels.length > 0);
  return { summary: onlyModels ? t("Needs a download") : t("Needs your attention"), open: true };
}

/** The choices in a few words, for the list of steps. */
function useSummaries() {
  const source = useLanguage(useSettings((settings) => settings.recognition.sourceLanguage));
  const code = useSettings((settings) => settings.translation.targetLanguage);
  const target = useLanguage(code)?.name ?? code;
  const voice = useSettings((settings) => settings.features.voice);
  const recognizer = useSettings((settings) => settings.recognition.service.connectionId);
  const translator = useSettings((settings) => settings.translation.service.connectionId);
  const connections = useBackend((backend) => backend.connections);
  const used = [recognizer, translator].flatMap((id) => connections.find((entry) => entry.id === id) ?? []);
  return {
    languages: languagePair(source?.name ?? null, target),
    providers: joinWords([...new Set(used.map(connectionName))]),
    voice: voice ? t("On##the voice") : t("Off##the voice"),
  };
}
