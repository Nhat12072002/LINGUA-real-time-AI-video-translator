import { FolderOpen, HardDrive } from "lucide-react";
import { Button } from "@/components/ui/button";
import { ErrorNotice } from "@/components/ui/error-notice";
import { Panel } from "@/components/ui/panel";
import { Skeleton } from "@/components/ui/progress";
import { type Message, msg, plural, t, tr } from "@/i18n";
import { formatBytes } from "@/lib/format";
import { ipc } from "@/lib/ipc";
import { showError } from "@/lib/notify";
import type { LocalModel, LocalModelKind } from "@/types";
import { MODEL_JOBS, totalSize } from "./describe";
import { LanguagePacks } from "./language-packs";
import { ModelRow } from "./model-row";
import { useLocalModels } from "./store";

const GROUPS: { kind: LocalModelKind; description: Message }[] = [
  {
    kind: "recognition",
    description: msg("Turns what is said into text. With several models, LINGUA takes the best one for the language."),
  },
  {
    kind: "instant_text",
    description: msg(
      "Writes the words down while they are spoken. The speech recognition above then goes over every finished line.",
    ),
  },
  {
    kind: "translation",
    description: msg("Turns the text into your language, with an eye on the whole conversation."),
  },
  {
    kind: "quick_translation",
    description: msg(
      "Small packs that translate while somebody is still speaking. Each one joins its language with English, and two together translate between their languages, except between Simplified and Traditional Chinese.",
    ),
  },
  { kind: "voice", description: msg("Speak the translation when the translated voice is on.") },
  {
    kind: "speaker_identification",
    description: msg("Lets every person in a film have a colour and a voice of their own."),
  },
];

/** Recommended models first, the rest in the order of the catalogue. */
const byRecommendation = (a: LocalModel, b: LocalModel) => Number(b.recommended) - Number(a.recommended);

function Summary({ models }: { models: readonly LocalModel[] }) {
  const installed = models.filter((model) => model.installed);
  return (
    <div className="flex flex-wrap items-center gap-x-4 gap-y-3">
      <HardDrive className="size-4 shrink-0 text-ink-2" aria-hidden />
      <div className="min-w-0 flex-1 basis-72">
        <p className="font-medium">
          {installed.length === 0
            ? t("No model is installed yet")
            : plural(
                installed.length,
                "{count} model installed, {size} on your disk",
                "{count} models installed, {size} on your disk",
                { size: formatBytes(totalSize(installed)) },
              )}
        </p>
        <p className="text-ink-2 text-xs">
          {t(
            "Models work without an account and without internet. Speed and quality were compared on a 6-core laptop without a graphics card.",
          )}
        </p>
      </div>
      <Button size="sm" icon={FolderOpen} onClick={() => void ipc.openFolder("models").catch(showError)}>
        {t("Open folder")}
      </Button>
    </div>
  );
}

/** Appears only when loading takes longer than a moment. */
const Loading = () => (
  <div role="status" className="fade-in-0 fill-mode-backwards flex animate-in flex-col gap-5 delay-300">
    <span className="sr-only">{t("Loading the models")}</span>
    <Skeleton className="h-10" />
    <Skeleton className="h-64 rounded-lg" />
    <Skeleton className="h-36 rounded-lg" />
  </div>
);

/** All models that can run on this computer, grouped by job: download, progress, delete. */
export function LocalModels() {
  const { models, error, reload } = useLocalModels();
  if (models === null) return error ? <ErrorNotice error={error} onRetry={() => void reload()} /> : <Loading />;
  return (
    <div className="flex flex-col gap-5">
      <Summary models={models} />
      {GROUPS.map(({ kind, description }) => {
        const group = models.filter((model) => model.kind === kind).sort(byRecommendation);
        if (group.length === 0) return null;
        return (
          <Panel key={kind} title={tr(MODEL_JOBS[kind])} description={tr(description)} padded={false}>
            {kind === "quick_translation" ? (
              <LanguagePacks packs={group} />
            ) : (
              <ul>
                {group.map((model) => (
                  <ModelRow key={model.id} model={model} />
                ))}
              </ul>
            )}
          </Panel>
        );
      })}
    </div>
  );
}
