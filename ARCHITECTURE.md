# Architecture

This document describes how LINGUA is built and why. [DEVELOPMENT_PROGRESS.md](DEVELOPMENT_PROGRESS.md) says which parts are finished.

## The pipeline

```
 applications that play sound
        │  WASAPI process loopback, LINGUA excluded
        ▼
 capture thread ── 16 kHz mono blocks, bounded queue
        ▼
 analysis thread ── level control, meter, voice detector, segmenter
        ▼
 writing thread ── only with a recogniser that writes along: words and ends of lines
        ▼
 HeardQueue ── previews and finished lines, bounded, previews are given up first
        ▼
 recognition ── one line at a time ── is it speech, text clean-up, language, speaker
        ▼
 translation ── drafts of the open line with every new word (quick translator),
        │       then the finished line with dialogue context and glossary
        ▼                                        ▼
 subtitles (events to both windows)      speech synthesis, a few lines ahead
                                                 ▼
                                         scheduler ── order, pauses, catch-up, drops
                                                 ▼
                                         player ── and the original sound is lowered
```

Rules that hold everywhere:

- Every queue in the pipeline has a limit, in number or in time. Only the messages to the windows and to the history wait without one. When the computer or a provider is too slow, LINGUA gives up the least useful work first and counts what it dropped.
- Every line has a `sequence`. Results can arrive in any order, but they are shown at their place, stored and spoken by sequence.
- Every change of a line raises its `revision`. A receiver ignores an older revision.
- The user can correct a line as soon as it is complete, also while a machine still works on it (`session/correct.rs` says what a correction means then). No machine changes what the user has typed. A result does not count, and neither does an error, when the line has other words by now.
- A voice line is kept in memory so that it can be played again. It is kept only when it is complete, and only as long as its line has the same translation and the same voice.
- Long work takes a `CancellationToken`. STOP ends the listening and the voice at once. Lines that were already heard get up to four seconds to be finished as text, and then everything that belongs to the session is cancelled.
- A stage that fails marks its line and reports the error. The stages before it keep working. The subtitles never depend on the voice, not even at the start. A voice or a translation that could not be reached is opened again every few seconds.
- A provider that needs the user (wrong key, no credit, missing model) is not asked again for 30 seconds, so a long film does not produce hundreds of errors. This counts for each voice separately. When the recognition has such an error, the session ends, because without recognition there is nothing left to do.
- Changed settings take effect while the session runs. A new recogniser or translator is loaded beside the old one, which works until the new one is ready (`session/reconfigure.rs`). The old recogniser still finishes its last lines, and only then are its models freed. A line that needs them would load them again. What the user forbids does not wait for that, not even during the start: `Session::apply` silences a voice that is not wanted any more, `Voice::open` gives up one that is still loading, and `Session::patiently`, through which every line goes to its service, gives up every request to an online service as soon as only this computer is allowed.
- The text of a line that is still being spoken is only shown when recognition runs on this computer and has time to spare. A cloud service would charge for every attempt.
- A line ends with a pause, and a pause has to last for a while before it counts. LINGUA uses that time: with local models it recognises and translates the line as soon as the pause begins, and keeps the result when nobody says another word.
- Somebody who speaks without a pause must not keep everybody waiting. From a certain age on, a line therefore also ends where the voice dips for 160 ms, as it does between two parts of a sentence (`Segmenter`). How deep the dip has to be depends on the loudness of the line itself, because with music in the background no moment is silent. The older the line, the less is enough. Only a line without any dip is cut at its quietest moment when it reaches the longest age, perhaps inside a word. Its unfinished sentence moves to the next line then.
- A recogniser that takes the sound as it comes (`SpeechRecognizer::listen`) writes along on a thread of its own. Its text shows where a sentence ends, so the line is finished although the speaker goes on. A long sentence ends at a comma, and without one at the longest pause between two words. How long LINGUA waits for a better place depends on the latency mode.
- The text that is written along can also be a draft (`Live::is_draft`). Then the writing thread stands beside the pipeline and not in it: the segmenter finishes the lines, the more careful recogniser writes them, and nobody waits for the draft. A draft that falls two seconds behind gives up the rest of its line.
- A quick translator (`Services::quick_translator`) needs only a few hundredths of a second for a line, so it translates the open line again with every new word. Its text has the status `draft`: it follows the words, and the chosen translator replaces it when the line is complete. When the chosen translator fails, the draft stays and is spoken. When both are the same, the draft of the complete line is its translation, and nobody waits at all.
- OpenAI, compatible servers and the large local model send their text while they write it (`Translator::translate_live`), and `Growing` shows it up to ten times per second. A draft of the whole line and an earlier translation are worth more than half a sentence, so they stay until the new text is complete. What may still be a thought or an introduction of the model is held back (`lingua-providers/src/prompt.rs`). The time limit of the connection counts until the answer begins, and from there once more until its last word. What a server sends in between does not make it longer.

## Crates

```
lingua (Tauri shell)
  └─ lingua-app
        ├─ lingua-engine ──── uses lingua-providers and lingua-audio
        ├─ lingua-local ───── uses lingua-providers and lingua-audio
        ├─ lingua-providers ─ uses lingua-audio
        ├─ lingua-store
        ├─ lingua-audio
        └─ lingua-types       used by all of them
```

| Crate | Responsibility | Knows nothing about |
| --- | --- | --- |
| `lingua-types` | Domain model, settings, events, errors. Generates the TypeScript types. | everything else |
| `lingua-audio` | Capture, analysis, playback, volume of other applications. | providers, storage |
| `lingua-providers` | The contracts of recognition, translation and speech. Cloud providers and Windows voices. | storage, engine |
| `lingua-local` | Models that run inside LINGUA: catalogue, downloads, inference. | storage, engine |
| `lingua-store` | SQLite database, Windows Credential Manager, transcript export. | providers, engine |
| `lingua-engine` | The live pipeline. Receives its services through traits. | which providers exist |
| `lingua-app` | Connects all parts and offers one method per user action. Runs without a window. | Tauri |
| `lingua` | Windows, tray, shortcuts, IPC. A thin layer over `lingua-app`. | everything below `lingua-app` |

A new provider is one file in `lingua-providers` that implements `Provider`, plus its name in `ProviderKind` (`lingua-types`) and one line in the registry. The engine, the database and the interface do not change.

## Contracts

### Services

`lingua-providers/src/contract.rs` defines what the engine expects:

- `SpeechRecognizer`, `Translator`, `SpeechSynthesizer`: the three jobs.
- `LiveRecognizer`: a recogniser that writes along, for the ones that can.
- `VoiceDetector`, `SoundJudge`, `SpeakerIdentifier`: analysis that always runs on this computer.
- `Provider`: creates the services for a `ConnectionConfig`, describes itself, and tests a connection.

A `Connection` is one configured account or server. One connection can serve several jobs, so a key is entered once. Two connections always exist: `local` for the models on this computer and `windows` for the Windows voices.

`Capabilities` says what a service really supports. The interface hides a control when the capability is missing. Speed, pitch and volume always work, because LINGUA applies them to the audio itself when the provider cannot.

### Errors

`AppError` is the only error that crosses a crate or the IPC boundary. `code` is stable and drives the interface. `message` is a complete sentence for the user, `hint` says what to do. Neither contains a key, a header or text from a transcript.

### Language codes

LINGUA uses the codes in `lingua-types/src/language.rs`. Each provider maps them to its own codes in its own file. `normalize_language` maps whatever a provider reports back.

### Time

`*_at` is Unix time in milliseconds. `start_ms` and `end_ms` of a line count from the start of the session, on the clock of the captured audio. Missing audio is filled with silence, so this clock never drifts. When more than a few seconds are missing, mostly because the computer has slept, the open line ends and the clock jumps to the present time instead.

## Audio

- **System capture** uses process loopback in exclude mode. It covers every playback device and never contains LINGUA's own voice, so there is no feedback loop.
- **Device capture** uses endpoint loopback, which contains LINGUA's voice when it plays on the same device. In that case the engine switches to system capture and says so. While a device is the source, the engine looks once per second where the voice plays and which devices are there (`session/reconfigure.rs`). It leaves the device at once when the voice arrives there, and it returns to a device that was connected for five seconds.
- **Microphone capture** pauses recognition while LINGUA speaks or plays a voice sample. The same holds for a device on which only a sample plays.
- **A source that is lost** does not end the session. The capture tries to open it again. A playback device that is gone for 15 seconds is replaced by system capture.
- **Playback** uses the Windows default device as long as the chosen one is missing (`playback/route.rs`), and moves back between two lines.
- **Ducking and muting** set the volume of the applications LINGUA listens to, through their audio sessions: all others, the chosen one, or those that play on the chosen device. Loopback hears an application after its volume, so the captured signal gets the inverse gain while everything that is heard is really turned down. The gain never cuts a sound off, because some sounds are not turned down, for example the notifications of Windows. "Mute" is a very low volume and not a real mute, because a real mute would silence the recogniser as well.
- The volumes the user chose are written to a journal before they change, together with the ones LINGUA sets. One thread restores them for as long as LINGUA runs: when the control ends, after a crash, and when an application that was closed meanwhile plays again. A slider the user has moved is left alone.

## Models on this computer

Everything runs inside the LINGUA process. There is no server, no Python and no graphics card requirement.

| Job | Model | Runtime |
| --- | --- | --- |
| Voice detection | Silero VAD, part of the program | ONNX Runtime |
| Speech or another sound | CED-Tiny, part of the program | ONNX Runtime |
| Recognition, 14 languages | Cohere Transcribe 2 Nano | ONNX Runtime |
| Recognition, 30 languages | Qwen3-ASR 0.6B | sherpa-onnx |
| Recognition, 24 European languages with word times | Parakeet TDT 0.6B v3 | sherpa-onnx |
| Recognition, 47 languages | Whisper small | sherpa-onnx |
| Text while somebody speaks, 28 languages | Nemotron 3.5 Streaming | ONNX Runtime |
| Translation, with context and glossary | Hy-MT3 1.8B | ONNX Runtime |
| Quick translation, 15 languages from and to English | "Student" models that Mozilla has trained for Firefox | Own Rust code |
| Voices, 31 languages | Supertonic 3 | ONNX Runtime |
| Quick voices, Vietnamese, German, French and Spanish | Piper | ONNX Runtime |
| Quick voices, English and Chinese | Paradee 8M, copies of Kokoro voices | ONNX Runtime |
| Voice prints | CAM++ | sherpa-onnx |

sherpa-onnx and the `ort` crate share one `onnxruntime.dll`. Files are downloaded from a pinned revision and verified with SHA-256 before they are used.

Word times cost nothing on this computer. An online recogniser answers later with them, so it is asked for them only in *Accurate*, apart from ElevenLabs, which sends them with every line.

Cohere Transcribe writes a text token by token, and in every run its decoder copies the whole cache. The file declares a cache for 1024 tokens. While the model is loaded, LINGUA makes this length free (`recognition/cohere/graph.rs`), so that the cache is only as long as the line can become. The change is made in memory, and the downloaded file stays as it is.

A line comes again and again while somebody speaks, so Cohere keeps the last text as a draft (`recognition/cohere/writer.rs`). The decoder checks up to 24 of its tokens in one run instead of writing each one in a run of its own. Only what the decoder chooses itself gets into the text. The quantised decoder would round differently with a draft than without, so the change in `graph.rs` also gives each token its own scale. That way a draft never changes the text. A streaming recogniser can hand over its words as a draft as well, in `RecognitionRequest::draft`.

A short line says little about itself, and somebody who speaks without a pause is cut in the middle of a sentence. When a line follows the one before closely, Cohere therefore listens to both (`RecognitionRequest::before`). The encoder gets the sound of both lines, the decoder has to begin with the text of the first one, and what it writes behind that is the new line. With the lines that *Balanced* makes of nonstop speech, it heard 6.1 % of the words wrong in Vietnamese instead of 8.1 %, and 6.1 % in English instead of 6.9 %. The engine leaves the line before out where it would do harm: in *Fast* and on a slow computer, because each second of sound takes time, after a pause when the language is detected, because the next speaker may use another one, and when the user has just chosen another spoken language.

The large translation model keeps the last lines of the dialogue in its cache. Context therefore costs almost no time: only the new line has to be read. The same holds for a line that is still growing: only its new words are read, and its last translation is the draft of the next one. The model checks several words of a draft in one run, which is much quicker than writing them one by one, and it keeps only the words that it would have written itself.

The quick voices know nothing about spelling. `lingua-local/src/speech/sounds` turns the text into the phonetic letters that each voice was trained with: words come from a pronunciation list, and rules cover what the list lacks. Spanish needs only rules. The German and French lists are a part of the program, the others belong to the download of the voice. For English words that neither the list nor the rules know, such as many names, a small recurrent network guesses the sounds. Chinese is cut into words first, because the tones of a word change each other, and traditional characters become simplified ones. It uses no espeak-ng, whose licence (GPL) does not fit this program.

The quick translation (`lingua-local/src/translation/quick`) reads the files of Marian NMT directly: a SentencePiece vocabulary, a short list with the likely words for each word, and 8-bit weights. A network of 13 to 44 MB is small enough for plain Rust with AVX2 on one thread, so it needs no runtime, starts at once, and answers in milliseconds. It sees one sentence at a time.

`AutomaticTranslator` chooses for every line. The quick models translate where they are good enough for the latency mode, and the large model translates the rest and every line with a term of the glossary. It is loaded in the background when such a line may come, so that nobody waits for it at the start.

`LiveModel` writes the draft of a line. It is optional: `ServiceState::optional_models` names a model that would help but is not needed, and a session starts without it.

`LocalRuntime` keeps the models in memory, so that the next start is quick. When the user does not want that, `Engine::free_memory` frees them as soon as nothing works with them: after a session or a voice sample, after a start that was cancelled or has failed, and when the user switches the option off. The lines of a finished session stay in the engine until another session has started, but without the services that have worked on them.

While a session runs, LINGUA asks Windows for a priority above normal and for full speed (`lingua-engine/src/priority.rs`). Otherwise Windows treats a program behind a full-screen video as unimportant and slows it down.

The Supertonic voices (`lingua-local/src/speech/supertonic`) consist of four graphs. In its published form, one of them, the vector estimator, needs nine tenths of the time. LINGUA brings a graph of its own for this part, which computes the same in half the time with the weights of the installed file. It fits only the version of that file that the catalogue names, and `scripts/models` explains how it is made. Besides the ten published voices LINGUA offers mixtures of two of them: a voice is two tables of numbers, and a mixture is their average. The random numbers that a line starts from depend on its text and its voice, so it sounds the same whenever it is heard again.

Small voices of the families Piper and Paradee carry the trait `fast`: they need between a third and a seventh of the time of Supertonic. LINGUA prefers them wherever it chooses the voice itself (`pick_voice`), and offers one when the language has none yet. Only in the mode *Accurate* the richer sound counts more.

A local voice speaks a line piece by piece, and the first piece is played while the others are calculated. Pieces are sentences. Because the listener waits for the first one, it already ends at its first comma, if enough text stands on both sides of it.

A translation can take longer to say than the original, so the voice falls behind when nobody pauses. The scheduler (`lingua-audio/src/playback/schedule.rs`) then makes it up to a third faster, without another pitch. A line that starts late is faster from its beginning. A line that is being spoken gets faster as soon as the next one is ready, because that one can only wait for its end. The player prepares the sound in steps of 20 ms, so that the new speed is heard at once. A voice that is still arriving keeps its speed, because otherwise it would break into pieces.

## The spoken language

When the user has not chosen the spoken language, LINGUA finds it out line by line (`lingua-engine/src/language.rs`). One wrong guess ruins both the text and its translation, so a guess counts only when somebody is sure of it. Everything else belongs to the language before.

- Cohere Transcribe has learned to write its whole prompt, the name of the language included. What it expects in that place says which language it hears, and this costs nothing. Of 112 recordings in all its languages, one to three seconds long, it was sure of 99 and wrong about 3 of these. Each of the 3 lasted one second.
- A line shorter than 1.6 s is requested in the known language, because an "Oh!" sounds the same everywhere.
- A certain guess about a line of 4 s or more is believed at once. After a shorter line a second one has to confirm the new language, because a film can have one line in another language.
- Without a certain guess the text has to tell (`detect.rs`): first its script, then its frequent words (`words.txt`, 32 languages), then the statistics of its letters. Lines that say too little are judged together, up to 160 characters of them.
- Recognisers do not tell the two kinds of Chinese apart, but the characters do. When the user has chosen the traditional kind, LINGUA turns the simplified characters of the local models into traditional ones.
- Two models listen when a second installed one knows more languages (`lingua-local/src/recognition/opinion.rs`). The better one takes every line. When it is not sure about two whole lines in a row, the other one is loaded in the background, and nobody waits for it. It is asked for the language of the next doubtful line, which costs less than writing its text. When that is a language that the first model does not know, the second one writes the lines until it hears a language of the first one again. Cohere Transcribe hears Polish in Russian and is almost sure of it, so a guess of Polish counts only when it is surer than that.
- When the recogniser is unsure about three long lines in a row, it probably does not know the language. Then the user is asked to choose it.

## Lines in which nobody speaks

A violin or a cheering crowd can pass the voice detector for a moment, and recognisers write words for nearly everything that they get, mostly short ones such as "Yeah" and "Thank you". So LINGUA asks two witnesses before it shows the words of a line (`is_invented` in `lingua-engine/src/text.rs`).

- The voice detector judges 32 ms at a time. What counts here is the surest moment of the line, for every line by itself.
- The sound model (`lingua-local/src/sound.rs`) hears the whole line and names what is in it. It was trained with two million pieces of videos and knows 527 classes, among them speech, singing and music. It works beside the recogniser and needs about 15 ms for a line.
- Both answers become log odds, which are added up. A line below -2 is left out. A text of more than 20 letters has to fall below -3.5, because inventions are seldom that long, while songs are, and singing sounds little like speech.
- The model was trained with pieces of ten seconds. In half of all single words it heard no speech, until they got a second of silence before and behind them. Every line of less than three seconds gets it now.
- How sure the recogniser is of its text does not count. It was measured and did not help.
- A line that is still being spoken has to show more. Its words appear from 1 log odds on (`is_spoken`), be they a preview of the careful recogniser or the live text of the streaming one. For the live text, the sound model listens when the first word of a line is written, and again after every 0.8 s of sound, until it clearly hears somebody (`session/write.rs`). It takes in ten seconds, so it stops asking after the first ten seconds of a line.
- A line that goes on from the one before without a pause starts as that one ended: its words are shown when those before were. It is listened to by itself as soon as 0.4 s of sound have come since the cut, because less tells too little.
- When the sound model fails, every line counts as speech.

This is what the rule does to the lines of the recommended recogniser in the *Balanced* mode:

| Lines | Left out |
| --- | ---: |
| Invented in music, noises and films without dialogue | 79 of 95 |
| Dialogue of four films, where the film has a subtitle | 0 of 139 |
| Between those subtitles | 33 of 60 |
| Songs | 14 of 44 |
| Single words, clean or with film sound behind them (Speech Commands) | 21 of 757 |

The words of an open line wait for more evidence because little is lost by it: they come with the next look, or with the finished line. A line that somebody speaks and that stays below the limit gets its text, and with it its translation and its voice, when the pause after it has lasted, and no longer when it begins. That is up to 0.4 s later in *Balanced* and 0.5 s in *Accurate*. Words that appear and vanish again disturb more than words that come late, the model knows little after half a second, and every look at an open line gives music one more chance to pass for speech. This is what the higher limit changes:

| | With the limits of a finished line | With the limit of an open one |
| --- | ---: | ---: |
| Lines in music and noises that show words while they are open | 24 of 138 | 4 of 138 |
| Lines of songs that do | 31 of 50 | 19 of 50 |
| Lines of film dialogue that do | 135 of 139 | 131 of 139 |
| Of these, with the first word | 129 | 115 |
| Spoken lines whose first 0.7 s are not enough (8,500 in three sets) | 2 to 3 % | 3 to 5 % |
| The same for expressive speech, with whispers and laughter (Expresso) | 4 % | 12 % |

For the first four rows, the model looked after 0.4, 1.2 and 2.0 s of a line.

In the program itself, eight minutes of music with two songs in it used to show words in 40 open lines, and 6 of them vanished again, after up to 6 s. With the higher limit, 16 lines show words, and none vanished. In return, 23 of the 39 lines that stayed had no words before their end.

It also cleans up behind people who read aloud. In 3,500 sentences in 13 languages, once clean and once with film sound behind them (Common Voice and FLEURS), 422 of 12,600 lines fell below -2, most of them breaths and clicks. 153 of these had no words anyway, 207 had words that are not in the sentence, and at most 40 had one that is. What can still be lost is a single word that somebody shouts or laughs, or that loud music covers.

## Who speaks

Every line has a voice print, 192 numbers from CAM++, and belongs to the speaker with the most similar one (`lingua-engine/src/speakers.rs`). A film has a few main characters, dozens of people who appear in one scene, and some who shout once. So the number of speakers has no limit that a film reaches, but somebody new must not become an old acquaintance by chance:

- A line belongs to a speaker from a similarity of 0.42. For somebody who is not among the last 16 speakers from whom something was learned, it takes 0.50.
- A line that clearly has the other type of voice, a man instead of a woman, counts 0.2 less.
- Somebody new needs 1.4 s of speech, or 2.5 s when the voice resembles one of these 16. A shorter line gets the name of the one whom it resembles, but nothing is learned from it, and it keeps nobody among the 16.
- Two speakers whose prints become more similar than 0.65 are joined.
- When 200 speakers are known, the one from whom nothing was learned for longest is forgotten. The history keeps them.

Versions before 0.3.2 knew 16 speakers at most. In an hour with several films, that number was reached after 21 minutes, and nobody who came later had a name or a voice. Simulated films show the difference: 16 of them, each with 1,200 lines from recordings of 4,021 people, with 8 main characters, one more person in most scenes and 8 % single shouts. These are the shares after the first sixth of a film:

| Lines | Main characters: 0.3.1 | 0.3.2 | People in one scene: 0.3.1 | 0.3.2 |
| --- | ---: | ---: | ---: | ---: |
| Go to a speaker of their own | 72 % | 82 % | 4 % | 54 % |
| Go to somebody else | 24 % | 17 % | 65 % | 45 % |
| Stay without a speaker | 4 % | 0.5 % | 31 % | 2 % |
| Get a voice of the fitting type | 91 % | 97 % | 55 % | 94 % |

A main character has two profiles now and then, so 11 % of the lines are with the second one (6 % before). Real films are harder, because music and noises change the voice prints.

A new speaker gets a voice of the fitting type that nobody has. When all are taken, it is the one that was silent for longest, so the people who talk with each other sound different. A short line from which nothing is learned ends that silence as well, because its voice is heard all the same.

### A man or a woman

The sound model says whether a line has the voice of a man or a higher one, of a woman or a child. LINGUA adds up the log odds of all lines of a speaker.

- The first line decides at once, because it needs a voice as well.
- Later the type changes only when all lines together clearly speak against it (3 log odds), so one shout is not enough. The speaker then gets a voice that fits. A voice that the user has chosen stays.

The type used to depend on the pitch alone, and people who shout speak higher. This is how often it is right, with the lines of at least one second that *Balanced* makes:

| Recordings | Men: pitch | Men: sound model | Women: pitch | Women: sound model |
| --- | ---: | ---: | ---: | ---: |
| Actors, four lines (CREMA-D) | 34 % | 100 % | 100 % | 97 % |
| The same with film sound behind them | 27 % | 100 % | 96 % | 97 % |
| Read books, four lines (LibriSpeech) | 83 % | 93 % | 93 % | 100 % |
| 18 languages, one line (Common Voice) | 87 % | 95 % | 92 % | 97 % |
| The same with film sound behind them | 82 % | 95 % | 87 % | 95 % |

It errs most often with men who have a light voice. Two of the four men who read Vietnamese in FLEURS were taken for women. Another zero point would harm more women than it helps men, and a second witness, be it the pitch or a classifier of the voice prints, was worth only one or two points.

## Storage

- `%APPDATA%\app.lingua.desktop\lingua.db`: SQLite with migrations. Settings, connections without keys, favourite voices, glossary, sessions, lines, speakers.
- Windows Credential Manager, `LINGUA/connection/<id>`: API keys. They are never written anywhere else and never sent to a window.
- `%LOCALAPPDATA%\app.lingua.desktop\models`: downloaded models.
- `%LOCALAPPDATA%\app.lingua.desktop\logs`: technical logs, without keys and without transcript text.
- `%LOCALAPPDATA%\app.lingua.desktop\volumes.json`: the volumes of other applications that LINGUA has changed, until they are restored.

Audio is never written to disk.

A thread of its own writes the history (`lingua-app/src/journal.rs`), so the engine never waits for the disk. What the database cannot take, because the disk is full or another program uses the file, waits in memory and is tried again every few seconds. When the user switches the history on, the session that runs, or the last one, joins it with everything that was said so far.

After a crash, the next start completes the session that was left open. It ends with its last line and gets a title, and a line that was not translated yet can be translated again.

A damaged database must not keep LINGUA from starting. The start therefore reads every table that it cannot do without. When one of them is damaged, the file moves aside as `lingua.db.damaged-…`, a new one takes its place, and LINGUA says so.

The voices of an online provider are remembered for a week. Another model has other voices, which speak other languages, so the list counts only for the model that it was fetched for.

## Windows and IPC

There are two windows. `main` is the application. `overlay` shows the subtitles: transparent, always on top, without a taskbar entry, and it never takes the keyboard focus. Position and size are remembered. The window takes the mouse only on its text, and as a whole while the user moves or resizes it. While it is locked, it can let the mouse through everywhere.

The pages run in processes of the web view. When one of them crashes, the shell loads the page again or puts a new window in the place of the old one, and a running session goes on meanwhile. When this happens again within ten seconds, a repair would only make the window flicker. The main window then stays as it is. The subtitle window is taken away, because an error page must not cover the video, and is tried again when the state of the session changes, when the next one starts, or when the user asks for the window.

Each window gets a capability file that lists the commands it may call. The content security policy allows only the bundled files.

### Events

The backend sends `lingua:event` with an `AppEvent`, and `lingua:levels` with `AudioLevels` about 20 times per second. The windows never poll.

### Commands

Arguments use camelCase in TypeScript and snake_case in Rust. Every command returns `Result<T, AppError>`, except `pause_shortcuts`, which reports no errors.

| Command | Arguments | Result |
| --- | --- | --- |
| `bootstrap` | | `Bootstrap` |
| `update_settings` | `patch: SettingsPatch` | `Settings` |
| `reset_settings` | | `Settings` |
| `setup_status` | | `SetupStatus` |
| `list_audio_devices` | | `AudioDevice[]` |
| `list_audio_apps` | | `AudioApp[]` |
| `start_session` | | `EngineStatus` |
| `stop_session` | | `EngineStatus` |
| `save_connection` | `input: ConnectionInput` | `Connection` |
| `delete_connection` | `id` | |
| `test_connection` | `input: ConnectionInput` | `ConnectionTest` |
| `list_service_models` | `connectionId`, `service: ServiceKind` | `ModelOption[]` |
| `list_local_models` | | `LocalModel[]` |
| `download_models` | `ids: string[]` | |
| `cancel_download` | `id` | |
| `delete_model` | `id` | `LocalModel[]` |
| `list_voices` | `refresh: boolean` | `Voice[]` |
| `set_favorite_voice` | `voice: VoiceRef`, `favorite: boolean` | |
| `preview_voice` | `voice: VoiceRef`, `language`, `text: string \| null` | |
| `stop_preview` | | |
| `list_sessions` | `query: SessionQuery` | `SessionPage` |
| `get_session` | `id` | `SessionDetail` |
| `rename_session` | `id`, `title` | `Session` |
| `delete_session` | `id` | |
| `delete_all_sessions` | | |
| `update_segment` | `id`, `patch: SegmentPatch` | `TranscriptSegment` |
| `retranslate_segment` | `id` | `TranscriptSegment` |
| `speak_segment` | `id`, `regenerate: boolean` | |
| `update_speaker` | `id`, `patch: SpeakerPatch` | `SpeakerProfile` |
| `add_speaker` | `sessionId`, `name` | `SpeakerProfile` |
| `render_export` | `sessionId`, `options: ExportOptions` | `string` |
| `export_session` | `sessionId`, `options: ExportOptions`, `kind` (name of the format in the window that asks for a file name), `title` (of the session, for the file name) | path, or `null` when cancelled |
| `statistics` | | `UsageStatistics` |
| `list_glossary` | | `GlossaryEntry[]` |
| `save_glossary_entry` | `input: GlossaryInput` | `GlossaryEntry` |
| `delete_glossary_entry` | `id` | |
| `set_tray_texts` | `texts: TrayTexts` | |
| `pause_shortcuts` | `paused` | |
| `reset_overlay_position` | | |
| `set_overlay_locked` | `locked` | |
| `hide_overlay` | | |
| `set_overlay_goodbye` | `goodbye: boolean` | |
| `set_overlay_mouse_area` | `area: MouseArea \| null` | |
| `open_folder` | `folder: "data" \| "models" \| "logs"` | |
| `open_url` | `url` | |

- `reset_settings` always goes through. When another program uses one of the default shortcuts, LINGUA only warns about it, as it does at the start.
- `test_connection` works before a connection is saved. With an `id` and without a key it uses the stored key.
- A stored key goes only to the address it was entered for: the same scheme, host and port. When `save_connection` gets another address and no key, the old key is deleted. An empty `apiKey` deletes it too.
- `preview_voice` and `speak_segment` play through their own small player. While a session runs, its voice waits until the sample is over.
- `set_tray_texts` names the entries of the menu beside the clock. Only the interface knows the translations.
- `pause_shortcuts` is for the field that records new keys: known ones would do their work instead of reaching the page.
- `open_url` accepts only the addresses that LINGUA itself shows: pages of the providers and the models, and the speech settings of Windows. Explorer opens them. A browser that LINGUA starts would be one of its child processes, and LINGUA does not listen to those.
- `hide_overlay` switches the subtitles off while a session runs. Without a session it only closes the window, so the next session shows subtitles again. The shortcut for the window follows the same rule. Without a session it shows the window for a few seconds, or closes it again.
- After a click on the eye, the window says for 6 seconds which keys bring the subtitles back, and only then calls `hide_overlay`. Meanwhile it has reported `set_overlay_goodbye(true)`: the shortcut then sends `lingua:stay` to the window, and the subtitles stay.
- `set_overlay_mouse_area` names the part of the subtitle window that needs the mouse. Everywhere else the mouse reaches the video below.
- The overlay window may call only `bootstrap`, `update_settings` (only the section `subtitles`), `set_overlay_locked`, `hide_overlay`, `set_overlay_goodbye` and `set_overlay_mouse_area`.

## Interface

```
src/
  app/            start screen, window frame, sidebar, loading of the pages
  overlay/        the subtitle window, a separate small page
  pages/          one folder per page
  components/ui/  building blocks: button, dialog, select, slider
  components/     parts shared by several pages
  stores/         Zustand stores filled by events, the start and the router
  i18n/           the texts of LINGUA in 16 languages
  lib/            IPC client, formatting
  types/bindings/ generated from Rust, never edited by hand
```

- The stores mirror the backend. A component never keeps a second copy of backend state.
- Settings are saved section by section. The interface shows a change at once and takes it back if saving fails.
- The transcript is virtualised, and the meters draw on a canvas, so a long session does not slow the interface down.
- The English text in the source is the key of every translation (`t("Delete the session")`). The file of a language is loaded when it is chosen, and a change draws the whole window again, so no component has to listen for it.
- The backend writes English. `i18n/backend.json` lists its sentences with a name in braces where something is put in, and the interface translates them at the moment it draws them. A test compares the list with the Rust source.

## Decisions

| Decision | Reason |
| --- | --- |
| Models run in the LINGUA process | No helper programs to install, start, secure or clean up. |
| Voice prints decide who speaks, for every recogniser | Speaker labels of cloud services start again with every request. |
| WASAPI directly, without CPAL | Leaving out LINGUA itself or hearing one application needs the process loopback of Windows, and one way to the sound card is easier to maintain than two. |
| One HTTP client for all providers | Timeouts, retries, cancellation and error texts behave the same everywhere. |
| The proxy is looked up for every new connection, and never used for this computer | A proxy that is switched on or off counts at once, and what belongs to this computer does not leave it. |
| Settings are JSON per section | A new field needs no migration, and an old file still loads. |
| Speed, pitch and volume are LINGUA's own | They work with every voice, and catching up needs them anyway. |
| The backend writes English, and the interface translates | All translations are in one place, a change of the language needs no restart, and everybody can read a log. |
| The engine knows only traits | It is tested without a sound card, a network or a model. |
