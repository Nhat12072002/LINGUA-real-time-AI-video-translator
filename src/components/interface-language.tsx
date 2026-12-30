/** The language of LINGUA itself: the choice, and an offer for people who read another one. */
import { Languages, Monitor } from "lucide-react";
import { useState } from "react";
import { interfaceLanguage, onLanguage, t } from "@/i18n";
import { chosenLanguage, INTERFACE_LANGUAGES, matchLanguage } from "@/i18n/languages";
import { englishName } from "@/i18n/names";
import { onFirstClick } from "@/lib/click";
import { useBackend } from "@/stores/backend";
import { updateSection, useSettings } from "@/stores/settings";
import { Flag } from "./flag";
import { Button } from "./ui/button";
import { Combobox, type ComboboxOption } from "./ui/combobox";

/** Cannot be a language code. */
const LIKE_WINDOWS = "windows";

const find = (code: string | null) => INTERFACE_LANGUAGES.find((language) => language.code === code);

interface InterfaceLanguageSelectProps {
  label?: string;
  className?: string;
  /** Names the language on screen instead of "Like Windows", for a place where nothing says what is chosen here. */
  concrete?: boolean;
  /** Another language draws the window again. This is called when it is about to appear. */
  onShown?: () => void;
}

export function InterfaceLanguageSelect({ label, className, concrete = false, onShown }: InterfaceLanguageSelectProps) {
  const setting = useSettings((settings) => settings.general.interfaceLanguage);
  const languages = useBackend((backend) => backend.languages);

  const options = INTERFACE_LANGUAGES.map(({ code, name, flag }): ComboboxOption => {
    const here = languages.find((language) => language.code === code)?.name;
    return {
      value: code,
      label: name,
      detail: here === name ? undefined : here,
      icon: <Flag country={flag} />,
      keywords: [englishName(code) ?? ""],
    };
  });
  if (!concrete) {
    const windows = find(matchLanguage(navigator.languages));
    options.unshift({ value: LIKE_WINDOWS, label: t("Like Windows"), detail: windows?.name, icon: <Monitor /> });
  }

  function choose(value: string) {
    const next = value === LIKE_WINDOWS ? null : value;
    if (onShown && chosenLanguage(next) !== interfaceLanguage()) {
      const stop = onLanguage(() => {
        stop();
        onShown();
      });
    }
    void updateSection("general", { interfaceLanguage: next });
  }

  return (
    <Combobox
      value={find(setting)?.code ?? (concrete ? interfaceLanguage() : LIKE_WINDOWS)}
      options={options}
      onChange={choose}
      searchLabel={t("Search languages")}
      emptyText={t("No language matches")}
      label={label}
      className={className}
    />
  );
}

/** The languages that the user did not want, with commas. */
const DECLINED = "lingua.declined-language";

/**
 * Whoever wants translations into Vietnamese probably reads Vietnamese. The offer is written in that language, and it is
 * gone for good after a no.
 */
export function LanguageOffer() {
  const setting = useSettings((settings) => settings.general.interfaceLanguage);
  const wanted = find(useSettings((settings) => settings.translation.targetLanguage));
  const [declined, setDeclined] = useState(() => localStorage.getItem(DECLINED)?.split(",") ?? []);
  if (setting !== null || !wanted || wanted.code === interfaceLanguage() || declined.includes(wanted.code)) return null;

  function decline(code: string) {
    const all = [...declined, code];
    localStorage.setItem(DECLINED, all.join(","));
    setDeclined(all);
  }

  return (
    <section
      aria-label={t("Display language")}
      className="flex flex-wrap items-center gap-x-4 gap-y-3 rounded-lg border border-accent/30 bg-accent/8 px-4 py-3"
    >
      <Languages className="size-4.5 shrink-0 text-accent" aria-hidden />
      <p className="min-w-0 flex-1 basis-72 text-pretty font-medium" lang={wanted.code}>
        {wanted.offer}
      </p>
      <div className="flex gap-2">
        <Button size="sm" variant="ghost" onClick={() => decline(wanted.code)}>
          {t("No, thanks")}
        </Button>
        <Button
          size="sm"
          variant="primary"
          lang={wanted.code}
          onClick={onFirstClick(() => void updateSection("general", { interfaceLanguage: wanted.code }))}
        >
          {wanted.accept}
        </Button>
      </div>
    </section>
  );
}
