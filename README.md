<div align="center">

<img src="src-tauri/icons/icon.svg" width="88" alt="">

# LINGUA

**Live translation of everything your computer plays.**

Subtitles above any video, in your language, while it plays. With an AI voice if you like.<br>
Free on your own computer, without an account and without an upload.

[![Download](https://img.shields.io/github/v/release/Nhat12072002/LINGUA-real-time-AI-video-translator?label=download&color=2EA043)](https://github.com/Nhat12072002/LINGUA-real-time-AI-video-translator/releases/latest)
![Platform](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078D4)
![Rust](https://img.shields.io/badge/Rust-1.94%2B-B7410E)
![Tauri](https://img.shields.io/badge/Tauri-2-24C8DB)
![React](https://img.shields.io/badge/React-19-61DAFB)
![TypeScript](https://img.shields.io/badge/TypeScript-strict-3178C6)

[Tiếng Việt](docs/HUONG_DAN.md) · [Install](#install) · [First translation](#your-first-translation) · [User guide](#user-guide) · [Speed](#speed) · [Privacy](#privacy-and-security) · [Problems](#troubleshooting)

<img src="docs/images/live-subtitles.webp" alt="English speech becomes Vietnamese subtitles while somebody is still speaking" width="860">

<sub>The subtitle window at work, filmed at real speed on a laptop. Spoken sentences: <a href="https://huggingface.co/datasets/google/fleurs">FLEURS</a>, CC BY 4.0. The landscape is drawn.</sub>

</div>

LINGUA is a Windows application that translates videos, streams and calls while they play. It listens to the sound of the computer, recognises what is said, translates it, and shows subtitles in a floating window above any program. The translation can use the lines before and your own glossary. LINGUA can also speak it with an AI voice, and it turns the original sound down meanwhile.

There is no file to choose and no browser extension to install. If you can hear it, LINGUA can translate it: YouTube, streaming sites, video calls, VLC, games.

<table>
<tr><td>🎧 <b>Hears every program</b></td><td>All sound of the computer, one application, one playback device, or the microphone</td></tr>
<tr><td>⚡ <b>Writes along</b></td><td>The words and a first translation appear while the sentence is still being spoken</td></tr>
<tr><td>💬 <b>Subtitles above everything</b></td><td>Original, translation or both. Movable, lockable, in the look you choose</td></tr>
<tr><td>🗣️ <b>Speaks the translation</b></td><td>A different voice for every speaker in most languages, one line after the other, never two at the same time</td></tr>
<tr><td>🔒 <b>Private</b></td><td>Runs completely on your computer. Online services are possible, and subtitles never need them</td></tr>
<tr><td>📝 <b>Remembers</b></td><td>History with search, corrections, speaker names, and export as SRT, WebVTT or text</td></tr>
<tr><td>🌐 <b>Speaks your language</b></td><td>Menus, buttons and messages in 16 languages, which you can change at any time</td></tr>
</table>

## Contents

- [Install](#install)
- [Your first translation](#your-first-translation)
- [User guide](#user-guide): [live page](#live-translator), [subtitle window](#subtitle-window), [voices](#voice-library), [subtitle studio](#subtitle-studio), [glossary](#glossary), [history](#translation-history), [settings](#settings), [shortcuts](#keyboard-shortcuts)
- [Speed](#speed)
- [Local models](#local-models)
- [Online services](#online-services)
- [Languages](#languages)
- [Privacy and security](#privacy-and-security)
- [Troubleshooting](#troubleshooting)
- [How it works](#how-it-works)
- [Development](#development)
- [What has been tested](#what-has-been-tested)
- [Copyright and responsible use](#copyright-and-responsible-use)
- [Licence](#licence)

## Install

### What your computer needs

| | Minimum | Recommended for local models |
| --- | --- | --- |
| System | Windows 10 version 2004, 64 bit | Windows 11 |
| Processor | 64 bit | 6 cores from 2020 or later |
| Memory | 8 GB | 16 GB |
| Free disk space | 200 MB | 4 GB with the recommended models |
| Graphics card | Not needed | Not needed |
| Internet | For online services | Only for the first download |

LINGUA was developed and tested on one laptop with Windows 11. Nobody has tried Windows 10, other sound cards or processors without AVX2 yet, so you may be the first. From version 2004 on, Windows 10 has every function that LINGUA needs.

LINGUA uses the WebView2 runtime. It is part of Windows 11 and of every updated Windows 10.

### Get the application

Download one of these two from the **[releases page](https://github.com/Nhat12072002/LINGUA-real-time-AI-video-translator/releases/latest)**:

| | File | What it does |
| --- | --- | --- |
| **Setup** | `LINGUA_0.3.2_x64-setup.exe` | Installs LINGUA for your Windows account, with an entry in the Start menu |
| **Portable** | `LINGUA_0.3.2_x64-portable.zip` | Needs no installation. Unpack the folder and open `LINGUA.exe` in it |

> [!NOTE]
> The program is not signed with a paid certificate, so Windows may show "Windows protected your PC" at the first start. **More info** and then **Run anyway** opens it.

GitHub builds both files from the source code of the release. You can also build them yourself. [Install the tools](DEVELOPMENT.md#set-up-the-computer) first, then:

```powershell
git clone https://github.com/Nhat12072002/LINGUA-real-time-AI-video-translator.git
cd LINGUA-real-time-AI-video-translator
npm ci
npm run release
```

The results are in the folder `release`.

### Update

Start the new setup, or use the new portable folder instead of the old one. Your settings, your history and the models stay. After version 0.2.0 or a later one, that is all. Since 0.3.0 LINGUA speaks the language of Windows, and you can [choose another one](#lingua-in-your-language).

After version 0.1.0, also press **Download** in the card *LINGUA can be faster* on the Dashboard, because most of the new speed comes with a few more models. If you use the Vietnamese voice VAIS1000, download it again, because it has a new file. Version 0.1.0 does not start any more afterwards, because it cannot read the new database.

## Your first translation

<img src="docs/images/setup.png" alt="The setup in four short steps" width="860">

LINGUA opens with four short steps, and you can skip each of them.

1. **Languages.** Choose what is spoken and what you want to read. *Auto detect* finds out by itself what is spoken, and the page names the languages that it knows.
2. **Where it works.** *On this computer* is free and private. Press **Download** to get the models. That is needed only once, and you can go on with the next steps meanwhile. *With your own account* uses an online service that you pay for yourself.
3. **Voice.** Subtitles are enough for many people. Switch the voice on here if you want to hear the translation, and listen to a sample first.
4. **Good to know.** The shortcuts, and what is stored. When everything is there, press **Start translating**.

Then play a video in any program. The subtitles appear at the bottom of the screen, and `Ctrl+Shift+S` starts and stops the translation from any program while LINGUA is running.

> [!TIP]
> Headphones or speakers make no difference. LINGUA takes the sound from Windows and not from the air, and it never hears its own voice. Wear headphones only when you let it listen to the microphone and speak at the same time.

## User guide

### Dashboard

<img src="docs/images/dashboard.png" alt="Dashboard with the start button, the languages, recent sessions and the state of the accounts" width="860">

*The pictures of the pages show sample data.*

The dashboard starts a translation with the languages you used last, shows whether recognition, translation and voice are ready, and leads back to your last sessions.

### Live Translator

<img src="docs/images/live.png" alt="Live page with the dialogue, the speakers and the delays" width="860">

| Control | What it does |
| --- | --- |
| **Languages** | Spoken language and your language. The button between them swaps the two |
| **Listen to** | All applications, one application, one playback device, or a microphone |
| **Mode** | *Subtitles*, *Voice*, or *Both* |
| **Original subtitles, Translated subtitles, Translated voice** | Each one can be switched on its own while the session runs |
| **Original sound** | *Keep* it, *Lower* it while a voice speaks, or *Mute* it. The control is in the section *Voice* on the right, while the translated voice is on |
| **Start translating / Stop** | Stop ends listening and the voice at once. Lines that were already heard are still finished as text, for up to four seconds |

The dialogue shows every line with its speaker, the original and the translation. A line that ends with "…" is not complete yet, and its words can still change. Below the dialogue, LINGUA shows how long each step takes. These numbers are measured, and a dash means that there is no measurement yet.

While LINGUA listens, the window always shows what it listens to and where the data goes.

### Subtitle window

<img src="docs/images/overlay.png" alt="The subtitle window above a film: the original sentence and its translation" width="860">

| You want to | Do this |
| --- | --- |
| Move it | Drag it with the mouse |
| Change its size | Drag an edge or a corner |
| Change the text size | **Smaller text** and **Larger text** in the bar that appears in the upper right corner of the window when you move the mouse over the subtitles |
| Keep it in place | **Lock position**, or `Ctrl+Shift+K` |
| Click through it | Lock it and switch on *Let clicks through* in *Settings › Subtitle appearance* |
| Hide it, or show it again | `Ctrl+Shift+H`. While nothing is translated, the keys show it for a few seconds, so that you can arrange it |
| Get it back when it is lost | *Settings › Subtitle appearance › Position* |

It stays above other windows, never takes the keyboard from the video, and remembers its place and size. A video in *exclusive* full screen, as in some games, covers every other window. Choose *borderless window* in the game then.

### Voice Library

<img src="docs/images/voices.png" alt="Voice library with search, filters and samples" width="860">

- Search and filter the voices by provider, gender, age and accent, and play a sample of each one. A free voice that is not on your computer yet shows a download button instead.
- Choose one voice for each language. LINGUA remembers it.
- Accents are named where the publisher names them. For Vietnamese, the free voice VAIS1000 is a Northern one, and voices with a Southern or a Central accent can come from an ElevenLabs account.
- **A voice for every speaker** gives each person a voice of their own that fits the original one. LINGUA hears whether a man or a woman speaks. When the first line was misleading, it corrects the voice as soon as it is sure. You can also choose the voice of each speaker yourself. When more people speak than there are installed voices for your language, some of them share one. Chinese has only one voice to download, so everybody gets the same there.
- **Open Windows settings** under *More free voices* leads to the place where you can add voices for many languages. They appear in the library afterwards.
- *Speed*, *Pitch*, *Volume* and *Pause* work with every voice. Further controls appear only when the provider supports them.
- When the dialogue is fast, *Catch up* lets the voice speak a little faster, and lines that are too late are skipped, so that the voice stays with the picture. You find both in *Settings › Voice providers*, under *Keeping up with the video*.

### Subtitle Studio

<img src="docs/images/studio.png" alt="Subtitle studio with the look of the subtitles above a picture" width="860">

**Appearance** changes the look and shows the result at once: ready-made styles, font, size, colours, outline, background, position of the lines, delay.

<img src="docs/images/studio-edit.png" alt="Editing the lines of a session" width="860">

**Edit and export** opens a finished session. Correct the original or the translation of a line, translate it again, listen to it, name the speakers, and export the result.

| Format | Good for |
| --- | --- |
| **SRT** | Video players and editors |
| **WebVTT** | Websites |
| **Text** | Reading, notes and minutes |

Each file can contain the original, the translation or both, with or without the names of the speakers. The times can be shifted when the subtitles do not fit the video.

### Glossary

<img src="docs/images/glossary.png" alt="Glossary with names and terms" width="860">

The glossary decides how names and terms are translated, so that they are the same in every line. There are three kinds: **terms** with a fixed translation, **names** of characters, and words that **keep** their original form. An entry can count for all languages or for one pair. `Ctrl+Z` brings a deleted entry back.

### Translation History

<img src="docs/images/history.png" alt="History with a list of sessions and the dialogue of one of them" width="860">

Every session is stored on this computer, and only as text. The search looks at titles and at everything that was said. `F2` renames a session and `Delete` removes it. In *Settings › Privacy* you can switch the history off, or let LINGUA delete old sessions by itself.

### Settings

<img src="docs/images/settings.png" alt="Settings" width="860">

There is a dark and a light theme, or LINGUA follows Windows:

<img src="docs/images/live-light.png" alt="The live page in the light theme" width="860">

`Ctrl+F` finds any setting, also by the words that other programs use for it.

| Section | What you find there |
| --- | --- |
| **General** | Languages, mode, the language of LINGUA itself, theme, accounts |
| **Audio devices** | What LINGUA listens to, where the voice plays, the original sound |
| **Speech recognition**, **Translation providers**, **Voice providers** | Who does each job, with a table that compares what they can do |
| **Subtitle appearance** | The window and its text |
| **Keyboard shortcuts** | Record other keys, or switch a shortcut off |
| **Performance** | *Fast*, *Balanced* or *Accurate*, processor threads, live numbers |
| **Privacy** | *Keep everything on this computer*, history, what is stored |
| **Advanced** | Models, folders, sensitivity for voices, reset |

### Keyboard shortcuts

They work in every program, also while LINGUA is in the background.

| Keys | Action |
| --- | --- |
| `Ctrl+Shift+S` | Start or stop translating |
| `Ctrl+Shift+D` | Original subtitles on or off |
| `Ctrl+Shift+H` | Show or hide the subtitle window |
| `Ctrl+Shift+M` | Next mode: subtitles, voice, both |
| `Ctrl+Shift+K` | Lock or unlock the subtitle window. After an update from 0.1.0, the keys can still be `Ctrl+Shift+L` |

When you close the window, LINGUA quits and ends a running session. Switch on *Keep running when the window is closed* in *Settings › General*, and it goes on beside the clock instead. The menu of its icon starts and stops the translation, shows and locks the subtitles, and quits LINGUA.

## Speed

A subtitle that comes late is not worth much, so LINGUA works while people speak instead of waiting for the end of the sentence:

1. A model for live text writes the words down as they are said.
2. A small translator turns the open line into your language again with every new word. That takes milliseconds.
3. As soon as a pause begins, the careful recogniser works on the whole line and replaces the first version. Where the large translator is better, it translates the line once more. When nobody pauses, LINGUA cuts at a short dip between two words.
4. The voice speaks the first part of the line while the rest is still being generated. When a translation takes longer to say than the original, the voice catches up by speaking a little faster.

**Settings › Performance › Speed or accuracy** decides how long LINGUA waits for a better result:

| | For |
| --- | --- |
| **Fast** | Live streams, games and calls, and slower computers. It translates shorter pieces |
| **Balanced** | Most videos |
| **Accurate** | Lectures and films in which every nuance counts. It waits for whole sentences and takes the richest voice |

How long that takes on a laptop with a Ryzen 5 5600H and without a graphics card, everything on the computer itself:

| From the end of a sentence until | the subtitle is complete | the voice begins |
| --- | --- | --- |
| **Fast**, English to Vietnamese | 0.2 to 0.3 s | 1.0 to 1.1 s |
| **Fast**, Vietnamese to English | 0.2 s | 0.3 to 0.4 s |
| **Balanced**, English to Vietnamese | 0.3 to 0.7 s | 1.6 to 1.7 s |
| **Balanced**, Vietnamese to English | 0.3 s, and the careful version after 1.1 to 1.2 s | 1.5 to 1.9 s |

Half of the lines were quicker. The two numbers come from a measurement of the engine and from 24 minutes with the finished program, both while other programs were working. The words themselves do not wait for the end of a sentence: they are on the screen less than half a second after they were said, together with a first translation. With the same recording, version 0.1.0 needed 2.1 s for a subtitle and showed nothing before.

If the numbers on your computer are much higher, see [Troubleshooting](#troubleshooting).

## Local models

LINGUA runs all models inside its own process. There is no server to start, no Python and no graphics card requirement. The models are downloaded once from fixed revisions, checked with SHA-256, and used offline afterwards.

| Job | Model | Languages | Download | Licence |
| --- | --- | --- | --- | --- |
| Recognition | **Cohere Transcribe 2 Nano** (recommended) | 14, Vietnamese, Chinese, Japanese and Korean included | 955 MB | Apache-2.0 |
| | Parakeet TDT 0.6B v3 | 24 European languages, with word times | 672 MB | CC-BY-4.0 |
| | Qwen3-ASR 0.6B | 30, with Thai, Hindi, Indonesian and Malay | 987 MB | Apache-2.0 |
| | Whisper small | 47 | 375 MB | MIT |
| Live text | **Nemotron 3.5 Streaming** by NVIDIA. Writes the words while they are spoken. For computers with 16 GB of memory or more | 28, Vietnamese, Chinese, Japanese and Korean included | 682 MB | OpenMDW-1.1 |
| Translation | **Hy-MT3 1.8B** (recommended) | All languages of LINGUA | 1.26 GB | Apache-2.0 |
| Quick translation | One small pack for each language, trained by Mozilla for Firefox | Vietnamese, Chinese, Japanese, Korean, Thai, French, German, Spanish, Portuguese, Italian, Russian, Arabic, Hindi, Indonesian, each with English | 30 to 87 MB | MPL-2.0 |
| Voices | **Supertonic 3** (recommended), 20 voices | 31, Vietnamese included. No Chinese, Thai or Malay, see [Languages](#languages) | 145 MB | OpenRAIL-M |
| Quick voices | Piper VAIS1000, one voice | Vietnamese | 64 MB | CC-BY-4.0 |
| | Paradee, four voices | English, American and British | 24 MB | Apache-2.0 |
| | Paradee, one voice | Chinese, simplified and traditional | 16 MB | Apache-2.0 |
| | Piper, two voices for each language | German, French, Spanish | 63 or 77 MB for each voice | CC0, CC-BY or CC-BY-SA |
| Speakers | **CAM++** (recommended) | Any | 28 MB | Apache-2.0 |
| Voice detection | Silero VAD finds the lines, and CED-Tiny by Xiaomi leaves out those in which nobody speaks | Any | Part of LINGUA | MIT, Apache-2.0 |

With "Automatic", LINGUA uses the best installed recognition model for the language that is spoken. *Auto detect* starts with the recommended model, which tells its 14 languages apart. When Qwen3-ASR or Whisper small is installed as well, LINGUA asks it as soon as two lines in a row sound like none of them.

The quick voices are smaller. They sound a little plainer, but they start to speak after about a tenth of a second and leave more of the processor to the other models. LINGUA offers the one for your language and prefers it, except in *Accurate*. In the voice library you can choose any other voice, and each one that LINGUA downloads shows its licence.

The quick translation needs milliseconds instead of seconds, so a first translation appears while somebody is still speaking: on a laptop with a Ryzen 5 5600H about 20 ms for a sentence of 14 words from English into Vietnamese, and 50 to 100 ms from Japanese into Vietnamese, which takes two packs. When both kinds are installed, "Speed or accuracy" decides who writes the finished line:

| | Quick translation | Hy-MT3 1.8B |
| --- | --- | --- |
| **Fast** | Every language that has a pack | The other languages |
| **Balanced** | Languages where it is as good as the large model: from English, French, German, Spanish and others, for example into Vietnamese | From Vietnamese, from or into Chinese, Japanese, Korean, Thai and Hindi, and the languages without a pack |
| **Accurate** | Nothing. It only shows the first version | Every line |

The difference is largest in colloquial Vietnamese: in 40 lines of film dialogue, the quick translation into English missed the meaning of 20, and Hy-MT3, which reads the lines before as well, of 11. From English into Vietnamese both were wrong in 7 of 50 lines.

A line with a term of your glossary goes to the large model, because the small ones cannot use it. When only the quick translation is installed or chosen, the glossary has no effect, and its page says so.

## Online services

A provider is entered once and can do several jobs. Every job can use another provider, and local models can be mixed with online services.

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

The interface shows only what the chosen provider really supports. Translation styles, such as *cinematic* or *formal*, work with OpenAI, DeepL and compatible servers. Speed, pitch and volume of a voice always work, because LINGUA changes them itself when the provider cannot.

Online services charge for their work, so they get only finished lines. The words of a sentence that is still being spoken appear only when recognition runs on this computer. OpenAI and compatible servers send a translation while they write it, and LINGUA shows it at once.

LINGUA is not affiliated with any of these providers.

## Languages

Seventeen languages are the guaranteed core: Vietnamese, English, Chinese (Simplified and Traditional), Japanese, Korean, Thai, French, German, Spanish, Portuguese, Italian, Russian, Arabic, Hindi, Indonesian and Malay. Thirty-one more are available, depending on the selected services.

There are local models for subtitles in all 48 languages, but 15 languages have no voice to download: Thai, Malay, Norwegian, Serbian, Hebrew, Persian, Urdu, Bengali, Tamil, Telugu, Filipino, Khmer, Lao, Burmese and Cantonese. The voices of Windows or an online service can speak them:

| Voices | Which of the 15 languages they speak |
| --- | --- |
| Windows, free | Thai, Malay, Norwegian, Hebrew, Tamil and Cantonese |
| Azure Speech | All of them |
| ElevenLabs | All of them with the model *Eleven v4*. The default model, *Flash v2.5*, speaks only Malay, Norwegian, Tamil and Filipino |
| Google Cloud | All except Persian, Khmer, Lao and Burmese |
| OpenAI | All except Bengali, Telugu, Khmer, Lao, Burmese and Cantonese |

You choose who speaks in the [voice library](#voice-library), and **Open Windows settings** there leads to the voices of Windows. The lists of the online services come from their documentation. Chinese has one voice to download, while Windows and the online services have more.

*Auto detect* notices which language is spoken, also when it changes within a video. It knows the languages of your recognition models or of your online service, except those of Parakeet, which cannot tell languages apart. A click on the number below *Auto detect* in *Settings › General* names the languages that your local models tell apart. If you know what is spoken, choose it yourself. Then no line can be mistaken for another language.

### LINGUA in your language

<img src="docs/images/languages.png" alt="The same page of LINGUA in four languages" width="860">

LINGUA itself speaks 16 languages: English, Vietnamese, Chinese (Simplified and Traditional), Japanese, Korean, Thai, Indonesian, Malay, Hindi, French, German, Spanish, Portuguese, Italian and Russian. It starts in the language of Windows. Choose another one in *Settings › General › Display language*, or at the top of the setup. This does not change the languages that you translate.

An AI has written the translations of the interface, and no native speaker has checked all of them yet. If a text is wrong or sounds odd, please [tell us](https://github.com/Nhat12072002/LINGUA-real-time-AI-video-translator/issues).

## Privacy and security

- **Audio is never written to disk.** It is processed in memory and then forgotten.
- **Recording is never hidden.** While LINGUA listens, the window shows what it listens to, where the data goes, and a stop button.
- **The microphone stays off** unless you select it as the source.
- **Online services are your choice.** Before you select one, LINGUA says what is sent to whom. *Keep everything on this computer* in *Settings › Privacy* refuses every connection that would send content out.
- **API keys live in the Windows Credential Manager.** They are never written to a file, a log or the database, and the interface never gets them back. A key goes only to the address you entered it for.
- **Transcripts stay on this computer** in a local database. You can delete a session or everything, or switch the history off. Deleted text is overwritten.
- **No telemetry.** LINGUA contacts only the providers that you configure, and the servers that keep the models when you download one: Hugging Face, GitHub, and the public store of Mozilla at Google.

| What | Where |
| --- | --- |
| Settings, history, glossary | `%APPDATA%\app.lingua.desktop\lingua.db` |
| Downloaded models | `%LOCALAPPDATA%\app.lingua.desktop\models` |
| Technical logs, without keys and without transcripts | `%LOCALAPPDATA%\app.lingua.desktop\logs` |
| API keys | Windows Credential Manager, `LINGUA/connection/…` |

## Troubleshooting

| Problem | Reason and solution |
| --- | --- |
| No subtitles although a video plays | Look at the level meter on the live page. When it does not move, check that the player is not muted and that *Listen to* names the right source. To hear only the translation, choose *Mute* under *Original sound* instead of muting the player. If the meter still does not move, the program may protect its sound from capture, and LINGUA receives silence. Another program can help, for example a browser instead of a store app. |
| The subtitles are gone, or were hidden by accident | Press `Ctrl+Shift+H`. Or switch on *Live Translator › Subtitle window › Show the subtitle window* in the column on the right. In a narrow window, the icon *Show the controls* at the top opens this column. Or right-click the LINGUA icon beside the clock and choose *Show subtitles*. When you press **Hide subtitles**, the window names the keys for a few seconds and offers **Undo**, and the live page offers to show the window again. |
| There are subtitles, but no translation | The video probably speaks your language already, so there is nothing to translate. The live page then says "Already in Vietnamese", for example. To read another language, choose it as your language on the live page. |
| Subtitles come late | Choose *Fast* in *Settings › Performance*. In *Settings › Advanced*, install the quick translation for your language, and for the spoken one if that is not English. With 16 GB of memory or more, install Nemotron 3.5 Streaming as well. Close programs that need the whole processor. |
| The voice falls behind | Speech in one language can take longer than in another. Leave *Catch up* on, or choose a faster voice in the voice library. |
| The subtitle window is on the wrong screen, or out of sight | *Settings › Subtitle appearance › Position* brings it back to the bottom of the screen that shows the LINGUA window. |
| I cannot move the subtitle window | It is locked. `Ctrl+Shift+K` unlocks it. |
| Music is recognised as speech | LINGUA leaves out most lines in which nobody speaks. When too many remain, lower *Voice sensitivity* in *Settings › Advanced*. |
| A shortcut does nothing | Another program uses the same keys. Choose others in *Settings › Keyboard shortcuts*. |
| A program does not get quieter while LINGUA speaks | Its sound bypasses the volume mixer of Windows (exclusive mode, some HDMI receivers). |
| "Windows protected your PC" | The program has no paid signature. **More info**, then **Run anyway**. |
| Something else | *Settings › Advanced › Technical logs* opens the logs. They contain neither keys nor dialogue. |

Problems while building are in the [development guide](DEVELOPMENT.md#problems).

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

1. **Capture.** Windows hands LINGUA the sound of all programs except LINGUA itself. A dubbed voice can therefore not return to the recogniser. A microphone would hear it from the speakers, so LINGUA does not listen to the microphone while it speaks.
2. **Segmentation.** A neural voice detector separates speech from music and noise. Pauses decide where a line ends. When somebody speaks without a pause, a line ends at a short dip between two words.
3. **Recognition.** Every line is turned into text. When recognition runs on this computer, a preview appears while the sentence is still being spoken. Recognisers also hear words in music, so a second small model listens as well. While a line is being spoken, its words appear only when that model clearly hears somebody speak. A finished line is shown unless nobody speaks in it.
4. **Translation.** A translator that can use them also gets the last lines and your glossary, so that pronouns, names and tone stay consistent. OpenAI and compatible servers get the names of the speakers as well. The quick packs see one line at a time.
5. **Output.** Subtitles appear at once. With dubbing, a voice is generated line by line and scheduled so that lines never overlap and never play long after the scene.

Each stage has bounded queues. When a service is slow, LINGUA drops the oldest unfinished work instead of falling further and further behind, and it tells you about it.

[ARCHITECTURE.md](ARCHITECTURE.md) explains the parts, the threads, the contracts between them and the reasons for the main decisions.

## Development

LINGUA is a Rust workspace with a thin Tauri shell and an interface in React and TypeScript. The interface also runs in a browser with sample data, without Rust, models or sound:

```powershell
npm ci
npm run preview:ui
```

| Command | Purpose |
| --- | --- |
| `npm run app` | Start the desktop application with live reload |
| `npm run release` | Build the setup program and the portable folder |
| `npm test`, `npm run typecheck`, `npm run lint` | Check the interface |
| `cargo test --workspace` (in `src-tauri`) | Test the backend |

| Document | Content |
| --- | --- |
| [DEVELOPMENT.md](DEVELOPMENT.md) | Tools, tests, recipes, releases, rules |
| [ARCHITECTURE.md](ARCHITECTURE.md) | The parts, the contracts between them, and the reasons for the main decisions |
| [DEVELOPMENT_PROGRESS.md](DEVELOPMENT_PROGRESS.md) | State, measurements and known limits |
| [CHANGELOG.md](CHANGELOG.md) | What is new in each version |
| [docs/MANUAL_TESTS.md](docs/MANUAL_TESTS.md) | Ten tests by hand for the finished program |

Every change is made on a branch and merged into `main` after all checks have passed. Commit messages follow [Conventional Commits](https://www.conventionalcommits.org).

## What has been tested

This page calls something available only when it exists and has been tested on one laptop with Windows 11. The last row names what nobody has tried yet. How the other parts were tested differs:

| Part | Tested with |
| --- | --- |
| Capture, playback, lowering of other programs | Real sound devices |
| Local recognition, translation, voices, speakers | The real models and real recordings |
| The finished program | A script, which is not part of this repository, operated it on a real Windows desktop while recorded speech played: setup, subtitles, the three modes, voices, a server that does not answer, history, export, the subtitle window, and an update from 0.1.0 |
| Downloads | Every model of the catalogue, from the servers of its publisher |
| Online services | Simulated servers that follow the official documentation. No paid account was used yet |
| Interface | Automated tests, pictures of every page, and a search for texts that are cut off in each of the 16 languages |
| Windows 10, other sound cards, processors without AVX2 | Nobody has tried them yet. From version 2004 on, Windows 10 has every function that LINGUA needs |

## Copyright and responsible use

LINGUA uses the audio capture that Windows offers to applications. It does not bypass copy protection, does not read protected streams and does not touch the content of a browser. If a program protects its sound from capture, LINGUA hears silence.

You are responsible for having the right to translate the content that you play. Generated voices are artificial. Tell your audience when you share them.

## Licence

No open-source licence has been chosen yet. All rights are reserved by the author until a licence file is added.

The models and libraries have their own licences. The models are listed under [Local models](#local-models), and their files are downloaded from their publishers. Only small parts belong to this repository: the voice detector Silero, the sound model CED-Tiny, three word lists, and the changed graphs of Supertonic 3 and Nemotron without their weights. [licenses/](licenses/README.md) names all of them, and every release contains this folder.
