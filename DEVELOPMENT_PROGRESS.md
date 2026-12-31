# Development progress

Read this first when you continue work on LINGUA. It says what exists, what was measured, what is known to be weak, and what comes next. [ARCHITECTURE.md](ARCHITECTURE.md) explains how the parts work, and [DEVELOPMENT.md](DEVELOPMENT.md) how to build and test them.

## State

Version 0.3.2, January 2027. All phases of the plan are finished.

| Phase | Content | State |
| --- | --- | --- |
| 1 | Workspace, shared types, interface, tooling | Done |
| 2 | Capture, voice detection, playback, volume of other programs | Done, tested with real sound devices |
| 3 | Speech recognition, local and through providers | Done |
| 4 | Translation with context, glossary and styles | Done |
| 5 | Subtitle window | Done |
| 6 | Voices, scheduling, ducking | Done |
| 7 | Speakers, history, search, corrections, export | Done |
| 8 | Setup program, portable folder, icons, documents, release checks | Done, not signed |

## Completed features

- **Sound**: everything the computer plays, one application, one playback device, or the microphone. LINGUA never hears its own voice.
- **Recognition**: four local models, the language is detected and followed when it changes, previews while somebody speaks, live text with a streaming model, OpenAI, ElevenLabs and compatible servers.
- **Translation**: small quick translators for 15 languages, Hy-MT3 for the careful version, OpenAI, DeepL, Google Cloud and compatible servers. The last lines and the glossary travel with every line to the translators that can use them, and the names of the speakers to OpenAI and compatible servers.
- **Voices**: 32 local voices for 33 of the 48 languages, and the voices of Windows, OpenAI, ElevenLabs, Google Cloud, Azure and compatible servers. One can be chosen for each language and, where a language has several, for each speaker, with samples, speed, pitch and volume.
- **Subtitles**: a window above all others, which can be moved, resized, locked and clicked through, with styles, original and translation.
- **Afterwards**: history, search, corrections, names for speakers, new translations and voices for single lines, export as SRT, WebVTT and text.
- **Interface**: 16 languages. A check in the tests finds texts without a translation, also those that the backend writes.
- **Control**: setup with four steps, shortcuts that work everywhere, icon beside the clock, performance panel with measured numbers, tables that compare the providers, privacy settings.
- **Failures**: a missing voice, a lost network, a wrong key, a removed sound device or a crash of the program lose neither the original text nor the volume of the other programs.

## Known issues

- **Cloud providers were tested only against simulated servers** that follow their documentation. Nobody has used a paid account yet.
- **The voices were checked by a recogniser, not by ear.** It understood every line. How pleasant a voice is, only a listener can say.
- **An AI has translated the interface.** Nobody who grew up with one of the languages has read all of its texts yet.
- **The programs are not signed**, so Windows warns when somebody downloads them.
- **Nonstop speech costs accuracy, most of all in *Fast*.** LINGUA cuts it into short lines so that nobody has to wait, and the recogniser hears less context then. *Balanced* and *Accurate* recognise such a line together with the one before it, which leaves 6.1 % wrong words in Vietnamese and in English instead of 8.1 % and 6.9 %. In *Fast* that would take too long.
- **The quick packs see one line at a time.** In *Fast* and *Balanced* they also write the finished line of many pairs, such as English into Vietnamese, so a pronoun can be wrong there. *Accurate* gives every line to the large model, which reads the lines before.
- **Music and noises can still turn into words**, but seldom. LINGUA leaves out lines in which nobody speaks, and 16 of 95 inventions got through ([measurements](ARCHITECTURE.md#lines-in-which-nobody-speaks)). A voice that nobody can understand counts as speech, and the recogniser guesses its words. In one of [two films](#two-films) that still happened nine times in five minutes. In return, a single word that is shouted, laughed or covered by loud music can be lost.
- **Speakers can be mixed up**, mostly in short lines and under loud music. A man with a light voice can get the voice of a woman ([measurements](ARCHITECTURE.md#who-speaks)). Each speaker can be given another voice by hand.
- **Names and numbers** are the most frequent mistakes of the local recognisers.
- **15 of the 48 languages have no local voice**: Thai, Malay, Norwegian, Serbian, Hebrew, Persian, Urdu, Bengali, Tamil, Telugu, Filipino, Khmer, Lao, Burmese and Cantonese. Windows has voices for Thai, Malay, Norwegian, Hebrew, Tamil and Cantonese, and Azure and ElevenLabs list all 15 ([README](README.md#languages)).
- **Chinese** is the weakest language of the recommended recogniser. It also has only one local voice, so all speakers share it.
- ***Auto detect* knows 14 languages** with the recommended model. Thai, Russian, Hindi, Indonesian and Malay need Qwen3-ASR or Whisper small as well. Parakeet also writes Russian, but only when Russian is chosen by hand.
- **Live text needs recognition on this computer.** Cloud services charge for every request, so they get only finished lines.
- **ElevenLabs** had announced that its old default voices end on 31 December 2026. LINGUA reads the list of the account, so only a stored choice can be lost.
- LINGUA was developed and measured on one computer with Windows 11. Windows 10, other sound cards and processors without AVX2 were not tried.

## Remaining tasks

Nothing of the plan is open. These steps would help most:

1. Try every cloud provider with a real account.
2. Let people who speak the language listen to the voices, Vietnamese first.
3. Sign the programs.
4. Choose a licence for the repository.
5. Let native speakers read the interface, one language after the other.
6. A streaming recogniser as good as Cohere Transcribe would make the final text as quick as the live text.

## Next concrete action

Version 0.3.1 repaired what [two films](#two-films) had shown in 0.3.0: words that nobody says, and men with the voice of a woman. Version 0.3.2 gives everybody a voice who appears late in [a long film](ARCHITECTURE.md#who-speaks). When it is published, repeat with its files what was done with those of 0.3.0. They were downloaded from GitHub, and their checksums were compared. A script that operates the finished program, and that is not part of this repository, then repeated every step with them: 135 of 135 passed. Among other things, it changes the language of the interface, hides the subtitles and brings them back, and takes the web view away from a running session.

A first user has installed 0.2.0 over 0.1.0 and used it with real videos. That has shown two things that are hard to find out: how hidden subtitles come back, and why a video in the user's own language gets no translation. Version 0.3.0 says both in the program itself, and both guides explain them.

Nobody has tried these yet:

1. One whole hour without a break ([scenario 10](docs/MANUAL_TESTS.md#10-a-long-session)). The longest session so far took [42 minutes](#a-long-session).
2. Another default device in Windows, or one that is unplugged, during a session ([scenario 7](docs/MANUAL_TESTS.md#7-another-device)). A script has moved the video and the voice to [other devices](#another-playback-device).
3. Windows 10.

Try them with the [published version](https://github.com/Nhat12072002/LINGUA-real-time-AI-video-translator/releases/latest), and write down what went wrong. Then continue with the first remaining task.

## Commands to run

```powershell
npm ci                                # once
npm run preview:ui                    # the interface with sample data, in a browser
npm run app                           # the application
npm run release                       # setup program and portable folder in release/

npm run typecheck; npm run lint; npm test
cd src-tauri
cargo test --workspace
cargo clippy --workspace --all-targets
cargo fmt --all --check
```

## Where to look

| You want to change | Files |
| --- | --- |
| When a line begins and ends | `src-tauri/crates/lingua-audio/src/dsp/segmenter.rs` |
| What happens to a line on its way | `src-tauri/crates/lingua-engine/src/session/`: `listen.rs`, `write.rs`, `recognize.rs`, `sketch.rs` (quick drafts), `translate.rs`, `voice.rs`, in this order |
| Local models | `src-tauri/crates/lingua-local/src/catalog.rs`, and a folder for each job |
| Cloud providers | `src-tauri/crates/lingua-providers/src/`, one file for each provider |
| Database | `src-tauri/crates/lingua-store/src/` |
| Commands of the interface | `src-tauri/crates/lingua-app/src/`, `src-tauri/src/commands.rs`, `src/lib/ipc.ts` |
| Windows, tray, shortcuts | `src-tauri/src/` |
| Pages | `src/pages/`, building blocks in `src/components/ui/` |

`git log --first-parent main` shows one entry for every feature, and the branch behind it shows the steps.

## Measurements

On a laptop with a Ryzen 5 5600H (6 cores, 12 threads), 32 GB of memory, no usable graphics card, Windows 11.

### From the word to the subtitle and the voice

While somebody speaks, a word is on the screen after 0.3 to 0.4 s, and its first translation with it. The tables count in seconds from the end of a line. "Half" is the median, and "9 of 10" the time within which nine of ten lines were ready.

The engine with everything on the computer and the live text on, one recording of 80 s for each language, while other programs used 20 to 32 % of the processor (`cargo run --release -p lingua-app --example latency`, see [DEVELOPMENT.md](DEVELOPMENT.md)):

| | Lines | Length of a line | Original: half | Translation: half | 9 of 10 | Voice ready: half | Voice begins: half | 9 of 10 | Memory |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| *Fast*, English to Vietnamese | 28 | 2.7 | 0.23 | 0.17 | 0.33 | 0.49 | 1.04 | 2.5 | 2.5 GB |
| *Fast*, Vietnamese to English | 28 | 2.5 | 0.24 | 0.25 | 0.33 | 0.31 | 0.35 | 0.9 | 2.6 GB |
| *Balanced*, English to Vietnamese | 20 | 3.3 | 0.35 | 0.34 | 0.76 | 0.86 | 1.65 | 5.2 | 2.6 GB |
| *Balanced*, Vietnamese to English | 19 | 4.0 | 0.34 | 1.20 | 2.33 | 1.26 | 1.53 | 2.9 | 4.3 GB |
| *Accurate*, English to Vietnamese | 10 | 6.7 | 0.57 | 2.83 | 5.22 | 3.92 | 5.00 | 6.8 | 4.3 GB |
| *Accurate*, Vietnamese to English | 9 | 9.1 | 0.56 | 1.98 | 4.14 | 2.70 | 2.84 | 4.8 | 4.2 GB |

- "Translation" is the version that stays. Where the large model writes it, the quick one has been on the screen since the original was complete. In *Fast* it can be there before the careful original, because it was made from the live text.
- On a computer with less other work (6 to 20 %) *Accurate* had half of its Vietnamese translations after 1.6 s, and in *Balanced* the voice began after 1.2 s.
- A voice that is ready still waits until the line before it has been spoken. Vietnamese takes longer to say than English, which explains most of the time between "ready" and "begins".
- Without the live text, *Fast* needs 1.7 GB, and its subtitles are complete up to a tenth of a second sooner.

The finished program, four sessions of six minutes one after the other, with the voice on, while other programs were working. "Subtitle" is the first complete translation:

| | Lines | Subtitle: half | 9 of 10 | Voice begins: half | 9 of 10 |
| --- | ---: | ---: | ---: | ---: | ---: |
| *Fast*, English to Vietnamese | 115 | 0.27 | 0.62 | 1.07 | 2.3 |
| *Fast*, Vietnamese to English | 142 | 0.21 | 0.32 | 0.38 | 1.7 |
| *Balanced*, English to Vietnamese | 76 | 0.65 | 1.01 | 1.66 | 4.9 |
| *Balanced*, Vietnamese to English | 89 | 0.33 | 0.74 | 1.94 | 3.6 |

No line was given up, and every line was spoken. The memory grew by less than 30 MB during a session, mostly for the recordings of spoken lines, which are limited to 25 MB, and was given back afterwards.

The same recording from English into Vietnamese in the program itself: version 0.1.0 needed 2.1 s for a subtitle and showed nothing before the end of a sentence. Version 0.2.0 needs 0.4 s, and live text is there from the first word on.

### A long session

The last build before 0.3.0 translated recorded speech from English into Vietnamese in the *Balanced* mode, with a voice, and was measured once a minute. After 42 minutes somebody switched the computer off. Until then:

- 652 lines were translated, and the session was listening at every measurement.
- The program used 2,666 MB in the second minute and 2,704 MB in the last one. The interface moved between 368 and 518 MB, without a steady growth.
- The delays did not grow. The median of the subtitles moved between 0.4 and 1.1 s, and that of the voice between 0.8 and 2.7 s.

### Two films

Parts of two films from the Blender Foundation, translated from English into Vietnamese in the *Balanced* mode. A browser played the films, once for the published 0.3.0 and once for the program of 0.3.1:

| Film | Version | Lines | Of these, words that nobody says | Speakers with a fitting type of voice | Median delay of the subtitle |
| --- | --- | ---: | ---: | ---: | ---: |
| Tears of Steel, 3 minutes | 0.3.0 | 20 | 5 | 3 of 7 | 0.4 s |
| | 0.3.1 | 14 | 0 | 6 of 7 | 0.3 s |
| Elephants Dream, 5 minutes | 0.3.0 | 38 | 11 | 0 of 2 | 0.4 s |
| | 0.3.1 | 36 | 9 | 2 of 2 | 0.3 s |

- What is left in *Elephants Dream* is not music. The voice detector and the sound model both hear a voice there, for seconds, but the film has no subtitle for it. The recogniser then guesses the words.
- 0.3.0 judged a voice by its pitch, and took the older men for women as well. The young man in *Tears of Steel*, who has a light voice and shouts, still gets the voice of a woman.
- In the argument at the beginning of *Tears of Steel*, every recognised line went to the right one of the two people. The two people in *Elephants Dream* became one speaker.
- Small differences in the sound change the result. When both versions got a copy of it in mono with 16 kHz, 0.3.0 invented 2 and 6 lines, and 0.3.1 none and 5. The young man in *Elephants Dream* then was a speaker of his own, with the voice of a woman.

### Another playback device

The program of 0.3.1 translated a recording and spoke the translation, while a script moved both to other playback devices of the same computer: its speakers, which are the default device of Windows, and two monitors. After every step, the script measured for 24 seconds what each program played on each device.

| Step | The video was heard on | The voice was heard on | New lines |
| --- | --- | --- | ---: |
| Both on the default device | Speakers | Speakers | 6 |
| The video moves to another device | Monitor 1 | Speakers | 10 |
| The voice follows it | Monitor 1 | Monitor 1 | 6 |
| The video moves on | Monitor 2 | Monitor 1 | 8 |
| The device chosen for the voice does not exist | Monitor 2 | Speakers, and a message says why | 9 |
| The voice goes back to the default device | Monitor 2 | Speakers | 6 |
| LINGUA listens only to the device of the video | Monitor 2 | Speakers | 10 |

The session listened all the time, and nothing was heard on a wrong device. Nobody has changed the default device of Windows during a session yet, or unplugged one.

### Sound

Measured with tones at -40 dBFS from another process.

| Question | Result |
| --- | --- |
| Does the capture of everything contain LINGUA itself? | No |
| Which devices does it cover? | All playback devices, not only the default one |
| Is it taken before or after the volume of an application? | After. A volume of 0.5 gives -6 dB, and a real mute gives digital silence |
| Is a very low volume still usable? | Yes. At 0.001 the tone is still about 50 dB above the noise floor |

For this reason *Mute* sets the volume of another program to a tiny value and gives the recogniser the opposite gain. A real mute would silence the recogniser too. Capturing one device contains the voice of LINGUA when it plays there. LINGUA then listens to all applications instead, and the page says so.

### Models

Other programs used most of the processor during these measurements, so an idle computer is faster.

| Job | Model | Result |
| --- | --- | --- |
| Recognition | Cohere Transcribe 2 Nano, int8 | 6.1 % wrong words in English and in Vietnamese when somebody speaks without a pause (FLEURS, cut by *Balanced*). Shorter pieces make more mistakes: 7.8 % in English in *Fast* |
| | Whisper large v3 turbo | Slower than real time, so LINGUA does not offer it |
| Live text | Nemotron 3.5 Streaming with a graph of its own | A word is on the screen after 0.3 to 0.4 s, 15 % wrong words in Vietnamese and 9 % in English. Good for reading along, not as the final text |
| Translation | Quick packs, one thread | 7 to 10 ms (Vietnamese to English) and 23 to 39 ms (English to Vietnamese) for a sentence of 17 words |
| | Hy-MT3 1.8B, four threads | 3 to 4 s for the same sentence, so it starts to read before the line is complete |
| Voices | Supertonic 3 with a graph of its own | 0.16 to 0.22 s of work for one second of speech, a line of 2 s is ready after 0.34 s |
| | Piper and Paradee | 0.02 to 0.10 s of work for one second of speech |

In 40 lines of colloquial Vietnamese film dialogue the quick translation into English lost the meaning of 20, and Hy-MT3 with the lines before of 11. From English into Vietnamese both were wrong in 7 of 50.

## Decisions that were expensive to find

- **sherpa-onnx cannot run every model as fast as this computer could.** Cohere Transcribe 2, Nemotron and Supertonic therefore run directly on ONNX Runtime, two of them with graphs that were rebuilt for LINGUA. [scripts/models](scripts/models/README.md) tells how. The changed graphs contain no weights and fit only the pinned version of the files.
- **There is one `onnxruntime.dll`** for sherpa-onnx and for the crate `ort`. Two versions in one process crash.
- **Everything local runs inside the LINGUA process.** Servers for models would need ports, updates and a clean-up after a crash.
- **The final text comes from a careful model, the live text from a quick one.** No single model was good at both. The careful one replaces what the quick one has written.
- **One account serves recognition, translation and voice**, so that a key is entered only once.
- **A line may be cut at a dip between two words** when nobody pauses. Longer lines would be a little more accurate, but the listener waits for them.
