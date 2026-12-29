import { Plus } from "lucide-react";
import { useState } from "react";
import { Button } from "@/components/ui/button";
import { Panel } from "@/components/ui/panel";
import { t } from "@/i18n";
import { useBackend } from "@/stores/backend";
import { ConnectionDialog } from "./connection-dialog";
import { ConnectionRow } from "./connection-row";

/** All accounts and servers, with test, edit, delete and "Add provider". */
export function ConnectionList() {
  const connections = useBackend((backend) => backend.connections);
  const [adding, setAdding] = useState(false);
  return (
    <Panel
      title={t("Providers")}
      description={t("You enter a key once, and it works for every job.")}
      padded={false}
      actions={
        <Button icon={Plus} onClick={() => setAdding(true)}>
          {t("Add provider")}
        </Button>
      }
    >
      <ul>
        {connections.map((connection) => (
          <ConnectionRow key={connection.id} connection={connection} />
        ))}
      </ul>
      <ConnectionDialog open={adding} onOpenChange={setAdding} />
    </Panel>
  );
}
