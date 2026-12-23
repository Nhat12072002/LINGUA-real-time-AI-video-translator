import { ShortcutRows } from "@/components/controls/shortcut-field";
import { Panel } from "@/components/ui/panel";
import { Column } from "./column";

export function ShortcutsSection() {
  return (
    <Column>
      <Panel title="Shortcuts" description="Click a shortcut and press the new keys." padded={false}>
        <ShortcutRows />
      </Panel>
    </Column>
  );
}
