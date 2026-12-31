# Tests by hand

Automated tests check the parts of LINGUA. These ten scenarios check the finished program with real videos, a real sound card and real models. Go through them before every release, and write down which ones were left out.

Nobody has gone through all of them yet, for any version up to 0.3.1. A script operated the finished program with recorded speech, and a first user has used it with real videos. Two films with several speakers (6) showed [weaknesses](../DEVELOPMENT_PROGRESS.md#two-films), and 0.3.1 repairs most of them. A script has moved the video and the voice to [other devices](../DEVELOPMENT_PROGRESS.md#another-playback-device) (7), but nobody has unplugged one yet. A whole hour (10) is [still open](../DEVELOPMENT_PROGRESS.md#next-concrete-action).

**Before you start**

- Build LINGUA (`npm run release`) and open `release/LINGUA/LINGUA.exe`.
- In the setup, choose *Vietnamese* under *I want to read*, then choose *On this computer*, and switch on *Speak the translation*, because scenario 4 needs a voice. Press **Download** in the last step, and wait until all models are there.
- Have two videos ready: one in English with clear speech, and one in which at least two people talk to each other.
- Set *Settings › Performance › Speed or accuracy* to *Balanced*.

## 1. Recognition

1. Open YouTube in a browser and play an English video.
2. Press **Start translating** on the page *Live Translator*, or `Ctrl+Shift+S`.

**Expected:** The meter moves with the sound. The English words appear while they are spoken. The label at the top says what LINGUA listens to.

## 2. Translation

1. Choose *Vietnamese* as your language.
2. Play the video again.

**Expected:** Every line gets a Vietnamese translation, which can still change until the line is complete. Changing the language while LINGUA runs counts from the line that is being spoken.

## 3. Two languages at once

1. Switch on *Original subtitles* and *Translated subtitles*.
2. Put the video into full screen.
3. Press `Ctrl+Shift+D` twice.

**Expected:** The subtitle window stands above the video and shows both languages. The shortcut hides the original and brings it back. The window can be moved and resized, and with `Ctrl+Shift+K` it stays where it is.

## 4. Voice

1. Choose the mode *Both*.
2. Set *Original sound* to *Lower*, then to *Mute*, then to *Keep*.

**Expected:** A Vietnamese voice speaks each line, one after the other. With *Lower*, the video gets quieter only while the voice speaks. With *Mute*, it is silent all the time. With *Keep*, it stays as loud as it was. After **Stop** the video is as loud as before. LINGUA never translates its own voice.

## 5. Another voice

1. Open the *Voice Library* while the session runs. Switch off *A voice for every speaker* there, so that one voice speaks for everybody, and choose another voice for Vietnamese.

**Expected:** The next line has the new voice. A sample in the library can be played at any time. The voice of the session waits until it is over, and the subtitles go on.

## 6. Several speakers

1. Switch on *Tell speakers apart* and *A voice for every speaker*.
2. Play the video with two people.

**Expected:** The dialogue shows different speakers, each with a colour and, after a few lines, a voice of their own. A speaker can be renamed and given another voice.

## 7. Another device

1. Plug in headphones, or choose another playback device in Windows, while the session runs.
2. Choose another device under *Settings › Audio devices › Play the voice on*.

**Expected:** LINGUA goes on listening without a restart, and the voice plays on the new device. When the chosen device disappears, a message says so, and the voice moves to the default device.

## 8. No internet

1. Start a session with the local models and switch the internet off.
2. Do the same with a cloud provider for the translation. Recognition stays on this computer.

**Expected:** The local session does not notice anything. With the cloud provider the original text goes on, and the quick translation of this computer stands in for the better one. A message says once that the provider cannot be reached, and its translation returns by itself with the connection.

## 9. Closing while it runs

1. Choose *Lower* or *Mute* for the original sound and start a session with a voice.
2. Close the window while a line is being spoken.
3. End LINGUA in the Task Manager during a session, and start it again.

**Expected:** The program ends within a few seconds, and all other programs have their old volume. After the hard end the volume comes back at the next start, and the lines so far are in the history.

## 10. A long session

1. Let a session run for at least one hour. The Task Manager or the live page shows the memory.

**Expected:** The memory stays about the same after the first minutes. The delays do not grow. The page still scrolls smoothly.

## Without a video

The latency tool sends a recording through the real engine and the real models, without a window and without sound: see [Measure the delay](../DEVELOPMENT.md#measure-the-delay). In a minute it covers the scenarios 1 and 2 and the voice of scenario 4, and 10 when it repeats the recording. It shows neither who speaks nor how loud the video is, so scenario 6 and the volume in scenario 4 have to be tested by hand.
