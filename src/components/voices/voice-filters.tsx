import { ListFilter, Star } from "lucide-react";
import { type ReactNode, useMemo } from "react";
import { LanguageSelect } from "@/components/language-select";
import { connectionName } from "@/components/providers/services";
import { Button } from "@/components/ui/button";
import { SearchInput } from "@/components/ui/input";
import { Popover } from "@/components/ui/popover";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { plural, t } from "@/i18n";
import { cn } from "@/lib/cn";
import { formatNumber } from "@/lib/format";
import { useBackend } from "@/stores/backend";
import type { Voice } from "@/types";
import { ageName, genderName, toWords } from "./describe";
import { choicesOf, type VoiceFilter } from "./filter";

export interface VoiceFiltersProps {
  /** All voices, so that only facts are offered that occur. */
  voices: readonly Voice[];
  value: VoiceFilter;
  onChange: (filter: VoiceFilter) => void;
  className?: string;
}

/** The filters inside the popover, back to the start. */
const MORE = {
  connectionId: null,
  gender: null,
  age: null,
  accent: null,
  traits: [],
  available: false,
} satisfies Partial<VoiceFilter>;

/** Search, language and favourites are always visible. The rest is behind one button that counts what is active. */
export function VoiceFilters({ voices, value, onChange, className }: VoiceFiltersProps) {
  const connections = useBackend((backend) => backend.connections);
  const change = (part: Partial<VoiceFilter>) => onChange({ ...value, ...part });
  const anyLanguage = useMemo(() => ({ label: t("Any language") }), []);
  const spoken = useMemo(() => {
    // One voice that speaks every language of its model is enough to make the answer unknown.
    if (voices.length === 0 || voices.some(({ languages }) => languages.length === 0)) return undefined;
    return [...new Set(voices.flatMap(({ languages }) => languages))];
  }, [voices]);
  // An accent belongs to a language, and a trait that no Thai voice has is no choice for Thai.
  const choices = useMemo(() => {
    const { language } = value;
    return choicesOf(language === null ? voices : voices.filter((v) => v.languages.length === 0 || v.languages.includes(language)));
  }, [voices, value.language]);
  const { connectionId, gender, age, accent, traits, available } = value;
  const count = [connectionId, gender, age, accent].filter((part) => part !== null).length + traits.length + Number(available);

  return (
    <div role="search" aria-label={t("Voices")} className={cn("flex min-w-0 flex-wrap items-center gap-2", className)}>
      <SearchInput
        label={t("Search voices")}
        value={value.query}
        onChange={(query) => change({ query })}
        className="min-w-36 flex-1"
      />
      <LanguageSelect
        label={t("Language of the voices")}
        value={value.language}
        onChange={(language) => change({ language, accent: null })}
        none={anyLanguage}
        supported={spoken}
        className="w-40 min-[1120px]:w-48"
      />
      <Button
        icon={Star}
        aria-pressed={value.favorites}
        onClick={() => change({ favorites: !value.favorites })}
        className={cn(value.favorites && "border-accent/60 bg-accent/14 text-accent hover:bg-accent/20 [&_svg]:fill-current")}
      >
        {t("Favourites")}
      </Button>
      <Popover
        label={t("Filters")}
        align="end"
        className="w-84"
        trigger={
          <Button icon={ListFilter} className={cn(count > 0 && "border-accent/60 bg-accent/14 text-accent hover:bg-accent/20")}>
            {t("Filters")}
            {count > 0 && (
              <>
                <span className="tabular-nums" aria-hidden>
                  {formatNumber(count)}
                </span>
                <span className="sr-only">{plural(count, "{count} active", "{count} active")}</span>
              </>
            )}
          </Button>
        }
      >
        <div className="flex flex-col gap-4">
          {/* Every voice has a provider, but not every one states its gender, age or accent: there one value already leaves voices out. */}
          {choices.connectionIds.length > 1 && (
            <Row label={t("Provider")}>
              <Select
                label={t("Provider")}
                value={connectionId}
                onChange={(next) => change({ connectionId: next })}
                options={[
                  { value: null, label: t("All providers") },
                  ...connections
                    .filter(({ id }) => choices.connectionIds.includes(id))
                    .map((connection) => ({ value: connection.id, label: connectionName(connection) })),
                ]}
              />
            </Row>
          )}
          {choices.genders.length > 0 && (
            <Row label={t("Voice##of a woman or a man")}>
              <Select
                label={t("Voice##of a woman or a man")}
                value={gender}
                onChange={(next) => change({ gender: next })}
                options={[
                  { value: null, label: t("Any voice") },
                  ...choices.genders.map((value) => ({ value, label: genderName(value) ?? value })),
                ]}
              />
            </Row>
          )}
          {choices.ages.length > 0 && (
            <Row label={t("Age")}>
              <Select
                label={t("Age")}
                value={age}
                onChange={(next) => change({ age: next })}
                options={[
                  { value: null, label: t("Any age") },
                  ...choices.ages.map((value) => ({ value, label: ageName(value) })),
                ]}
              />
            </Row>
          )}
          {choices.accents.length > 0 && (
            <Row label={t("Accent")}>
              <Select
                label={t("Accent")}
                value={accent}
                onChange={(next) => change({ accent: next })}
                options={[
                  { value: null, label: t("Any accent") },
                  ...choices.accents.map((value) => ({ value, label: toWords(value) })),
                ]}
              />
            </Row>
          )}
          {choices.traits.length > 0 && (
            <fieldset>
              <legend className="mb-1.5 text-ink-2 text-xs">{t("Sounds")}</legend>
              <div className="flex flex-wrap gap-1.5">
                {[...new Set([...choices.traits, ...traits])].map((trait) => {
                  const active = traits.includes(trait);
                  return (
                    <button
                      key={trait}
                      type="button"
                      aria-pressed={active}
                      onClick={() => change({ traits: active ? traits.filter((other) => other !== trait) : [...traits, trait] })}
                      className={cn(
                        "h-6.5 max-w-full truncate rounded-full border px-2.5 text-xs transition-colors duration-150",
                        active
                          ? "border-accent/60 bg-accent/14 text-accent"
                          : "border-line-strong text-ink-2 hover:bg-hover hover:text-ink",
                      )}
                    >
                      {toWords(trait)}
                    </button>
                  );
                })}
              </div>
            </fieldset>
          )}
          <div className="flex items-center justify-between gap-4">
            <span className="text-ink-2 text-xs" aria-hidden>
              {t("Only voices that are ready to use")}
            </span>
            <Switch
              label={t("Only voices that are ready to use")}
              checked={available}
              onChange={(next) => change({ available: next })}
            />
          </div>
          <Button size="sm" variant="ghost" disabled={count === 0} onClick={() => change(MORE)} className="self-end">
            {t("Clear filters")}
          </Button>
        </div>
      </Popover>
    </div>
  );
}

/** The control names itself, so the visible text is not read twice. */
function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="grid grid-cols-[72px_1fr] items-center gap-3">
      <span aria-hidden className="text-ink-2 text-xs">
        {label}
      </span>
      {children}
    </div>
  );
}
