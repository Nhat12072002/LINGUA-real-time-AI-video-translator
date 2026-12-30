/** Everything the search can find. A test opens every section and looks for these labels. */
import { type Message, msg } from "@/i18n";
import { SETTINGS_SECTIONS, type SettingsSection } from "@/stores/router";

export interface Entry {
  section: SettingsSection;
  /** The label of the setting or the title of the panel, exactly as it is on the page. */
  label: Message;
  /** What else people call it. */
  words: Message;
}

/** The words for each label. The label itself is translated where the page shows it. */
const WORDS = {
  general: {
    Languages: msg("source target spoken translate into auto detect vietnamese##search words"),
    "Subtitles and voice": msg("mode subtitles voice dubbing both dual original translated##search words"),
    "Display language": msg("interface menu buttons english vietnamese tiếng việt ngôn ngữ giao diện##search words"),
    Theme: msg("dark light appearance colours night##search words"),
    "Keep running when the window is closed": msg("tray background notification area exit quit minimise##search words"),
    Providers: msg(
      "accounts connections api key openai deepl google elevenlabs azure server endpoint timeout retry test##search words",
    ),
  },
  audio: {
    "Listen to": msg("source capture application browser microphone input system loopback##search words"),
    "Play the voice on": msg("output device headphones speakers##search words"),
    "Original sound": msg("keep lower duck mute volume film video##search words"),
  },
  recognition: {
    "Who recognises speech": msg("provider model whisper transcription stt##search words"),
    "Tell speakers apart": msg("identify people voices diarization##search words"),
    "Compare recognition providers": msg("matrix capabilities features what can do##search words"),
  },
  translation: {
    "Who translates": msg("provider model openai deepl google##search words"),
    "Translation style": msg("natural accurate cinematic casual formal literal##search words"),
    Context: msg("previous lines history memory##search words"),
    "Use my glossary": msg("terms names words##search words"),
    "Compare translation providers": msg("matrix capabilities features what can do##search words"),
  },
  speech: {
    "Who speaks": msg("provider text to speech tts elevenlabs azure windows voice##search words"),
    "A voice for every speaker": msg("automatic assign multi speaker##search words"),
    Speed: msg("fast slow tempo voice rate##search words"),
    Pitch: msg("high low deep voice##search words"),
    Volume: msg("loud quiet voice##search words"),
    Pause: msg("silence between lines sentences##search words"),
    "Wait before speaking": msg("delay synchronization sync offset##search words"),
    "Catch up": msg("faster behind late sync##search words"),
    "Skip lines that are too late": msg("lag drop outdated behind sync##search words"),
    "Compare voice providers": msg("matrix capabilities features what can do##search words"),
  },
  subtitles: {
    "Show the subtitle window": msg("overlay visible hide floating##search words"),
    "Lock its position": msg("overlay move drag fixed##search words"),
    "Let clicks through": msg("overlay mouse click-through##search words"),
    Position: msg("overlay reset lost screen monitor##search words"),
    Style: msg("preset look theme##search words"),
    "Text size": msg("font big small##search words"),
    Font: msg("family typeface##search words"),
    Weight: msg("bold font##search words"),
    "Translation colour": msg("color text##search words"),
    "Original colour": msg("color text##search words"),
    Outline: msg("border stroke##search words"),
    Background: msg("opacity transparent box##search words"),
    Alignment: msg("left center right##search words"),
    "Longest line": msg("width wrap##search words"),
    "Lines for each language": msg("two lines rows##search words"),
    "On top": msg("order original translation first##search words"),
    "Speaker names": msg("show who##search words"),
    Delay: msg("synchronization sync offset late early##search words"),
    "Stay on screen": msg("hold duration time##search words"),
  },
  shortcuts: {
    "Start or stop translating": msg("keys hotkey listening##search words"),
    "Next mode": msg("keys hotkey##search words"),
    "Original subtitles on or off": msg("keys hotkey dual##search words"),
    "Show or hide the subtitle window": msg("keys hotkey overlay##search words"),
    "Lock or unlock the subtitle window": msg("keys hotkey overlay##search words"),
  },
  performance: {
    "Speed or accuracy": msg("latency fast balanced accurate low quality##search words"),
    "Live text": msg("preview partial interim words while speaking##search words"),
    "Processor threads": msg("cpu cores load##search words"),
    "Keep models in memory": msg("ram start faster##search words"),
    "Right now": msg("cpu memory latency delay buffer network measured##search words"),
  },
  privacy: {
    "Where sound and text go": msg("cloud internet send data provider##search words"),
    "Keep everything on this computer": msg("offline local only cloud internet##search words"),
    "Save the history": msg("transcript sessions store##search words"),
    "Delete old sessions": msg("days automatic history transcript##search words"),
    "Delete the whole history": msg("clear erase sessions transcripts##search words"),
    "What LINGUA stores": msg("data files keys credentials logs analytics telemetry audio recording##search words"),
  },
  advanced: {
    "Voice sensitivity": msg("vad detector noise music quiet threshold##search words"),
    "Models on this computer": msg("download delete local whisper disk space licence license##search words"),
    "Settings and history": msg("folder data database files##search words"),
    "Downloaded models": msg("folder files disk space##search words"),
    "Technical logs": msg("folder files error support##search words"),
    "About LINGUA": msg("version licences license##search words"),
    "Reset all settings": msg("default factory start over##search words"),
  },
} satisfies Record<SettingsSection, Record<string, Message>>;

/** The English label of a setting. The compiler refuses one that the search does not know. */
export type Label<S extends SettingsSection = SettingsSection> = { [K in S]: keyof (typeof WORDS)[K] }[S];

export const ENTRIES: readonly Entry[] = SETTINGS_SECTIONS.flatMap((section) =>
  Object.entries<Message>(WORDS[section]).map(([label, words]) => ({ section, label: { english: label }, words })),
);
