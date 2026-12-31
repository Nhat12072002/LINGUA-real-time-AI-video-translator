# Development guide

How to build, run, test and change LINGUA. [ARCHITECTURE.md](ARCHITECTURE.md) explains how the parts work together.

- [Set up the computer](#set-up-the-computer)
- [Run it](#run-it)
- [Settings for developers](#settings-for-developers)
- [Tests](#tests)
- [Measure the delay](#measure-the-delay)
- [Work on the interface](#work-on-the-interface)
- [Recipes](#recipes)
- [Build a release](#build-a-release)
- [Rules](#rules)
- [Problems](#problems)

## Set up the computer

| Tool | Version | Install with |
| --- | --- | --- |
| Node.js | 22.12 or newer | `winget install OpenJS.NodeJS.LTS` |
| Rust, MSVC toolchain | 1.94 or newer | `winget install Rustlang.Rustup` |
| Visual Studio Build Tools | 2019 or newer, "Desktop development with C++" | `winget install Microsoft.VisualStudio.2022.BuildTools` |
| WebView2 | any | Part of Windows 11 |

This script checks all of them, says what is missing and installs the packages of the interface:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/setup.ps1
```

You need no Python, no CUDA and no FFmpeg. The first build downloads the libraries of ONNX Runtime and sherpa-onnx from GitHub.

## Run it

| Command | What it does |
| --- | --- |
| `npm run preview:ui` | The interface with sample data in the browser. No Rust, no models, no sound |
| `npm run app` | The application, with live reload of the interface |
| `npm run release` | The setup program and the portable folder, in `release/` |

The `dev` profile is optimized a little (`opt-level = 1`), because models without any optimization are too slow to try anything.

## Settings for developers

Copy `.env.example` to `.env`. `npm run app` and `npm run release` read it, and Git ignores it.

| Variable | Meaning |
| --- | --- |
| `LINGUA_HOME` | A folder for the database, the models and the logs. Such a copy runs beside an installed LINGUA and does not touch its data. API keys are still kept in the Windows Credential Manager |
| `LINGUA_LOG` | How much the log says, for example `warn,lingua=info,lingua_engine=debug`. Neither keys nor dialogue are ever logged |
| `LINGUA_TEST_MODELS` | A folder with downloaded models, for the tests that need them. `cargo test` does not read `.env`, so set this one in the terminal, see [Tests with the real models](#tests-with-the-real-models) |

There is no variable for an API key, on purpose. Keys are entered in the settings.

## Tests

```powershell
npm run typecheck
npm run lint
npm test                                    # all tests of the interface
npm test -- src/pages/history               # one folder

cd src-tauri
cargo test --workspace                      # all tests of the backend
cargo test -p lingua-engine                 # one crate
cargo clippy --workspace --all-targets
cargo fmt --all --check
```

They need no network, no sound card, no key and no model. GitHub runs all of them for every branch that is pushed ([checks.yml](.github/workflows/checks.yml)).

### What is tested where

Paths in this guide that begin with `crates/` are inside `src-tauri`.

| Place | What |
| --- | --- |
| `crates/lingua-engine/src/engine/tests.rs` | The live pipeline with fake services and a fake sound card: order, failures, drops, corrections, voices |
| `crates/lingua-app/tests/application.rs` | The whole application without a window: a restart, the keys, a session through a server that answers like OpenAI |
| `crates/lingua-providers` | Every provider against simulated answers that follow its documentation |
| `crates/lingua-store` | Migrations, search, export, the Credential Manager |
| `src/**/*.test.tsx` | The pages with a fake backend, used like a person would: by names and roles |

### Tests with the real models

They run only when `LINGUA_TEST_MODELS` names a folder, and most of them fail when their model is not in it. The example `fetch` downloads models into it; without names it prints the list. What stands behind the last `--` chooses the tests that need only these two models:

```powershell
cd src-tauri
cargo run -p lingua-local --example fetch -- C:\test-models hy-mt3-1.8b supertonic-3
$env:LINGUA_TEST_MODELS = "C:\test-models"
cargo test -p lingua-local -- translation::local translation::text_model speech::supertonic
```

The tests of the recognition and three tests of `lingua-app` also need recordings in a folder `test_wavs` beside the files of a model, for example `cohere-transcribe-2-nano\test_wavs`. `fetch` does not download any.

Windows brings an old `onnxruntime.dll` of its own, and a test program finds that one first. When such a test ends with a message about the API version, copy `onnxruntime.dll` and `sherpa-onnx-c-api.dll` from `target\debug` into the folder of the test program, which Cargo prints behind `Running`. The examples need no copy, because the build puts both files beside them.

### The sound card

The audio engine can be checked on a real device. The tone is quiet:

```powershell
cd src-tauri
# Terminal 1: plays a tone for 20 seconds and prints its process id
cargo run -p lingua-audio --example audio_check -- tone 1000 0.01 20
# Terminal 2: captures the tone, speaks over it, lowers it and mutes it
cargo run -p lingua-audio --example audio_check -- verify <process id>
```

## Measure the delay

The latency tool sends a recording through the real engine and the real models at the speed of real time. It plays nothing and stores nothing. All times count from the moment the words were said:

```powershell
cd src-tauri
cargo run --release -p lingua-app --example latency -- speech.wav --from en --to vi --voice --texts
```

| Option | Meaning |
| --- | --- |
| `--from`, `--to` | Languages. Without `--from` the language is detected |
| `--voice` | Generates the voice as well |
| `--mode` | `low_latency`, `balanced` or `accuracy` |
| `--threads` | Threads for the models |
| `--local` | A folder that contains `models`. Default: the models of the installed LINGUA |
| `--repeat` | How many times the recording is played, for a long session. Default: 1 |
| `--texts` | Prints every line with its translation |

Close other programs before you compare numbers. A busy processor changes them more than most changes of the code.

## Work on the interface

[src/components/ui/README.md](src/components/ui/README.md) lists the building blocks, how to read the state, and the rules for colours, sizes and words.

`npm run preview:ui` shows every page in many states: `tests/preview/scenarios.ts` has a list of them, such as `running`, `offline`, `first-start` or `provider-missing`. Add a scenario when you work on a state that is hard to reach.

This takes pictures of them, for example for the README:

```powershell
node scripts/screenshots.mjs --scenario smooth --page live,overlay --size 1280x800 --scale 1.5 --out pictures
```

## Recipes

### Change the types between backend and interface

The Rust types in `crates/lingua-types` are the contract. Change them there and run `npm run types`. Never edit `src/types/bindings` by hand.

### Add a text to the interface

The English text in the source is the key of its translations, so the code reads like the window:

```tsx
t("Delete the session")
t("Delete {title}?", { title })
plural(count, "{count} line", "{count} lines")
rich("Press {keys} to stop.", { keys: <Kbd keys="Esc" /> })
```

1. Write whole sentences. The order of the words, the case and the gender differ from language to language, so nobody can translate half a sentence.
2. A constant at the top of a file is older than the choice of the language. Mark its text with `msg`, and show it with `tr`.
3. When one English word means two things, give the rarer one a note for translators. The part behind `##` is not shown: `t("Shift##the times of a file")`.
4. The backend writes English. Add its sentences to `src/i18n/backend.json`, with a name in braces where Rust puts something in, and show them with `fromBackend`.
5. Translate the text in every file of `src/i18n/locales`. `node scripts/texts.mjs missing vi` prints what one of them lacks, and the tests fail as long as something is missing.

In `npm run preview:ui`, `&language=vi` shows a page in Vietnamese, and `&language=marked` puts every translatable text in brackets. What stands without them was forgotten.

### Add a language to the interface

1. Add a line to `INTERFACE_LANGUAGES` in `src/i18n/languages.ts`.
2. Write `src/i18n/locales/<code>.json`. A text with a number gets an object with the plural forms of the language, such as `{ "one": "…", "other": "…" }`.
3. Look at every page: `node scripts/screenshots.mjs --language <code> --page all --out pictures`. Some languages need more room than English.
4. Add the language to `nsis.languages` in `src-tauri/tauri.bundle.conf.json` if the setup program knows it.

### Add a command

1. Write a method of `App` in `crates/lingua-app`.
2. Add the thin command to `src-tauri/src/commands.rs` and to the list in `lib.rs`.
3. Add its name to `src-tauri/build.rs` and to the capability file of the window that may call it.
4. Add it to `src/lib/ipc.ts` and to the table in [ARCHITECTURE.md](ARCHITECTURE.md#commands).

### Add a provider

1. Write a file in `crates/lingua-providers/src` that implements `Provider` and the services it offers.
2. Describe it honestly: languages, models, voices and `Capabilities`. The interface shows only what is described.
3. Add a name for it to `ProviderKind` in `crates/lingua-types/src/provider.rs`, run `npm run types`, and add one line to `registry.rs`.
4. Test it against simulated answers: success, wrong key, no credit, too many requests, an answer that makes no sense, cancelling.

### Add a local model

1. Check the licence. It has to allow redistribution or a download by the user, and commercial use.
2. Add it to `crates/lingua-local/src/catalog.rs` with a pinned revision, the size and the SHA-256 of every file.
3. Add the code that runs it: a `RecognitionModel` in `recognition/mod.rs`, or a `Model` in `speech/models.rs` with its voices in `speech/voices.rs`. Only a pack of the quick translation needs no code besides its entry in `catalog/quick.rs`.
4. Measure it with real speech or real dialogue before it becomes a recommendation.

Models that were changed for LINGUA have their script and their story in [scripts/models](scripts/models/README.md).

### Change the database

Add a migration at the end of the list in `crates/lingua-store`. Never change one that was released. Settings are JSON for each section, so a new field with a default needs none.

## Build a release

```powershell
npm run release
```

| Result | For |
| --- | --- |
| `release/LINGUA_<version>_x64-setup.exe` | Installs for the current user, without administrator rights |
| `release/LINGUA/LINGUA.exe` | Runs from any folder. The two DLLs beside it belong to it |

Close LINGUA before you build, because Windows does not replace a program that is running.

### Publish it

1. Set the version in `package.json` and in `src-tauri/Cargo.toml`. Run `npm install` and `cargo check` once, which write it into the lock files.
2. Describe the changes in [CHANGELOG.md](CHANGELOG.md). That part becomes the text of the release.
3. When everything is merged into `main`, push a tag with that version:

   ```powershell
   git tag -a v0.3.2 -m "LINGUA 0.3.2"
   git push origin v0.3.2
   ```

GitHub then runs all tests, builds the setup program and the portable folder on a clean computer, starts the program, and installs, starts and removes it with the setup program. When everything has passed, it publishes the files with their checksums, the source code and the changes of that version ([release.yml](.github/workflows/release.yml)). A branch `ci/…` does the same without publishing.

### Sign it

The programs are not signed. Windows SmartScreen therefore warns when they were downloaded. A certificate for code signing solves this: Tauri signs when `bundle.windows.certificateThumbprint` is set.

## Rules

- **Branches**: `feat/…`, `fix/…`, `perf/…`, `refactor/…`, `test/…`, `docs/…`, `ci/…`, `chore/…`. They are merged into `main` with a merge commit after all checks have passed.
- **Commits** follow [Conventional Commits](https://www.conventionalcommits.org). The text says why, not only what.
- **Nothing is faked.** No made-up progress, no example data in the real application, no button without a function. A missing number is a dash.
- **Errors** are `AppError`: a sentence for the user, a hint what to do, and never a key or dialogue.
- **Audio** is never written to disk. A key is never logged, never returned to a window and never sent without encryption outside of the own network.
- **Queues** have a limit. Long work takes a `CancellationToken`.
- **Language**: simple English in the interface, in comments and in documents.

## Problems

| Problem | Reason and solution |
| --- | --- |
| `link.exe` not found | The workload "Desktop development with C++" is missing in the Visual Studio Build Tools |
| The first build stops while downloading a library | It fetches DLLs from GitHub. Check the connection or the proxy and run it again |
| Port 1420 is in use | Another development server is running |
| Access denied while linking `lingua.exe` | LINGUA is still running, maybe only as an icon beside the clock |
| A test with real models fails with an API version | See [Tests with the real models](#tests-with-the-real-models) |
