import { Avatar, speakerColor } from "@/components/avatar";

/** The number of a speaker in the colour of the speaker, so that the colour never stands alone. */
export const SpeakerMark = ({ number, className }: { number: number; className?: string }) => (
  <Avatar mark={number} color={speakerColor(number)} className={className} />
);
