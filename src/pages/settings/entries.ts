/** Everything the search can find. A test opens every section and looks for these labels. */
import type { SettingsSection } from "@/stores/router";

export interface Entry {
  section: SettingsSection;
  /** The label of the setting or the title of the panel, exactly as it is on the page. */
  label: string;
  /** What else people call it. */
  words: string;
}

const entries = (section: SettingsSection, words: Record<string, string>): Entry[] =>
  Object.entries(words).map(([label, more]) => ({ section, label, words: more }));

export const ENTRIES: readonly Entry[] = [
  ...entries("general", {
    Languages: "source target spoken translate into auto detect vietnamese",
    "What you get": "mode subtitles voice dubbing both dual original translated",
    "Display language": "interface menu buttons english vietnamese tiếng việt ngôn ngữ giao diện",
    Theme: "dark light appearance colours night",
    "Keep running when the window is closed": "tray background notification area exit quit minimise",
    Providers: "accounts connections api key openai deepl google elevenlabs azure server endpoint timeout retry test",
  }),
  ...entries("audio", {
    "Listen to": "source capture application browser microphone input system loopback",
    "Play the voice on": "output device headphones speakers",
    "Original sound": "keep lower duck mute volume film video",
  }),
  ...entries("recognition", {
    "Who recognises speech": "provider model whisper transcription stt",
    "Tell speakers apart": "identify people voices diarization",
    "Compare recognition providers": "matrix capabilities features what can do",
  }),
  ...entries("translation", {
    "Who translates": "provider model openai deepl google",
    "Translation style": "natural accurate cinematic casual formal literal",
    Context: "previous lines history memory",
    "Use my glossary": "terms names words",
    "Compare translation providers": "matrix capabilities features what can do",
  }),
  ...entries("speech", {
    "Who speaks": "provider text to speech tts elevenlabs azure windows voice",
    "A voice for every speaker": "automatic assign multi speaker",
    Speed: "fast slow tempo voice rate",
    Pitch: "high low deep voice",
    Volume: "loud quiet voice",
    Pause: "silence between lines sentences",
    "Wait before speaking": "delay synchronization sync offset",
    "Catch up": "faster behind late sync",
    "Skip lines that are too late": "lag drop outdated behind sync",
    "Compare voice providers": "matrix capabilities features what can do",
  }),
  ...entries("subtitles", {
    "Show the subtitle window": "overlay visible hide floating",
    "Lock its position": "overlay move drag fixed",
    "Let clicks through": "overlay mouse click-through",
    Position: "overlay reset lost screen monitor",
    Style: "preset look theme",
    "Text size": "font big small",
    Font: "family typeface",
    Weight: "bold font",
    "Translation colour": "color text",
    "Original colour": "color text",
    Outline: "border stroke",
    Background: "opacity transparent box",
    Alignment: "left center right",
    "Longest line": "width wrap",
    "Lines for each language": "two lines rows",
    "On top": "order original translation first",
    "Speaker names": "show who",
    Delay: "synchronization sync offset late early",
    "Stay on screen": "hold duration time",
  }),
  ...entries("shortcuts", {
    "Start or stop listening": "keys hotkey",
    "Next mode": "keys hotkey",
    "Original subtitles on or off": "keys hotkey dual",
    "Show or hide the subtitle window": "keys hotkey overlay",
    "Lock or unlock the subtitle window": "keys hotkey overlay",
  }),
  ...entries("performance", {
    "Speed or accuracy": "latency fast balanced accurate low quality",
    "Live preview": "partial interim words while speaking",
    "Processor threads": "cpu cores load",
    "Keep models in memory": "ram start faster",
    "Right now": "cpu memory latency delay buffer network measured",
  }),
  ...entries("privacy", {
    "Where sound and text go": "cloud internet send data provider",
    "Keep everything on this computer": "offline local only cloud internet",
    "Save the history": "transcript sessions store",
    "Delete old sessions": "days automatic history transcript",
    "Delete the whole history": "clear erase sessions transcripts",
    "What LINGUA stores": "data files keys credentials logs analytics telemetry audio recording",
  }),
  ...entries("advanced", {
    "Voice sensitivity": "vad detector noise music quiet threshold",
    "Models on this computer": "download delete local whisper disk space licence license",
    "Settings and history": "folder data database files",
    "Downloaded models": "folder files disk space",
    "Technical logs": "folder files error support",
    "About LINGUA": "version licences license",
    "Reset all settings": "default factory start over",
  }),
];
