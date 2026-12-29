/** How the translator works. Only what the chosen provider supports can be changed. */
import { usePrefersQuick } from "@/components/models/local-translation";
import { useTranslatorCapability } from "@/components/providers/chosen-capabilities";
import { joinWords, LOCAL_CONNECTION } from "@/components/providers/services";
import { Button } from "@/components/ui/button";
import { Select, type SelectOption } from "@/components/ui/select";
import { Slider } from "@/components/ui/slider";
import { navigate } from "@/stores/router";
import { useSection } from "@/stores/settings";
import type { TranslationStyle } from "@/types";
import { type CompactProps, Setting } from "./setting";

const STYLES: SelectOption<TranslationStyle>[] = [
  { value: "natural", label: "Natural", description: "The way people really talk" },
  { value: "accurate", label: "Accurate", description: "Keeps every detail, also when the line gets longer" },
  { value: "cinematic", label: "Cinematic", description: "Short and vivid, like good film subtitles" },
  { value: "casual", label: "Casual", description: "Relaxed everyday speech" },
  { value: "formal", label: "Formal", description: "Polite and without slang" },
  { value: "literal", label: "Literal", description: "As close to the original words as possible" },
];

/** Stands where the control would be, with the way to a provider that has it. */
const OtherProvider = () => (
  <Button size="sm" onClick={() => navigate({ page: "settings", section: "translation" })}>
    Change provider
  </Button>
);

export function TranslationStyleSetting({ compact }: CompactProps) {
  const [{ style }, setTranslation] = useSection("translation");
  const { name, supported, others } = useTranslatorCapability("styles");
  if (!supported) {
    const alternatives = others.length > 0 ? ` You can choose one with ${joinWords(others, "or")}.` : "";
    return (
      <Setting compact={compact} label="Translation style" note={`“${name}” translates in one natural style.${alternatives}`}>
        {/* The settings page shows the choice of the provider next to this row. */}
        {compact ? <OtherProvider /> : <span className="text-ink-3">Not available</span>}
      </Setting>
    );
  }
  return (
    <Setting
      compact={compact}
      label="Translation style"
      description={STYLES.find(({ value }) => value === style)?.description}
    >
      <Select value={style} options={STYLES} onChange={(choice) => void setTranslation({ style: choice })} />
    </Setting>
  );
}

/** The most lines that a translator reads along. The model on this computer looks at no more than six. */
const MAX_LINES = { local: 6, others: 20 };

const lines = (count: number) => (count === 0 ? "None" : count === 1 ? "1 line" : `${count} lines`);

export function ContextLinesSetting({ compact }: CompactProps) {
  const [{ contextLines, service }, setTranslation] = useSection("translation");
  const { name, supported, isSlower } = useTranslatorCapability("context");
  const prefersQuick = usePrefersQuick();
  const max = service.connectionId === LOCAL_CONNECTION ? MAX_LINES.local : MAX_LINES.others;
  if (!supported) {
    return (
      <Setting compact={compact} label="Context" note={`${name} translates every line on its own.`}>
        <span className="text-ink-3">Not available</span>
      </Setting>
    );
  }
  return (
    <Setting
      compact={compact}
      label="Context"
      description={
        isSlower
          ? "Earlier lines that the large model reads along. They help with names, pronouns and jokes. The quick models see one line at a time."
          : "Earlier lines that the translator reads along. They help with names, pronouns and jokes. Fast takes half as many lines, and Accurate twice as many. A cloud service gets more text with every line."
      }
      note={
        compact && prefersQuick && "Only the large model reads earlier lines. The quick models see one line at a time."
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
