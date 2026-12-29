import { OverlayControls } from "@/components/controls/overlay-controls";
import { SubtitleAppearance } from "@/components/subtitles/SubtitleAppearance";
import { SubtitleStage } from "@/components/subtitles/SubtitleStage";
import { Panel } from "@/components/ui/panel";
import { t } from "@/i18n";

/** The preview stays in sight: at the top of a narrow page, and beside the settings of a wide one. */
export function SubtitlesSection() {
  return (
    <div className="grid gap-5 @min-[60rem]:grid-cols-[minmax(0,1fr)_minmax(0,1fr)] @min-[60rem]:items-start">
      <div className="-top-1 sticky z-10 bg-bg pt-1 pb-3 @min-[60rem]:order-last">
        <SubtitleStage className="[&_.stage]:aspect-auto [&_.stage]:h-52 @min-[60rem]:[&_.stage]:aspect-video @min-[60rem]:[&_.stage]:h-auto [@media(max-height:719px)]:[&_.stage]:h-40" />
      </div>
      <div className="flex min-w-0 flex-col gap-5">
        <SubtitleAppearance />
        <Panel title={t("Subtitle window")} padded={false}>
          <OverlayControls />
        </Panel>
      </div>
    </div>
  );
}
