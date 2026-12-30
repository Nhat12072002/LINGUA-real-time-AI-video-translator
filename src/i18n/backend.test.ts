import { spawnSync } from "node:child_process";
import { afterEach, expect, it } from "vitest";
import { allLanguages } from "@/test/backend";
import { setWords } from ".";
import { fromBackend, setBackendTexts } from "./backend";
import texts from "./backend.json";
import { nameLanguages } from "./names";

afterEach(() => setWords("en", {}));

/** Turns every text into what `translate` makes of it. Only the names of the languages are really German. */
function speakGerman(translate: (text: string, index: number) => string) {
  nameLanguages(allLanguages());
  setBackendTexts(texts, Object.fromEntries(texts.map((text, index) => [text, translate(text, index)])));
  setWords("de", {});
}

it("has every text that the Rust source shows, and no other", { timeout: 30_000 }, () => {
  // What is missing or gone stands in the errors of the script.
  const { stderr, status } = spawnSync(process.execPath, ["scripts/backend-texts.mjs"], { encoding: "utf8" });
  expect(stderr).toBe("");
  expect(status).toBe(0);
});

it("is recognised text by text, whatever the backend puts in", () => {
  speakGerman((_, index) => String(index));
  const isMistaken = (text: string, index: number) =>
    fromBackend(text.replace(/\{\w+\}/g, "Sample")) !== String(index);
  expect(texts.filter(isMistaken)).toEqual([]);
});

// Each pair of brackets is one text of the list.
it.each([
  [
    "The quick translation cannot translate a detected language into Thai.",
    "[The quick translation cannot translate a detected language into Thailändisch.]",
  ],
  [
    "Download Quick German translation and Quick Thai translation (75 MB), or choose an online service.",
    "[Download [Quick Deutsch translation] and [Quick Thailändisch translation] (75 MB), or choose an online service.]",
  ],
  ["Quick Simplified Chinese translation", "[Quick [Simplified Chinese] translation]"],
  ["Quick translation and Hy-MT3 1.8B", "[Quick translation and Hy-MT3 1.8B]"],
  ["Azure Speech has no voice for Vietnamese.", "[Azure Speech has no voice for Vietnamesisch.]"],
  ["Azure Speech has no voice vi-VN-HoaiMyNeural.", "[Azure Speech has no voice vi-VN-HoaiMyNeural.]"],
  [
    "Windows error 0x88890008 while opening the microphone.",
    "[Windows error 0x88890008 while [opening the microphone].]",
  ],
  [
    "Check the voice model and the voice. (the format is audio/mpeg)",
    "[Check the voice model and the voice. ([the format is audio/mpeg])]",
  ],
  // "Connected." is a text of its own as well.
  [
    "Connected. Translation works, and 612 voices are available.",
    "[Connected. Translation works, and 612 voices are available.]",
  ],
  [
    "Connected. 25 voices available. The key may not recognise speech: it lacks the permission Speech to Text.",
    "[Connected. 25 voices available.] [The key may not recognise speech: it lacks the permission Speech to Text.]",
  ],
  [
    "VLC media player is not running. Start it again, or let LINGUA listen to all applications.",
    "[VLC media player is not running.] [Start it again, or let LINGUA listen to all applications.]",
  ],
])("makes the right texts out of %j", (text, expected) => {
  speakGerman((english) => `[${english}]`);
  expect(fromBackend(text)).toBe(expected);
});

// What stands between the brackets are the words of a server.
it.each([
  "[OpenAI rejected the API key.] Incorrect API key provided: sk-abc. [Check the key and what it is allowed to do.]",
  "[OpenAI refused the request.] model not found",
  "[Google Cloud refused the key for translation and for speech.] API key not valid. Please pass a valid API key. " +
    "[Check the key, and that its project has the Cloud Translation API, billing and quota left in the Google Cloud " +
    "console.] [For voices it needs the Cloud Text-to-Speech API.]",
  "[The audio device was not found.] [Connect a playback device or choose another one.] " +
    "[For now the voice uses the Windows default device.]",
  "[Connected.] [The key may not list voices: it lacks the permission Voices (read).] " +
    "[The key may not recognise speech: it lacks the permission Speech to Text.]",
  "[Whisper small could not be deleted.] [Windows reports: Access is denied. (os error 5)]",
  "[The voice detector could not start: The system cannot find the file specified. (os error 2).] " +
    "[Restart LINGUA and try again. (LoadLibraryExW)]",
])("finds every text in: %s", (expected) => {
  speakGerman((english) => `[${english}]`);
  expect(fromBackend(expected.replace(/[[\]]/g, ""))).toBe(expected);
});

it("writes numbers, sizes and dates the way the language does", () => {
  const translation = {
    "Connected. {count} of {limit} characters left.": "Verbunden. Noch {count} von {limit} Zeichen.",
    "Download it first ({size}).": "Laden Sie es zuerst herunter ({size}).",
    "{size} GB": "{size} Go",
    "OpenAI switches it off on {date}.": "OpenAI schaltet es am {date} ab.",
    "Try again later. ({status})": "Versuchen Sie es später noch einmal. ({status})",
    "SQLite code {code}, {reason}": "SQLite-Code {code}, {reason}",
  };
  setBackendTexts(texts, translation);
  setWords("de", translation);
  expect(fromBackend("Connected. 480,000 of 1,500,000 characters left.")).toBe(
    "Verbunden. Noch 480.000 von 1.500.000 Zeichen.",
  );
  expect(fromBackend("Download it first (1.3 GB).")).toBe("Laden Sie es zuerst herunter (1,3 Go).");
  expect(fromBackend("Download it first (75 MB).")).toBe("Laden Sie es zuerst herunter (75 MB).");
  expect(fromBackend("OpenAI switches it off on 2027-01-14.")).toBe("OpenAI schaltet es am 14. Januar 2027 ab.");
  // A code is no number.
  expect(fromBackend("SQLite code 1032, disk I/O error")).toBe("SQLite-Code 1032, disk I/O error");
  expect(fromBackend("Try again later. (503 Service Unavailable)")).toBe(
    "Versuchen Sie es später noch einmal. (503 Service Unavailable)",
  );
});
