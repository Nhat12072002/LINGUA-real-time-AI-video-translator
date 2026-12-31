# Changelog

What changed for people who use LINGUA. The version numbers follow [Semantic Versioning](https://semver.org).

## 0.3.2

- In a long film, people who appear late get a voice of their own as well. LINGUA used to know 16 speakers at most. An hour with several films reached that number after 21 minutes, and nobody who came later had a name or a voice. Now the number does not run out, and LINGUA mixes up fewer people, because the type of a voice counts: the line of a woman has to sound much more like a man than before to be taken for his.
- When there are more speakers than voices, somebody new gets the voice that was silent for longest. The people who talk with each other then sound different.
- A long list of speakers scrolls by itself, so the settings below it stay within reach.
- Words rarely flash up in music any more. The live text used to show what the recogniser made of a song or a noise, and took the words away again when the line was left out. Now the words of a line appear only when LINGUA clearly hears somebody speak. In return, about one line in ten of a film shows its first words a moment later, and most lines of a song appear only when they are finished.

## 0.3.1

### For films

- Music and noises rarely turn into words any more. A small model that belongs to LINGUA listens to every line as a whole, and a line in which nobody speaks is left out. Before, the recogniser wrote things like "Yeah" and "Thank you" there. A voice that nobody can understand can still become words that were guessed.
- A man who shouts rarely gets the voice of a woman any more. LINGUA used to judge a voice by its pitch, and now it recognises how the voice sounds. When the first line of somebody was misleading, the voice is corrected as soon as LINGUA is sure. A young man with a light voice can still be mistaken for a woman. You can then give that speaker another voice on the live page.

## 0.3.0

### In your language

- LINGUA itself is available in 16 languages: Vietnamese, English, Chinese (simplified and traditional), Japanese, Korean, Thai, Indonesian, Malay, Hindi, French, German, Spanish, Portuguese, Italian and Russian. It starts in the language of Windows, and *Settings › General › Display language* changes it at once. When you read your subtitles in one of these languages, the Dashboard offers it.
- The translation reaches everything that LINGUA says: errors and hints, the descriptions of models and voices, the tools of the subtitle window, and the menu beside the clock. Dates, numbers and the names of languages follow as well.
- The setup program speaks the language of Windows, if it is one of 12 of them.

An AI has translated these texts and checked them, but nobody who grew up with the language has read all of them yet. If something sounds wrong, tell us in an issue.

### Easier to use

- When you hide the subtitles in their own window, it tells you for a few seconds which keys bring them back, with an **Undo** button. The live page offers to show them again as well.
- When a video already speaks your language, the live page says that there is nothing to translate, and offers another language.
- *Live text* in the measured times says how long a word takes from the speaker to the screen while a line is still spoken.
- The version is also visible while the sidebar shows only icons.
- Many texts say more plainly what they mean, because several readers misread them. *Live text* is now the only name of what was called "Live preview" and "Instant text", and the comparison of the providers has an *Early start* where it said "Streaming".

### Fixed

- Words that were lost because the computer was too busy went missing without a trace. LINGUA now says so, and what helps.
- A model for live text that cannot be loaded is reported. Before, the text only came later.
- The measured time of a translation also counts quick drafts, and the delay of the subtitles is measured only where there is a translation.
- An exported file has its name and the names of its speakers in the language of the interface, and messages with numbers write them the way your language does.
- *Context* says when the quick models ignore earlier lines.
- ElevenLabs sends the time of every word with each line, and LINGUA keeps them in every mode.

## 0.2.0

After the update, press **Download** in the card *LINGUA can be faster* on the Dashboard. Most of the new speed comes with a few more models. If you use the Vietnamese voice VAIS1000, download it again, because it has a new file. Version 0.1.0 does not start any more afterwards, because it cannot read the new database.

### Faster

- **Text appears while somebody speaks.** With the new model "Nemotron 3.5 Streaming" the words are on the screen less than half a second after they were said. It is meant for computers with 16 GB of memory or more.
- **Translation appears while somebody speaks.** Fifteen small language packs from Mozilla translate every new word in milliseconds. Where the large model is better, its translation replaces the draft when the sentence is complete.
- A line no longer waits for the next pause. When somebody speaks without a break, it ends at a short dip between two words, so that the translation and the voice come about a third sooner.
- LINGUA recognises and translates a line while the pause behind it still lasts.
- Recognition with Cohere Transcribe takes less than half the time, because the model checks what is already on the screen and does not write it again.
- The large translation model reads a line before it is complete, so less is left to do at its end.
- OpenAI and compatible servers send a translation while they write it, and LINGUA shows it at once.
- Dubbing starts much sooner. The voices speak the first half of a sentence while the second half is still calculated, and LINGUA prefers small voices that answer in a tenth of a second, unless you choose *Accurate*.
- When the translation takes longer to say than the original, the voice catches up in the middle of a line, as soon as the next one is ready. The pitch stays the same.
- On a computer with at least 12 GB of memory, the models are loaded when LINGUA starts, so a session begins at once. The voices for the first man and the first woman are among them, so their first lines are not late.
- Windows no longer slows LINGUA down behind a full-screen video.

### Voices

- Ten more Supertonic voices, twenty in total, for 31 languages.
- Twelve quick voices for Vietnamese, English, Chinese, German, French and Spanish.
- The voice library plays samples, filters by language, gender and speed, finds voices that sound mature, cinematic or conversational, and shows how to add the free voices of Windows.
- Every speaker can have a voice of their own, and gets the automatic one back with one click.
- Amounts, years and ranges such as "$5M" or "10–20" are read as people say them.

### Languages

- *Auto detect* follows a dialogue that changes its language, and a single wrong guess no longer spoils a line.
- A language that the recommended model does not know is passed on to another installed model.
- A line that was cut in the middle of a sentence is recognised together with the line before it, which leaves fewer wrong words.

### Interface

- New pages: Dashboard, Live Translator, Voice Library, Translation History, Subtitle Studio, Glossary and Settings.
- A guided setup downloads what your languages need and lets you listen to the voices.
- *Settings › Performance › Speed or accuracy* decides how long LINGUA waits for a better result: *Fast*, *Balanced* or *Accurate*. With *Accurate*, an online translator that reads earlier lines gets twice as many of them as with *Balanced*, which can cost more.
- A calmer and brighter design, in dark and light, with a preview of the subtitles over a film.
- The live page shows the last minutes of the dialogue as a timeline.
- Every page can be used with the keyboard alone and is made for screen readers.

### Changed

- The shortcut that locks the subtitles is now `Ctrl+Shift+K`. On computers with an AMD graphics card, the old one belonged to the AMD software. LINGUA changes the old one by itself when Windows refuses it.

### Fixed

Sessions:

- The subtitles begin and go on when the voice cannot be reached. The voice comes back by itself.
- A new key or a new model is used at once, and the sentence that is being spoken is not interrupted. The recogniser that you have chosen also takes over when its model or its key comes later.
- The last session stays on the page until a new one has really started.
- Without *Keep models in memory*, LINGUA gives the memory back as soon as the models have nothing to do.
- When you change the recogniser during a session, the old one gives its memory back after its last line.

Sound:

- Every other program gets its volume back, each window its own one, also after a crash and also when the program was closed while it was quiet.
- Only what plays on the chosen device is turned down.
- LINGUA never listens to the device that it speaks on, also when Windows moves the voice to another device.
- A voice that is not installed no longer stops the start. Another installed voice speaks until the chosen one is there.
- A chosen headset that is switched off no longer stops the start. The voice plays on the default device until the headset is back. A session that began without any playback device gets its voice with the first one.
- LINGUA goes on listening after the computer has slept.
- LINGUA hears a browser that was opened by a link in LINGUA.
- Two voices of Windows no longer speak their first words at the same moment. Windows itself ended the whole program when they did.
- A voice that breaks off fades out instead of clicking.
- Digital silence, as in films, no longer counts as speech for up to a second.

Subtitles and windows:

- The subtitles stay above a player that fills the screen, and leave when the session is over.
- A subtitle that has left the screen no longer comes back with the next line, and its rows no longer change while somebody reads them.
- The shortcuts for the subtitles and for the mode keep what was chosen before.
- A double click on *Start translating* starts a session. It used to start and cancel it. Everywhere else, too, the second click no longer presses the button that has just appeared under the mouse.
- LINGUA starts again when it is opened while it is still closing, and its window stays closed when you have closed it.
- A window whose web view has crashed comes back by itself.

Text and translation:

- What you forbid holds at once, also for a line that is on its way: no request leaves the computer after *Keep everything on this computer* was switched on.
- The recogniser no longer repeats the same words endlessly in noise, and no longer hears a "Thank you" in a breath.
- A translation no longer repeats the line before it, and notes of small models no longer end up in the subtitles.
- Short lines are spoken completely.
- A correction counts at every moment, also while the line is still translated or spoken.
- *Play voice* speaks the words that the line has now, with a voice that knows their language.
- Another spoken language counts from the line that is being spoken. The last line no longer pulls the next one back into the old language, and words of two languages no longer share a line.
- Russian is no longer taken for Polish without a word: LINGUA asks which language is spoken.
- Chinese appears in traditional characters when you have chosen them for the spoken language.

History:

- A session that a crash has cut off is complete in the history.
- The search finds words with typographic signs.
- What you have typed in the Subtitle Studio stays when a filter hides the line.
- A deleted session also disappears from the live page.

Providers and models:

- Messages name the real reason: a refused key, a missing permission, a country without service, a moved server, a wrong certificate or no internet.
- *Give up after* counts for all attempts together.
- What goes to a server on this computer never goes to a proxy.
- A stored key is only ever sent to the address that it was entered for.
- The voices of OpenAI have speaking styles.
- A server can go on without its stored key.
- A failed download can be tried again or removed, and the question before you delete a model says what will change. A download that was interrupted because LINGUA was closed is offered again and goes on where it has stopped.
- A provider that a running session works with cannot be deleted, and a deleted model is no longer chosen anywhere.
- The status names the voice that really speaks, also when it is a favourite.

## 0.1.0

The first version: captures the sound of the computer, recognises 14 languages offline (and more with other models), translates with a local model or a cloud provider, shows floating subtitles and speaks the translation.
