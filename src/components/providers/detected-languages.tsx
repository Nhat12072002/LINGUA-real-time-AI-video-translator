/** What "Auto detect" means with the chosen recognition. */
import { Caution } from "@/components/controls/setting";
import { Popover } from "@/components/ui/popover";
import { useBackend } from "@/stores/backend";
import { useSettings } from "@/stores/settings";
import { nameSpoken, useDetectedLanguages, useDetectionWarning } from "./language-support";

/** "14 languages", with their names behind it. */
export function DetectedLanguages({ codes }: { codes: readonly string[] }) {
  const names = nameSpoken(codes, useBackend((backend) => backend.languages));
  return (
    <Popover
      label="Languages that LINGUA recognises"
      className="w-80"
      trigger={
        <button
          type="button"
          className="rounded-sm underline decoration-line-strong underline-offset-3 transition-colors duration-150 hover:text-ink"
        >
          {names.length} languages
        </button>
      }
    >
      <p className="mb-1.5 font-medium">LINGUA tells these languages apart</p>
      <p className="select-text text-ink-2 text-xs">{names.join(", ")}</p>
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
      ? "If the language changes, choose “Auto detect”, and LINGUA finds it out by itself."
      : "If the language changes, choose the new one here.";
  }
  if (detected === null) return "LINGUA finds out by itself what is spoken, and notices when it changes.";
  return (
    <>
      LINGUA finds out by itself which of <DetectedLanguages codes={detected} /> is spoken, and notices when it changes.
      Choose any other language yourself.
    </>
  );
}

/** What LINGUA does with the chosen spoken language. It belongs below `LanguagePair`. */
export const SpokenLanguageNote = () => (
  <p className="mt-2 text-pretty text-ink-2 text-xs">
    <Explanation />
  </p>
);
