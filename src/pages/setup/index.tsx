import { LanguagePair } from "@/components/language-pair";
import { Page } from "@/components/page";
import { SetupNeeds } from "@/components/setup-needs";
import { Button } from "@/components/ui/button";
import { Panel } from "@/components/ui/panel";
import { resetRouter } from "@/stores/router";
import { updateSection } from "@/stores/settings";
import { useSetup } from "@/stores/setup";

export default function SetupPage() {
  const { ready } = useSetup();

  async function finish() {
    if (await updateSection("general", { setupDone: true })) resetRouter({ page: "live" });
  }

  return (
    <Page
      title="Welcome to LINGUA"
      description="It translates whatever your computer plays, while you watch."
      className="flex max-w-3xl flex-col gap-5"
      actions={
        <Button variant={ready ? "primary" : "secondary"} onClick={() => void finish()}>
          {ready ? "Continue" : "Set up later"}
        </Button>
      }
    >
      <Panel title="Languages" description="What do you want to understand, and in which language?">
        <LanguagePair />
      </Panel>
      <SetupNeeds />
    </Page>
  );
}
