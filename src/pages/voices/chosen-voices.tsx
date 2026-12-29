import { Flag } from "@/components/flag";
import { Panel } from "@/components/ui/panel";
import { t } from "@/i18n";
import { useBackend } from "@/stores/backend";
import { useSettings } from "@/stores/settings";
import { findVoice, useVoices } from "@/stores/voices";

/** The voices that the user has chosen for other languages, with the way to each of them. */
export function ChosenVoices({ shown, onShowLanguage }: { shown: string; onShowLanguage: (language: string) => void }) {
  const chosen = useSettings((settings) => settings.dubbing.voices);
  const languages = useBackend((backend) => backend.languages);
  const { voices } = useVoices();
  const others = languages.flatMap((language) => {
    const voice = chosen[language.code];
    return voice && language.code !== shown ? [{ language, name: findVoice(voices, voice)?.name ?? voice.voiceId }] : [];
  });
  if (others.length === 0) return null;
  return (
    <Panel title={t("Other languages")} padded={false}>
      <ul className="p-1.5">
        {others.map(({ language, name }) => (
          <li key={language.code}>
            <button
              type="button"
              onClick={() => onShowLanguage(language.code)}
              className="flex h-8.5 w-full items-center gap-2.5 rounded-md px-3.5 text-left transition-colors duration-150 hover:bg-hover"
            >
              <Flag country={language.flag} />
              <span className="shrink-0">{language.name}</span>
              <span className="min-w-0 flex-1 truncate text-right text-ink-2 text-xs">{name}</span>
            </button>
          </li>
        ))}
      </ul>
    </Panel>
  );
}
