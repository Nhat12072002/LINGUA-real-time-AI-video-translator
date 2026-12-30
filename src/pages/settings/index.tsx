import { Tabs } from "radix-ui";
import { type ComponentType, useRef } from "react";
import { Page } from "@/components/page";
import { t, tr } from "@/i18n";
import { navigate, type RouteParams, SETTINGS_SECTIONS, type SettingsSection } from "@/stores/router";
import { AdvancedSection } from "./advanced";
import { AudioSection } from "./audio";
import { GeneralSection } from "./general";
import { useGoal } from "./jump";
import { PerformanceSection } from "./performance";
import { PrivacySection } from "./privacy";
import { RecognitionSection } from "./recognition";
import { SettingsSearch } from "./search";
import { SECTION_WORDS } from "./sections";
import { ShortcutsSection } from "./shortcuts";
import { SpeechSection } from "./speech";
import { SubtitlesSection } from "./subtitles";
import { TranslationSection } from "./translation";

const CONTENT: Record<SettingsSection, ComponentType> = {
  general: GeneralSection,
  audio: AudioSection,
  recognition: RecognitionSection,
  translation: TranslationSection,
  speech: SpeechSection,
  subtitles: SubtitlesSection,
  shortcuts: ShortcutsSection,
  performance: PerformanceSection,
  privacy: PrivacySection,
  advanced: AdvancedSection,
};

/** The arrow keys move through the sections, and Tab goes on into the open one. */
function Navigation() {
  return (
    <Tabs.List
      aria-label={t("Sections")}
      // As wide as the longest title, because that depends on the language.
      className="flex w-max min-w-47 max-w-58 shrink-0 flex-col gap-0.5 overflow-y-auto pt-1 min-[1120px]:min-w-48"
    >
      {SETTINGS_SECTIONS.map((section) => {
        const { title, icon: Icon } = SECTION_WORDS[section];
        return (
          <Tabs.Trigger
            key={section}
            value={section}
            className="group flex min-h-8.5 shrink-0 items-center gap-2.5 rounded-md px-2.5 py-1 text-left font-medium text-ink-2 transition-colors duration-150 ease-out hover:bg-ink/5 hover:text-ink focus-visible:outline-offset-[-2px] data-[state=active]:bg-ink/9 data-[state=active]:text-ink"
          >
            <Icon className="size-4 shrink-0 group-data-[state=active]:text-accent" strokeWidth={1.8} aria-hidden />
            <span className="min-w-0 text-pretty leading-tight">{tr(title)}</span>
          </Tabs.Trigger>
        );
      })}
    </Tabs.List>
  );
}

export default function SettingsPage({ section = "general" }: RouteParams<"settings">) {
  const content = useRef<HTMLDivElement>(null);
  const Content = CONTENT[section];
  useGoal(content, section);
  return (
    <Page
      layout="fill"
      title={t("Settings")}
      description={tr(SECTION_WORDS[section].description)}
      actions={<SettingsSearch />}
      // The scrolling part reaches the edges of the window.
      className="-mr-8 -mb-6"
    >
      <Tabs.Root
        orientation="vertical"
        value={section}
        onValueChange={(next) => {
          const chosen = SETTINGS_SECTIONS.find((name) => name === next);
          if (chosen) navigate({ page: "settings", section: chosen }, { replace: true });
        }}
        className="flex h-full min-h-0 gap-4 min-[1120px]:gap-6"
      >
        <Navigation />
        <Tabs.Content
          // Every section starts at its top.
          key={section}
          ref={content}
          value={section}
          // Tab goes straight to the first setting.
          tabIndex={-1}
          className="fade-in-0 @container relative min-w-0 flex-1 animate-in scroll-pt-1 overflow-y-auto px-2 pt-1 pr-8 pb-10 duration-150 focus-visible:outline-none"
        >
          <Content />
        </Tabs.Content>
      </Tabs.Root>
    </Page>
  );
}
