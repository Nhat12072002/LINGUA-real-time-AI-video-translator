/** The ten sections in the order of the navigation. */
import {
  AudioLines,
  Captions,
  Gauge,
  Keyboard,
  Languages,
  type LucideIcon,
  ShieldCheck,
  SlidersHorizontal,
  Speaker,
  Volume2,
  Wrench,
} from "lucide-react";
import type { SettingsSection } from "@/stores/router";

interface SectionWords {
  title: string;
  /** One sentence below the title of the page. */
  description: string;
  icon: LucideIcon;
}

export const SECTION_WORDS: Record<SettingsSection, SectionWords> = {
  general: {
    title: "General",
    description: "Your languages, your accounts, and how LINGUA looks and behaves.",
    icon: SlidersHorizontal,
  },
  audio: { title: "Audio devices", description: "What LINGUA listens to, and what you hear.", icon: Speaker },
  recognition: { title: "Speech recognition", description: "Who turns what is said into text.", icon: AudioLines },
  translation: {
    title: "Translation providers",
    description: "Who translates, and how the translation sounds.",
    icon: Languages,
  },
  speech: { title: "Voice providers", description: "Who speaks the translation, and with which voice.", icon: Volume2 },
  subtitles: {
    title: "Subtitle appearance",
    description: "The window above the video, and the look of the text in it.",
    icon: Captions,
  },
  shortcuts: {
    title: "Keyboard shortcuts",
    description: "Keys that work in every program, also while LINGUA is in the background.",
    icon: Keyboard,
  },
  performance: {
    title: "Performance",
    description: "How fast the translation comes, and how much of this computer it takes.",
    icon: Gauge,
  },
  privacy: {
    title: "Privacy",
    description: "What leaves this computer, what stays on it, and for how long.",
    icon: ShieldCheck,
  },
  advanced: { title: "Advanced", description: "Models, folders, and a way back to the beginning.", icon: Wrench },
};
