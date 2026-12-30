/** How the translator works. Only what the chosen provider supports can be changed. */
import { usePrefersQuick } from "@/components/models/local-translation";
import { useTranslatorCapability } from "@/components/providers/chosen-capabilities";
import { joinWords, LOCAL_CONNECTION } from "@/components/providers/services";
import { Button } from "@/components/ui/button";
import { Select } from "@/components/ui/select";
import { Slider } from "@/components/ui/slider";
import { type Message, msg, plural, t, tr } from "@/i18n";
import { navigate } from "@/stores/router";
import { useSection } from "@/stores/settings";
import type { TranslationStyle } from "@/types";
import { type CompactProps, Setting } from "./setting";

const STYLES: { value: TranslationStyle; label: Message; description: Message }[] = [
  { value: "natural", label: msg("Natural"), description: msg("The way people really talk") },
  { value: "accurate", label: msg("Accurate"), description: msg("Keeps every detail, also when the line gets longer") },
  { value: "cinematic", label: msg("Cinematic"), description: msg("Short and vivid, like good film subtitles") },
  { value: "casual", label: msg("Casual"), description: msg("Relaxed everyday speech") },
  { value: "formal", label: msg("Formal"), description: msg("Polite and without slang") },
  { value: "literal", label: msg("Literal"), description: msg("As close to the original words as possible") },
];

/** Stands where the control would be, with the way to a provider that has it. */
const OtherProvider = () => (
  <Button size="sm" onClick={() => navigate({ page: "settings", section: "translation" })}>
    {t("Change provider")}
  </Button>
);

export function TranslationStyleSetting({ compact }: CompactProps) {
  const [{ style }, setTranslation] = useSection("translation");
  const { name, supported, others } = useTranslatorCapability("styles");
  if (!supported) {
    const note =
      others.length > 0
        ? t("“{name}” translates in one natural style. You can choose one with {providers}.", {
            name,
            providers: joinWords(others, "or"),
          })
        : t("“{name}” translates in one natural style.", { name });
    return (
      <Setting compact={compact} label={t("Translation style")} note={note}>
        {/* The settings page shows the choice of the provider next to this row. */}
        {compact ? <OtherProvider /> : <span className="text-ink-3">{t("Not available")}</span>}
      </Setting>
    );
  }
  const styles = STYLES.map(({ value, label, description }) => ({
    value,
    label: tr(label),
    description: tr(description),
  }));
  return (
    <Setting
      compact={compact}
      label={t("Translation style")}
      description={styles.find(({ value }) => value === style)?.description}
    >
      <Select value={style} options={styles} onChange={(choice) => void setTranslation({ style: choice })} />
    </Setting>
  );
}

/** The most lines that a translator reads along. The model on this computer looks at no more than six. */
const MAX_LINES = { local: 6, others: 20 };

const lines = (count: number) =>
  count === 0 ? t("None##earlier lines") : plural(count, "{count} line", "{count} lines");

export function ContextLinesSetting({ compact }: CompactProps) {
  const [{ contextLines, service }, setTranslation] = useSection("translation");
  const { name, supported, isSlower } = useTranslatorCapability("context");
  const prefersQuick = usePrefersQuick();
  const max = service.connectionId === LOCAL_CONNECTION ? MAX_LINES.local : MAX_LINES.others;
  if (!supported) {
    return (
      <Setting
        compact={compact}
        label={t("Context")}
        note={t("{name} translates every line on its own.", { name })}
      >
        <span className="text-ink-3">{t("Not available")}</span>
      </Setting>
    );
  }
  return (
    <Setting
      compact={compact}
      label={t("Context")}
      description={
        isSlower
          ? t(
              "Earlier lines that the large model reads along. They help with names, pronouns and jokes. The quick models see one line at a time.",
            )
          : t(
              "Earlier lines that the translator reads along. They help with names, pronouns and jokes. {fast} takes half as many lines, and {accurate} twice as many. An online service gets more text with every line.",
              { fast: t("Fast"), accurate: t("Accurate") },
            )
      }
      note={
        compact &&
        prefersQuick &&
        t("Only the large model reads earlier lines. The quick models see one line at a time.")
      }
    >
      <Slider
        // A larger number is kept for the translators that read more.
        value={Math.min(contextLines, max)}
        min={0}
        max={max}
        onChange={(count) => void setTranslation({ contextLines: count })}
        format={lines}
      />
    </Setting>
  );
}
