import { UserRoundPlus } from "lucide-react";
import type { ComponentProps } from "react";
import { DropdownMenu } from "@/components/ui/dropdown-menu";
import { t } from "@/i18n";
import { showError } from "@/lib/notify";
import { speakerName } from "@/stores/hooks";
import type { SpeakerProfile, TranscriptSegment } from "@/types";
import { useControls, useHoldList } from "./controls";
import { SpeakerName } from "./speaker-name";

interface Props {
  line: TranscriptSegment;
  speaker: SpeakerProfile;
  speakers: readonly SpeakerProfile[];
  tabbable: boolean;
}

/** The name of the speaker. A click offers the other ones. */
export function SpeakerMenu({ line, speaker, speakers, tabbable }: Props) {
  const controls = useControls();
  const items = speakers.map((other) => ({
    label: speakerName(other),
    checked: other.id === speaker.id,
    onSelect: () => {
      if (other.id !== speaker.id) void controls.setSpeaker(line, other.id).catch(showError);
    },
  }));
  return (
    <DropdownMenu
      align="start"
      trigger={<Trigger speaker={speaker} tabIndex={tabbable ? 0 : -1} />}
      items={[
        ...items,
        "separator",
        {
          label: t("New speaker…"),
          icon: UserRoundPlus,
          onSelect: () => controls.openDialog({ kind: "speaker", line, addNew: true }),
        },
      ]}
    />
  );
}

function Trigger({ speaker, ...props }: { speaker: SpeakerProfile } & ComponentProps<"button">) {
  useHoldList(props["aria-expanded"] === true);
  return (
    <button
      type="button"
      {...props}
      aria-label={t("Speaker: {name}", { name: speakerName(speaker) })}
      className="-mx-1.5 flex h-5 min-w-0 max-w-[calc(100%+0.75rem)] justify-self-start items-center rounded-sm px-1.5 transition-colors duration-150 hover:bg-hover data-[state=open]:bg-hover"
    >
      <SpeakerName speaker={speaker} />
    </button>
  );
}
