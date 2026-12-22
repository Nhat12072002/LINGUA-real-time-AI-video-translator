# LINGUA

**Live translation of everything your computer plays.**

LINGUA is a Windows desktop application. It listens to the sound of any video, stream or call, recognises what is said, and shows translated subtitles in a floating window. It can also speak the translation with an AI voice.

It works with every program that plays sound: YouTube, streaming sites, browsers, VLC and other players. There is nothing to upload and no browser extension to install.

> **Project status: in active development.** The audio engine, the domain model and the first local speech recogniser are finished and tested. The application window, the translation pipeline and the installer are being built now. The [roadmap](#roadmap) shows what works today. This page describes a feature as available only after it has been tested.

## Contents

- [How it works](#how-it-works)
- [Roadmap](#roadmap)
- [Build and test](#build-and-test)
- [Project structure](#project-structure)
- [Privacy and copyright](#privacy-and-copyright)
- [Licence](#licence)

## How it works

```
Sound of the computer
  -> capture (WASAPI process loopback, without LINGUA's own voice)
  -> voice activity detection and segmentation
  -> speech recognition
  -> translation with context and glossary
  -> subtitles, and optionally a dubbed voice
```

- **No feedback loop.** LINGUA captures every program except itself, so a dubbed voice never returns to the recogniser.
- **Local or cloud.** Recognition, translation and voices sit behind the same interfaces. A service can run on your computer or at a provider that you choose.
- **Original sound under control.** Windows sets the volume per application. LINGUA uses that to keep, lower or mute the original sound while a translated voice plays, and restores it afterwards, even after a crash.

## Roadmap

| Area | State |
| --- | --- |
| Shared domain model with generated TypeScript types | Available |
| Capture of the whole system, one device, one application or a microphone | Available, tested on real devices |
| Segmentation, resampling, level metering, pitch and time stretching | Available |
| Playback of voice lines in order, with catch-up when it falls behind | Available |
| Per-application volume with safe restore | Available |
| Local speech recognition with Cohere Transcribe 2 Nano (14 languages) | Available as a library |
| Local translation and local voices | In progress |
| Cloud providers | In progress |
| Desktop window, subtitle overlay, settings, history | In progress |
| Installer | Planned |

## Build and test

Requirements:

- Windows 10 version 2004 or newer, or Windows 11, 64 bit
- [Rust](https://rustup.rs) 1.94 or newer with the MSVC toolchain
- Visual Studio Build Tools with the workload "Desktop development with C++"

```powershell
git clone https://github.com/Nhat12072002/LINGUA-real-time-AI-video-translator.git
cd LINGUA-real-time-AI-video-translator/src-tauri
cargo test --workspace --lib
```

The tests of `lingua-types` also write the TypeScript types to `src/types/bindings/`.

To check the audio engine on your own computer:

```powershell
# Terminal 1: plays a quiet tone for 20 seconds and prints its process id
cargo run -p lingua-audio --example audio_check -- tone 1000 0.01 20

# Terminal 2: captures the tone, speaks over it, lowers it and mutes it
cargo run -p lingua-audio --example audio_check -- verify <process id>
```

## Project structure

```
src/types/bindings/      TypeScript types, generated from Rust
src-tauri/crates/
  lingua-types/          Domain model shared by every part
  lingua-audio/          Capture, analysis, playback, per-application volume
  lingua-providers/      Interfaces of the services and the HTTP client
  lingua-local/          Models that run on this computer
  lingua-engine/         Queues, context, language and speaker tracking
```

Progress, measurements and decisions are recorded in [DEVELOPMENT_PROGRESS.md](DEVELOPMENT_PROGRESS.md).

## Privacy and copyright

- LINGUA uses the audio capture that Windows offers to applications. It does not bypass copy protection, does not read protected streams and does not touch the content of a browser. If a program protects its sound from capture, LINGUA hears silence.
- Audio is processed in memory and is not saved.
- API keys belong in the Windows Credential Manager, never in a file of this project.

You are responsible for having the right to translate the content that you play.

## Licence

No open-source licence has been chosen yet. All rights are reserved by the author until a licence file is added.
