import { SpeakersSetting } from "@/components/controls/recognition";
import { CapabilityMatrix } from "@/components/providers/capability-matrix";
import { ServiceChoice } from "@/components/providers/service-choice";
import { useLocalModels } from "@/components/models/store";
import { Panel } from "@/components/ui/panel";
import { ModelDownload } from "@/components/voices/model-download";
import { t } from "@/i18n";
import { useSettings } from "@/stores/settings";
import { Column } from "./column";
import { SeeAlso } from "./see-also";

/** Without this model the switch above has no effect. */
function MissingSpeakerModel() {
  const wanted = useSettings((settings) => settings.recognition.identifySpeakers);
  const { models } = useLocalModels();
  const model = models?.find(({ kind }) => kind === "speaker_identification");
  if (!wanted || !model || model.installed) return null;
  return (
    <div className="flex flex-wrap items-center gap-x-6 gap-y-3 border-line border-t px-5 py-3.5">
      <p className="min-w-0 flex-1 basis-60 text-pretty text-warning text-xs">
        {t("This needs a small model that is not installed yet. Until then, all lines belong to one speaker.")}
      </p>
      <ModelDownload modelId={model.id} className="w-56" />
    </div>
  );
}

export function RecognitionSection() {
  return (
    <Column>
      <Panel title={t("Who recognises speech")} padded={false}>
        <ServiceChoice service="recognition" />
      </Panel>
      <Panel title={t("Speakers")} padded={false}>
        <SpeakersSetting />
        <MissingSpeakerModel />
      </Panel>
      <SeeAlso labels={["Languages", "Models on this computer", "Speed or accuracy", "Live preview", "Voice sensitivity"]} />
      <Panel title={t("Compare recognition providers")}>
        <CapabilityMatrix service="recognition" />
      </Panel>
    </Column>
  );
}
