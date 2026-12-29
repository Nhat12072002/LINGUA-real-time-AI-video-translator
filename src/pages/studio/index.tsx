import { Captions, Paintbrush } from "lucide-react";
import { useLayoutEffect } from "react";
import { Page } from "@/components/page";
import { SubtitleAppearance } from "@/components/subtitles/SubtitleAppearance";
import { SubtitleStage } from "@/components/subtitles/SubtitleStage";
import { TabPanel, Tabs } from "@/components/ui/tabs";
import { msg, t, tr } from "@/i18n";
import type { RouteParams } from "@/stores/router";
import { Editor } from "./editor";
import { editSession, showTab, useStudio } from "./store";

const TABS = [
  { value: "appearance" as const, label: msg("Appearance"), icon: Paintbrush },
  { value: "edit" as const, label: msg("Edit and export"), icon: Captions },
];

/** With a session it opens the editor, otherwise the place where the user was before. */
export default function StudioPage({ sessionId }: RouteParams<"studio">) {
  const { tab } = useStudio();
  // Before the first paint, so that the other tab never flashes up.
  useLayoutEffect(() => {
    if (sessionId !== undefined) editSession(sessionId);
  }, [sessionId]);

  return (
    <Page
      layout="fill"
      title={t("Subtitle Studio")}
      description={t("Choose how your subtitles look, or correct and export the ones of a session.")}
    >
      <Tabs
        label={t("Subtitle Studio")}
        value={tab}
        items={TABS.map((item) => ({ ...item, label: tr(item.label) }))}
        onChange={showTab}
        className="h-full"
      >
        {/* The scroll bar belongs to the edge of the window, not to the middle of the page. */}
        <TabPanel value="appearance" className="-mr-8 -mb-6 overflow-y-auto pr-8 pb-10">
          <div className="grid grid-cols-[minmax(0,1fr)_minmax(0,1.1fr)] items-start gap-5">
            <SubtitleAppearance />
            <SubtitleStage className="sticky top-0" />
          </div>
        </TabPanel>
        <TabPanel value="edit" className="pt-4">
          <Editor />
        </TabPanel>
      </Tabs>
    </Page>
  );
}
