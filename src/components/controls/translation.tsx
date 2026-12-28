/** How the translator works. Only what the chosen provider supports can be changed. */
import { useLocalTranslation } from "@/components/models/local-translation";
import { Button } from "@/components/ui/button";
import { Select, type SelectOption } from "@/components/ui/select";
import { Slider } from "@/components/ui/slider";
import { type Backend, useBackend } from "@/stores/backend";
import { navigate } from "@/stores/router";
import { useSection } from "@/stores/settings";
import type { Capabilities, ProviderDescriptor, TranslationStyle } from "@/types";
import { type CompactProps, Setting } from "./setting";

const STYLES: SelectOption<TranslationStyle>[] = [
  { value: "natural", label: "Natural", description: "The way people really talk" },
  { value: "accurate", label: "Accurate", description: "Keeps every detail, also when the line gets longer" },
  { value: "cinematic", label: "Cinematic", description: "Short and vivid, like good film subtitles" },
  { value: "casual", label: "Casual", description: "Relaxed everyday speech" },
  { value: "formal", label: "Formal", description: "Polite and without slang" },
  { value: "literal", label: "Literal", description: "As close to the original words as possible" },
];

const supports = (provider: ProviderDescriptor, capability: keyof Capabilities) =>
  provider.services.some(({ service, capabilities }) => service === "translation" && capabilities[capability]);

const currentProvider = ({ settings, connections, providers }: Backend) => {
  const { connectionId } = settings.translation.service;
  const kind = connections.find((connection) => connection.id === connectionId)?.kind;
  return providers.find((provider) => provider.kind === kind);
};

/** Whether the chosen translator can do it, and the names of those that can. */
export function useCapability(capability: keyof Capabilities) {
  const provider = useBackend(currentProvider);
  const providers = useBackend((backend) => backend.providers);
  const local = useLocalTranslation();
  // The quick packs see one line at a time and know nothing else.
  const onlyQuick = local !== null && local.large === null;
  return {
    name: onlyQuick ? "Quick translation" : (provider?.name ?? "The chosen provider"),
    // A provider that LINGUA does not know hides nothing.
    supported: !onlyQuick && (provider === undefined || supports(provider, capability)),
    others: [
      ...(onlyQuick ? ["the large model"] : []),
      ...providers.filter((other) => supports(other, capability)).map((other) => other.name),
    ],
    /** LINGUA chooses between the quick packs and the large model, and only the large one can do it. */
    isSlower: local !== null && local.automatic && local.large !== null,
  };
}

const list = new Intl.ListFormat("en-GB", { type: "disjunction" });

/** Stands where the control would be, with the way to a provider that has it. */
const OtherProvider = () => (
  <Button size="sm" onClick={() => navigate({ page: "settings", section: "translation" })}>
    Change provider
  </Button>
);

export function TranslationStyleSetting({ compact }: CompactProps) {
  const [{ style }, setTranslation] = useSection("translation");
  const { name, supported, others } = useCapability("styles");
  if (!supported) {
    const alternatives = others.length > 0 ? ` You can choose one with ${list.format(others)}.` : "";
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

const lines = (count: number) => (count === 0 ? "None" : count === 1 ? "1 line" : `${count} lines`);

export function ContextLinesSetting({ compact }: CompactProps) {
  const [{ contextLines }, setTranslation] = useSection("translation");
  const { name, supported, isSlower } = useCapability("context");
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
    >
      <Slider
        value={contextLines}
        min={0}
        max={20}
        onChange={(count) => void setTranslation({ contextLines: count })}
        format={lines}
      />
    </Setting>
  );
}
