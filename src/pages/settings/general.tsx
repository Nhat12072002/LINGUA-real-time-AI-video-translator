import { ModeControl } from "@/components/controls/mode-control";
import { InterfaceLanguageSelect } from "@/components/interface-language";
import { LanguagePair } from "@/components/language-pair";
import { ConnectionList } from "@/components/providers/connection-list";
import { SpokenLanguageNote } from "@/components/providers/detected-languages";
import { Panel, SettingRow } from "@/components/ui/panel";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Switch } from "@/components/ui/switch";
import { AiVoiceNote } from "@/components/voices/ai-voice-note";
import { type Message, msg, t, tr } from "@/i18n";
import { useSection } from "@/stores/settings";
import type { Theme } from "@/types";
import { Column } from "./column";
import { jumpToLabel } from "./jump";
import { SeeAlso } from "./see-also";

const THEMES: { value: Theme; label: Message }[] = [
  { value: "dark", label: msg("Dark") },
  { value: "light", label: msg("Light") },
  { value: "system", label: msg("Like Windows") },
];

export function GeneralSection() {
  const [{ theme, closeToTray }, setGeneral] = useSection("general");
  return (
    <Column>
      <Panel title={t("Languages")} description={t("The language of the video, and the one it is translated into.")}>
        <LanguagePair />
        <SpokenLanguageNote />
      </Panel>
      <Panel title={t("Window")} padded={false}>
        <SettingRow
          label={t("Display language")}
          description={t("The language of LINGUA itself. It does not change what is translated.")}
        >
          <InterfaceLanguageSelect className="w-60" onShown={() => jumpToLabel("general", "Display language")} />
        </SettingRow>
        <SettingRow label={t("Theme")}>
          <SegmentedControl
            value={theme}
            options={THEMES.map(({ value, label }) => ({ value, label: tr(label) }))}
            onChange={(next) => void setGeneral({ theme: next })}
          />
        </SettingRow>
        <SettingRow
          label={t("Keep running when the window is closed")}
          description={
            closeToTray
              ? t("LINGUA goes on beside the clock of Windows. Use its icon there to open or quit it.")
              : t("Closing the window quits LINGUA and ends a running session.")
          }
        >
          <Switch checked={closeToTray} onChange={(on) => void setGeneral({ closeToTray: on })} />
        </SettingRow>
      </Panel>
      <ConnectionList />
      <SeeAlso
        labels={[
          "Models on this computer",
          "Compare recognition providers",
          "Compare translation providers",
          "Compare voice providers",
        ]}
      />
      <Panel title={t("Subtitles and voice")} padded={false}>
        <ModeControl />
      </Panel>
      <AiVoiceNote className="px-1" />
    </Column>
  );
}
