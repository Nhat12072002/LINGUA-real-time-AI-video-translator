import { ShortcutRows } from "@/components/controls/shortcut-field";
import { Panel } from "@/components/ui/panel";
import { t } from "@/i18n";
import { Column } from "./column";

export function ShortcutsSection() {
  return (
    <Column>
      <Panel title={t("Shortcuts")} description={t("Click a shortcut and press the new keys.")} padded={false}>
        <ShortcutRows />
      </Panel>
    </Column>
  );
}
