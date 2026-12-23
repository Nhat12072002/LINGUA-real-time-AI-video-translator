import { AppWindow, Cable, Headphones, Headset, type LucideIcon, Mic, MonitorSpeaker, Speaker, Volume2 } from "lucide-react";
import type { AudioApp, FormFactor } from "@/types";

const ICONS: Record<FormFactor, LucideIcon> = {
  speakers: Speaker,
  headphones: Headphones,
  headset: Headset,
  display: MonitorSpeaker,
  digital: Cable,
  line_out: Cable,
  microphone: Mic,
  other: Volume2,
};

export function DeviceIcon({ formFactor }: { formFactor: FormFactor }) {
  const Icon = ICONS[formFactor];
  return <Icon aria-hidden />;
}

/** The icon that Windows shows for the application, or a plain window when it has none. */
export function AppIcon({ icon }: { icon: AudioApp["icon"] }) {
  return icon ? <img src={icon} alt="" className="size-4 object-contain" draggable={false} /> : <AppWindow aria-hidden />;
}
