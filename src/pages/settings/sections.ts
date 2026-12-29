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
import { type Message, msg } from "@/i18n";
import type { SettingsSection } from "@/stores/router";

interface SectionWords {
  title: Message;
  /** One sentence below the title of the page. */
  description: Message;
  icon: LucideIcon;
}

export const SECTION_WORDS: Record<SettingsSection, SectionWords> = {
  general: {
    title: msg("General"),
    description: msg("Your languages, your accounts, and how LINGUA looks and behaves."),
    icon: SlidersHorizontal,
  },
  audio: { title: msg("Audio devices"), description: msg("What LINGUA listens to, and what you hear."), icon: Speaker },
  recognition: {
    title: msg("Speech recognition"),
    description: msg("Who turns what is said into text."),
    icon: AudioLines,
  },
  translation: {
    title: msg("Translation providers"),
    description: msg("Who translates, and how the translation sounds."),
    icon: Languages,
  },
  speech: {
    title: msg("Voice providers"),
    description: msg("Who speaks the translation, and with which voice."),
    icon: Volume2,
  },
  subtitles: {
    title: msg("Subtitle appearance"),
    description: msg("The window above the video, and the look of the text in it."),
    icon: Captions,
  },
  shortcuts: {
    title: msg("Keyboard shortcuts"),
    description: msg("Keys that work in every program, also while LINGUA is in the background."),
    icon: Keyboard,
  },
  performance: {
    title: msg("Performance"),
    description: msg("How fast the translation comes, and how much of this computer it takes."),
    icon: Gauge,
  },
  privacy: {
    title: msg("Privacy"),
    description: msg("What leaves this computer, what stays on it, and for how long."),
    icon: ShieldCheck,
  },
  advanced: {
    title: msg("Advanced"),
    description: msg("Models, folders, and a way back to the beginning."),
    icon: Wrench,
  },
};
