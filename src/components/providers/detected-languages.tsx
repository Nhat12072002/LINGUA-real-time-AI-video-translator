/** What "Auto detect" means with the chosen recognition. */
import { Caution } from "@/components/controls/setting";
import { Popover } from "@/components/ui/popover";
import { plural, rich, t } from "@/i18n";
import { useBackend } from "@/stores/backend";
import { useSettings } from "@/stores/settings";
import { nameSpoken, useDetectedLanguages, useDetectionWarning } from "./language-support";
import { joinWords } from "./services";

/** "14 languages", with their names behind it. */
export function DetectedLanguages({ codes }: { codes: readonly string[] }) {
  const names = nameSpoken(codes, useBackend((backend) => backend.languages));
  return (
    <Popover
      label={t("Languages that LINGUA recognises")}
      className="w-80"
      trigger={
        <button
          type="button"
          className="rounded-sm underline decoration-line-strong underline-offset-3 transition-colors duration-150 hover:text-ink"
        >
          {plural(names.length, "{count} language", "{count} languages")}
        </button>
      }
    >
      <p className="mb-1.5 font-medium">{t("LINGUA tells these languages apart")}</p>
      <p className="select-text text-ink-2 text-xs">{joinWords(names, "plain")}</p>
    </Popover>
  );
}

function Explanation() {
  const source = useSettings((settings) => settings.recognition.sourceLanguage);
  const detected = useDetectedLanguages();
  const warning = useDetectionWarning();
  if (warning) return <Caution>{warning}</Caution>;
  if (source !== null) {
    return detected === null || detected.includes(source)
      ? t("If the language changes, choose “{option}”, and LINGUA finds it out by itself.", { option: t("Auto detect") })
      : t("If the language changes, choose the new one here.");
  }
  if (detected === null) return t("LINGUA finds out by itself what is spoken, and notices when it changes.");
  return rich(
    "LINGUA finds out by itself which of {languages} is spoken, and notices when it changes. Choose any other language yourself.",
    { languages: <DetectedLanguages codes={detected} /> },
  );
}

/** What LINGUA does with the chosen spoken language. It belongs below `LanguagePair`. */
export const SpokenLanguageNote = () => (
  <p className="mt-2 text-pretty text-ink-2 text-xs">
    <Explanation />
  </p>
);
