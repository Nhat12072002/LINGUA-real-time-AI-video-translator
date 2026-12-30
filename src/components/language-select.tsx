import { Star, WandSparkles } from "lucide-react";
import { type KeyboardEvent, useMemo } from "react";
import { msg, t } from "@/i18n";
import { englishName, inSentence } from "@/i18n/names";
import { cn } from "@/lib/cn";
import { useBackend } from "@/stores/backend";
import { updateSettings, useSettings } from "@/stores/settings";
import type { Language } from "@/types";
import { Flag } from "./flag";
import { Combobox, type ComboboxOption } from "./ui/combobox";
import { Kbd } from "./ui/kbd";

const RECENT_LIMIT = 5;
/** Cannot be a language code. */
const NONE = "none";

export interface LanguageSelectProps {
  /** A LINGUA language code, or `null` for the choice described by `none`. */
  value: string | null;
  onChange: (code: string | null) => void;
  /** Adds a first choice with the value `null`, for example "Auto detect". */
  none?: { label: string; detail?: string };
  /** Codes that can be chosen. The others stay visible as "Not supported". Leave it out when it is not known. */
  supported?: readonly string[];
  label?: string;
  disabled?: boolean;
  className?: string;
}

/** The texts of `none` for a source language. */
export const AUTO_DETECT = { label: msg("Auto detect"), detail: msg("Recognises the language") };

function toggleFavorite(code: string) {
  void updateSettings(({ general }) => {
    const known = general.favoriteLanguages.includes(code);
    const favoriteLanguages = known
      ? general.favoriteLanguages.filter((other) => other !== code)
      : [...general.favoriteLanguages, code];
    return { general: { ...general, favoriteLanguages } };
  });
}

/** Puts a language first among the recent ones. */
export function rememberLanguage(code: string) {
  void updateSettings(({ general }) => {
    const others = general.recentLanguages.filter((other) => other !== code);
    return { general: { ...general, recentLanguages: [code, ...others].slice(0, RECENT_LIMIT) } };
  });
}

/** Chooses a language. Favourites and recent languages come first, and the choice is remembered as recent. */
export function LanguageSelect({
  value,
  onChange,
  none,
  supported,
  label,
  disabled,
  className,
}: LanguageSelectProps) {
  const languages = useBackend((backend) => backend.languages);
  const favorites = useSettings((settings) => settings.general.favoriteLanguages);
  const recent = useSettings((settings) => settings.general.recentLanguages);

  const options = useMemo(() => {
    const byCode = new Map(languages.map((language) => [language.code, language]));
    const toOption = (language: Language, group: string): ComboboxOption => {
      const off = supported !== undefined && !supported.includes(language.code);
      return {
        value: language.code,
        label: language.name,
        detail: off ? t("Not supported") : language.nativeName === language.name ? undefined : language.nativeName,
        icon: <Flag country={language.flag} />,
        keywords: [language.nativeName, englishName(language.code) ?? ""],
        disabled: off,
        group,
      };
    };
    // Every language appears once, in the first group that has it.
    const placed = new Set<string>();
    const pick = (codes: readonly string[], group: string) =>
      codes.flatMap((code) => {
        const language = byCode.get(code);
        if (!language || placed.has(code)) return [];
        placed.add(code);
        return [toOption(language, group)];
      });
    const first: ComboboxOption[] = none ? [{ ...none, value: NONE, icon: <WandSparkles /> }] : [];
    return [
      ...first,
      ...pick(favorites, t("Favourites")),
      ...pick(recent, t("Recent")),
      ...pick([...byCode.keys()], t("All languages")),
    ];
  }, [languages, favorites, recent, none, supported]);

  const onListKeyDown = (event: KeyboardEvent, highlighted: string) => {
    if (!event.ctrlKey || event.key.toLowerCase() !== "d") return;
    event.preventDefault();
    if (highlighted && highlighted !== NONE) toggleFavorite(highlighted);
  };

  return (
    <Combobox
      value={value ?? NONE}
      options={options}
      onChange={(next) => {
        if (next !== NONE) rememberLanguage(next);
        onChange(next === NONE ? null : next);
      }}
      placeholder={value === null ? t("Choose a language") : value}
      searchLabel={t("Search languages")}
      emptyText={t("No language matches")}
      label={label}
      disabled={disabled}
      className={className}
      onListKeyDown={onListKeyDown}
      footer={
        <span className="flex items-center gap-2">
          <Kbd keys="Ctrl+D" /> {t("Add or remove a favourite")}
        </span>
      }
      renderEnd={(option) =>
        option.value !== NONE && (
          <>
            <span className="font-mono text-2xs text-ink-3">{option.value}</span>
            <LanguageStar
              name={inSentence(option.label)}
              active={favorites.includes(option.value)}
              code={option.value}
            />
          </>
        )
      }
    />
  );
}

/** Only for the mouse: with the keyboard the search field keeps the focus and Ctrl+D does the same. */
function LanguageStar({ name, code, active }: { name: string; code: string; active: boolean }) {
  return (
    <button
      type="button"
      tabIndex={-1}
      aria-label={active ? t("Remove {language} from favourites", { language: name }) : t("Add {language} to favourites", { language: name })}
      aria-pressed={active}
      onClick={(event) => {
        // The row around the star would choose the language.
        event.stopPropagation();
        toggleFavorite(code);
      }}
      className={cn(
        "-mr-1 flex size-6 items-center justify-center rounded-sm text-ink-3 transition-[color,opacity] duration-150 hover:text-warning",
        active ? "text-warning" : "opacity-0 group-hover:opacity-100 group-data-[selected=true]:opacity-100",
      )}
    >
      <Star className={cn("size-3.5", active && "fill-current")} aria-hidden />
    </button>
  );
}
