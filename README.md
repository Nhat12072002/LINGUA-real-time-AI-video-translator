# LINGUA

**Live translation of everything your computer plays.**

![Platform](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078D4)
![Rust](https://img.shields.io/badge/Rust-1.94%2B-B7410E)
![Tauri](https://img.shields.io/badge/Tauri-2-24C8DB)
![React](https://img.shields.io/badge/React-19-61DAFB)
![TypeScript](https://img.shields.io/badge/TypeScript-strict-3178C6)
![Status](https://img.shields.io/badge/status-in%20development-F59E0B)

LINGUA is a Windows desktop application that translates videos, streams and calls while they play. It listens to the sound of the computer, recognises what is said, translates it with the context of the conversation, and shows subtitles in a floating window above any program. If you like, it also speaks the translation with an AI voice and turns down the original sound meanwhile.

There is nothing to upload, no file to choose and no browser extension to install. If you can hear it, LINGUA can translate it: YouTube, streaming sites, video calls, VLC, games.

Everything can run on your own computer, without an account and without costs. If you prefer a cloud service, you can choose one for each step: recognition, translation and voice.

> **Project status: in active development.** The engine, the providers, the local models, the database and the subtitle overlay are built and tested. The main window is being connected to them right now, and there is no installer yet. The [feature list](#features) says what works today. This page calls a feature available only after it has been tested.

## Contents

- [Features](#features)
- [How it works](#how-it-works)
- [Requirements](#requirements)
- [Getting started](#getting-started)
- [Local models](#local-models)
- [Cloud providers](#cloud-providers)
- [Languages](#languages)
- [Performance](#performance)
- [Privacy and security](#privacy-and-security)
- [Development](#development)
- [Troubleshooting](#troubleshooting)
- [Roadmap](#roadmap)
- [Copyright and responsible use](#copyright-and-responsible-use)
- [Licence](#licence)

## Features

| | Feature | State |
| --- | --- | --- |
| **Audio** | Listen to all applications, one application, one playback device or a microphone | Tested on real devices |
| | LINGUA never hears its own voice, so there is no feedback loop | Tested on real devices |
| | Keep, lower or mute the original sound while a translated voice speaks. The old volume always comes back, even after a crash | Tested on real devices |
| **Recognition** | Four local models with up to 99 languages, automatic choice of the best one | Tested with real recordings |
| | Automatic language detection, live preview while a sentence is still spoken | Tested |
| | OpenAI, ElevenLabs and every server with the OpenAI interface | Tested against simulated servers |
| **Translation** | Local model that knows the previous lines of the conversation | Tested with real dialogue |
| | OpenAI, DeepL, Google Cloud and compatible servers | Tested against simulated servers |
| | Translation styles, glossary, character names, terms that must stay as they are | Tested |
| **Voice** | Eleven local voices, the voices of Windows, OpenAI, ElevenLabs, Azure and Google Cloud | Local and Windows voices tested, cloud voices against simulated servers |
| | A voice of its own for every speaker, matched to the original voice | Tested |
| | Lines are spoken in order, never at the same time, and a little faster when they fall behind | Tested |
| **Subtitles** | Floating window: original, translation or both, with fonts, colours, outline, background, size, width and delay | Tested in the interface preview |
| | Movable, resizable, lockable, and transparent for the mouse | In progress |
| **History** | Local database with search, corrections, export as SRT, WebVTT and text | Tested, pages in progress |
| **Application** | Main window with dashboard, live page, voice library, history, subtitle studio, glossary and settings | In progress |
| | Keyboard shortcuts, tray icon, installer | In progress |

"Simulated servers" means that the requests and answers follow the official documentation of the provider, but no paid account was used yet.

## How it works

```mermaid
flowchart LR
    A[Sound of the computer] --> B[Capture<br/>WASAPI loopback]
    B --> C[Voice detection<br/>and segmentation]
    C --> D[Speech<br/>recognition]
    D --> E[Speaker and<br/>language tracking]
    E --> F[Translation<br/>context, glossary]
    F --> G[Subtitle overlay]
    F --> H[Voice synthesis]
    H --> I[Scheduler] --> J[Speakers or<br/>headphones]
    I -. lowers the original sound .-> A
```

1. **Capture.** Windows hands LINGUA the sound of all programs except LINGUA itself. A dubbed voice can therefore never return to the recogniser.
2. **Segmentation.** A neural voice detector separates speech from music and noise. Pauses decide where a line ends.
3. **Recognition.** Every line is turned into text. While a sentence is still being spoken, a preview appears.
4. **Translation.** The last lines, the names of the speakers and your glossary travel with the text, so that pronouns, names and tone stay consistent.
5. **Output.** Subtitles appear at once. With dubbing, a voice is generated line by line and scheduled so that lines never overlap and never play long after the scene.

Each stage has bounded queues. When a service is slow, LINGUA drops the oldest unfinished work instead of falling further and further behind, and it tells you about it.

[ARCHITECTURE.md](ARCHITECTURE.md) explains the parts, the threads, the contracts between them and the reasons for the main decisions.

## Requirements

| | Minimum | Recommended for local models |
| --- | --- | --- |
| System | Windows 10 version 2004, 64 bit | Windows 11 |
| Processor | 64 bit | 6 cores from 2020 or later |
| Memory | 8 GB | 16 GB |
| Free disk space | | 3 GB for the recommended models |
| Graphics card | Not needed | Not needed |
| Internet | Only for downloads and cloud services | Only for the first download |

LINGUA uses the WebView2 runtime, which is part of Windows 11 and of every updated Windows 10.

## Getting started

There is no installer yet. To run LINGUA from its source you need:

| Tool | Install with |
| --- | --- |
| [Git](https://git-scm.com) | `winget install Git.Git` |
| [Node.js](https://nodejs.org) 22.12 or newer | `winget install OpenJS.NodeJS.LTS` |
| [Rust](https://rustup.rs) 1.94 or newer with the MSVC toolchain | `winget install Rustlang.Rustup` |
| Visual Studio Build Tools with the workload "Desktop development with C++" | `winget install Microsoft.VisualStudio.2022.BuildTools`, then select the workload in the installer |

```powershell
git clone https://github.com/Nhat12072002/LINGUA-real-time-AI-video-translator.git
cd LINGUA-real-time-AI-video-translator
npm ci
npm run preview:ui
```

This opens the interface with sample data in the browser. It needs only Node.js, no sound card and no models.

`npm run app` compiles and starts the desktop application. The first build takes several minutes. At the moment it starts without its main window, because the window is the part that is being connected now.

## Local models

LINGUA runs all models inside its own process. There is no server to start, no Python and no graphics card requirement. The models are downloaded once from fixed revisions, checked with SHA-256, and used offline afterwards.

| Job | Model | Languages | Download | Licence |
| --- | --- | --- | --- | --- |
| Recognition | **Cohere Transcribe 2 Nano** (recommended) | 14, Vietnamese, Chinese, Japanese and Korean included | 955 MB | Apache-2.0 |
| | Parakeet TDT 0.6B v3 | 25 European languages, with word times | 672 MB | CC-BY-4.0 |
| | Qwen3-ASR 0.6B | 30, with Thai, Hindi, Indonesian and Malay | 987 MB | Apache-2.0 |
| | Whisper small | 99 | 375 MB | MIT |
| Translation | **Hy-MT3 1.8B** (recommended) | All languages of LINGUA | 1.26 GB | Apache-2.0 |
| Quick translation | One small pack for each language, trained by Mozilla for Firefox | Vietnamese, Chinese, Japanese, Korean, Thai, French, German, Spanish, Portuguese, Italian, Russian, Arabic, Hindi, Indonesian, each with English | 30 to 87 MB | MPL-2.0 |
| Voices | **Supertonic 3** (recommended), ten voices | 31, Vietnamese included. No Chinese, Thai or Malay | 145 MB | OpenRAIL-M |
| | Piper VAIS1000, one voice | Vietnamese | 64 MB | CC-BY-4.0 |
| Speakers | **CAM++** (recommended) | Any | 28 MB | Apache-2.0 |
| Voice detection | Silero VAD | Any | Part of LINGUA | MIT |

With "Automatic", LINGUA uses the best installed recognition model for the language that is spoken. When the language is detected, Cohere Transcribe listens first, and Qwen3-ASR or Whisper takes over as soon as it hears a language that Cohere does not know.

The quick translation needs milliseconds instead of seconds, so a first translation appears while somebody is still speaking: on a laptop with a Ryzen 5 5600H about 20 ms for a sentence of 14 words from English into Vietnamese, and 50 to 100 ms from Japanese into Vietnamese, which takes two packs. Who writes the finished line depends on "Speed or accuracy":

| | Quick translation | Hy-MT3 1.8B |
| --- | --- | --- |
| **Fast** | Every language that has a pack | The other languages |
| **Balanced** | Languages where it is as good as the large model: from English, French, German, Spanish and others, for example into Vietnamese | From Vietnamese, and from or into Chinese, Japanese, Korean, Thai and Hindi |
| **Accurate** | Nothing. It only shows the first version | Every line |

The difference is largest in colloquial Vietnamese: in 40 lines of film dialogue, the quick translation into English missed the meaning of 20, and Hy-MT3, which reads the lines before as well, of 11. From English into Vietnamese both were wrong in 7 of 50 lines.

A line with a term of your glossary always goes to the large model, because the small ones cannot use it.

## Cloud providers

A provider is entered once and can do several jobs. Every job can use another provider, and local models can be mixed with cloud services.

| Provider | Recognition | Translation | Voice | Where to get a key |
| --- | :---: | :---: | :---: | --- |
| OpenAI | ● | ● | ● | [platform.openai.com](https://platform.openai.com/api-keys) |
| DeepL | | ● | | [deepl.com](https://www.deepl.com/your-account/keys) |
| Google Cloud | | ● | ● | [console.cloud.google.com](https://console.cloud.google.com/apis/credentials) |
| ElevenLabs | ● | | ● | [elevenlabs.io](https://elevenlabs.io/app/developers/api-keys) |
| Azure Speech | | | ● | [portal.azure.com](https://portal.azure.com/#create/Microsoft.CognitiveServicesAIFoundry) |
| OpenAI-compatible server | ● | ● | ● | Your own server, or for example Groq |
| Windows voices | | | ● | No key needed |

The OpenAI-compatible connection covers local servers as well: Ollama, LM Studio, speaches and other faster-whisper servers, Kokoro-FastAPI, LocalAI.

The interface shows only what the chosen provider really supports. Speed, pitch and volume of a voice always work, because LINGUA changes them itself when the provider cannot.

Cloud providers charge for their services. LINGUA is not affiliated with any of them.

## Languages

Seventeen languages are the guaranteed core: Vietnamese, English, Chinese (Simplified and Traditional), Japanese, Korean, Thai, French, German, Spanish, Portuguese, Italian, Russian, Arabic, Hindi, Indonesian and Malay. Thirty-one more are available, depending on the selected services.

The spoken language can be detected automatically, also when it changes within a video.

## Performance

Measured on a laptop with a Ryzen 5 5600H (6 cores), 32 GB of memory and no usable graphics card. The real-time factor is processing time divided by audio time: 0.1 means that ten seconds of speech take one second.

| Step | Result |
| --- | --- |
| Recognition, Cohere Transcribe 2 Nano | Real-time factor 0.05 to 0.16 |
| Recognition, Parakeet TDT 0.6B v3 | Real-time factor 0.07 to 0.22 |
| Recognition, Whisper small | Real-time factor 0.5 to 0.9 |
| Translation of a subtitle line, Hy-MT3 1.8B | One to two seconds |
| Voice, Supertonic 3 | Real-time factor 0.35 to 0.55 |

LINGUA measures its own delays while it runs and shows them. It never displays an estimated number as a measured one.

## Privacy and security

- **Audio is never written to disk.** It is processed in memory and then forgotten.
- **Recording is never hidden.** While LINGUA listens, the window shows what it listens to, where the data goes, and a stop button.
- **The microphone stays off** unless you select it as the source.
- **Cloud services are your choice.** Before you select one, LINGUA says what is sent to whom. With "Local only", every connection that leaves the computer is refused.
- **API keys live in the Windows Credential Manager.** They are never written to a file, a log or the database, and the interface never gets them back. A key goes only to the address you entered it for.
- **Transcripts stay on this computer** in a local database. You can delete a session or everything, or switch the history off. Deleted text is overwritten.
- **No telemetry.** LINGUA contacts only the providers that you configure, and the servers that keep the models when you download one: Hugging Face, GitHub, and the public store of Mozilla at Google.

| What | Where |
| --- | --- |
| Settings, history, glossary | `%APPDATA%\app.lingua.desktop\lingua.db` |
| Downloaded models | `%LOCALAPPDATA%\app.lingua.desktop\models` |
| Technical logs, without keys and without transcripts | `%LOCALAPPDATA%\app.lingua.desktop\logs` |
| API keys | Windows Credential Manager, `LINGUA/connection/…` |

## Development

### Structure

```
src/                       Interface: React, TypeScript, Tailwind CSS
  app/                     Frame of the main window
  pages/                   One folder per page
  components/              Building blocks and shared parts
  overlay/                 The subtitle window
  stores/                  Mirror of the backend state
  types/bindings/          Types generated from Rust
src-tauri/                 Desktop shell: windows, tray, shortcuts, commands
  crates/
    lingua-types/          Domain model shared by every part
    lingua-audio/          Capture, analysis, playback, volume per application
    lingua-providers/      Provider interfaces and cloud providers
    lingua-local/          Models that run on this computer, downloads
    lingua-engine/         The live pipeline
    lingua-store/          Database, credentials, export
    lingua-app/            Application services behind the interface
tests/preview/             The interface with sample data
```

### Commands

| Command | Purpose |
| --- | --- |
| `npm run preview:ui` | Interface with sample data in the browser |
| `npm run app` | Start the desktop application with live reload |
| `npm test` | Tests of the interface |
| `npm run typecheck`, `npm run lint` | Static checks of the interface |
| `npm run types` | Generate the TypeScript types from Rust |
| `cargo test --workspace --lib` (in `src-tauri`) | Tests of the backend |
| `cargo clippy --workspace --all-targets` (in `src-tauri`) | Static checks of the backend |

More than 600 automated tests cover the pipeline, the providers, the database and the interface. They need no network, no sound card and no key.

Tests with the real models run when `LINGUA_TEST_MODELS` points to a folder with the downloaded models.

The audio engine can be checked on a real sound card. The tone is quiet:

```powershell
cd src-tauri
# Terminal 1: plays a tone for 20 seconds and prints its process id
cargo run -p lingua-audio --example audio_check -- tone 1000 0.01 20
# Terminal 2: captures the tone, speaks over it, lowers it and mutes it
cargo run -p lingua-audio --example audio_check -- verify <process id>
```

### Working on the code

- Every change is made on a branch (`feat/…`, `fix/…`, `docs/…`) and merged into `main` with a merge commit after all checks have passed.
- Commit messages follow [Conventional Commits](https://www.conventionalcommits.org).
- The Rust types in `lingua-types` are the contract between backend and interface. Change them there and run `npm run types`.
- A new provider is one file in `lingua-providers` plus one line in the registry. Nothing else changes.
- [DEVELOPMENT_PROGRESS.md](DEVELOPMENT_PROGRESS.md) records measurements, decisions, known limits and the next steps.

## Troubleshooting

| Problem | Reason and solution |
| --- | --- |
| No subtitles although a video plays | The program may protect its sound from capture. LINGUA then receives silence and cannot change that. Try another program, for example a browser instead of a store app. |
| `link.exe` not found while compiling | The workload "Desktop development with C++" is missing in the Visual Studio Build Tools. |
| The first build stops while downloading a library | The build fetches prebuilt DLLs of sherpa-onnx and ONNX Runtime from GitHub. Check the internet connection or the proxy and run it again. |
| A program cannot be turned down while LINGUA speaks | Its sound bypasses the volume mixer of Windows (exclusive mode, some HDMI receivers). |
| Port 1420 is already in use | Another development server is running. Close it, then start `npm run app` again. |

## Roadmap

- [x] Audio engine: capture, segmentation, playback, volume per application
- [x] Local recognition, translation, voices and speaker identification
- [x] Cloud providers behind the same interfaces
- [x] Live pipeline with context, glossary, speakers, scheduling and recovery from failures
- [x] Database, credential storage, export
- [x] Design system and subtitle overlay
- [ ] Main window connected to the engine
- [ ] All pages: dashboard, live page, voices, history, studio, glossary, settings, first-run setup
- [ ] End-to-end tests with real videos
- [ ] Installer and first release

## Copyright and responsible use

LINGUA uses the audio capture that Windows offers to applications. It does not bypass copy protection, does not read protected streams and does not touch the content of a browser. If a program protects its sound from capture, LINGUA hears silence.

You are responsible for having the right to translate the content that you play. Generated voices are artificial. Tell your audience when you share them.

## Licence

No open-source licence has been chosen yet. All rights are reserved by the author until a licence file is added.

The models and libraries have their own licences. The models are listed under [Local models](#local-models). They are downloaded from their publishers and are not part of this repository, except for the small Silero voice detector (MIT).
