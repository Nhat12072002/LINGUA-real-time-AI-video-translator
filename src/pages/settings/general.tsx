import { ModeControl } from "@/components/controls/mode-control";
import { InterfaceLanguageSelect } from "@/components/interface-language";
import { LanguagePair } from "@/components/language-pair";
import { ConnectionList } from "@/components/providers/connection-list";
import { SpokenLanguageNote } from "@/components/providers/detected-languages";
import { Panel, SettingRow } from "@/components/ui/panel";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Switch } from "@/components/ui/switch";
import { AiVoiceNote } from "@/components/voices/ai-voice-note";
import { t } from "@/i18n";
import { useSection } from "@/stores/settings";
import type { Theme } from "@/types";
import { Column } from "./column";
import { jumpToLabel } from "./jump";
import { SeeAlso } from "./see-also";

const THEMES: { value: Theme; label: string }[] = [
  { value: "dark", label: "Dark" },
  { value: "light", label: "Light" },
  { value: "system", label: "Like Windows" },
];

export function GeneralSection() {
  const [{ theme, closeToTray }, setGeneral] = useSection("general");
  return (
    <Column>
      <Panel title="Languages" description="The language of the video, and the one you want to understand.">
        <LanguagePair />
        <SpokenLanguageNote />
      </Panel>
      <Panel title="Window" padded={false}>
        <SettingRow
          label={t("Display language")}
          description={t("The language of LINGUA itself. It does not change what is translated.")}
        >
          <InterfaceLanguageSelect className="w-60" onShown={() => jumpToLabel("general", "Display language")} />
        </SettingRow>
        <SettingRow label="Theme">
          <SegmentedControl value={theme} options={THEMES} onChange={(next) => void setGeneral({ theme: next })} />
        </SettingRow>
        <SettingRow
          label="Keep running when the window is closed"
          description={
            closeToTray
              ? "LINGUA goes on beside the clock of Windows. Use its icon there to open or quit it."
              : "Closing the window quits LINGUA and ends a running session."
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
      <Panel title="What you get" padded={false}>
        <ModeControl />
      </Panel>
      <AiVoiceNote className="px-1" />
    </Column>
  );
}
