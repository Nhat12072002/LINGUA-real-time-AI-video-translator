# Development progress

Read this first when you continue work on LINGUA.

## Status

| Phase | Content | State |
| --- | --- | --- |
| 1 | Workspace, shared types, tooling | Done |
| 2 | Audio capture, analysis, playback, per-application volume | Done, tested on real devices |
| 3 | Local speech recognition | Recogniser works and is measured, model management in progress |
| 4 | Translation | Local model measured, integration in progress |
| 5 | Subtitle overlay | Planned |
| 6 | Voice dubbing | Playback and scheduling done, voices in progress |
| 7 | Speakers, glossary, history, export | Building blocks done |
| 8 | Installer, documentation, release checks | Planned |

## Facts measured on the development machine (2026-12-23)

Windows 11 build 26300, Ryzen 5 5600H (6 cores), 32 GB memory, no usable graphics card.

### Audio

Tones at -40 dBFS, separate player process.

| Question | Result |
| --- | --- |
| Does process loopback in exclude mode hear LINGUA itself? | No. |
| Which devices does process loopback cover? | All playback devices, not only the default one. |
| Is capture taken before or after the application volume? | After. Volume 0.5 gives -6 dB, a real mute gives digital silence. |
| Is a very low volume still usable? | Yes. At volume 0.001 the tone is still about 50 dB above its noise floor, so a matching gain restores it. |
| Do packets stop when nothing plays? | Not for process loopback, even after the target process has ended. |

Consequences:

- System capture uses process loopback with LINGUA excluded. No feedback loop, no restart when the output device changes.
- "Mute original" sets the application volume to a tiny value and applies the inverse gain to the captured signal. A real mute would silence the recogniser too.
- Capturing one device uses endpoint loopback, which does contain LINGUA's own voice when it plays on that device.

### Speech recognition on the CPU

Real-time factor (RTF) is processing time divided by audio time. Lower is faster. Four threads.

| Model | RTF | Languages | Remarks |
| --- | --- | --- | --- |
| Cohere Transcribe 2 Nano, int8 | 0.05 to 0.16 | 14, with Vietnamese, Chinese, Japanese, Korean, Arabic | Correct on all test recordings. Default. |
| Parakeet TDT 0.6B v3, int8 | 0.07 to 0.22 | 25 European | Does not report the language. |
| Whisper small, int8 | 0.5 to 0.9 | 99 | Weak in Vietnamese. |
| Whisper base, int8 | 0.15 to 0.3 | 99 | Drops sentences. |
| Whisper large v3 turbo, int8 | 1.2 to 1.6 | 99 | Slower than real time. |

sherpa-onnx 2.0.4 cannot run Cohere Transcribe 2, so LINGUA runs it directly on ONNX Runtime.

### Translation on the CPU

Hy-MT3 1.8B, int4: about 30 ms per prompt token and 47 ms per written token with six threads. A subtitle line takes one to two seconds. Vietnamese results are natural.

### Voices on the CPU

Supertonic 3, 5 steps: RTF 0.35 to 0.55. Vietnamese is understood almost perfectly by the recogniser when every sentence is generated on its own at speed 1.25. Several sentences at once produce long gaps and missing words.

## Decisions

- Rust workspace in `src-tauri/crates`. The Tauri application is a thin shell on top.
- TypeScript types are generated: `cargo test -p lingua-types` writes `src/types/bindings/`.
- One connection (account) can serve recognition, translation and speech, so a key is entered once.
- Everything local runs inside the LINGUA process. No helper servers.
- LINGUA ships one `onnxruntime.dll`, used by sherpa-onnx and by the `ort` crate.

## Commands

```
cd src-tauri
cargo test -p lingua-types       # also regenerates the TypeScript types
cargo test --workspace --lib
```
