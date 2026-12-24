# Voices

LINGUA downloads these voices when the user asks for them. They are not part of the program. The files
come from the addresses in `src-tauri/crates/lingua-local/src/catalog.rs`, each with a fixed revision and
its SHA-256.

## Piper, Vietnamese (VAIS1000)

- Voice: [piper-voices](https://huggingface.co/rhasspy/piper-voices/blob/97f2183611472245675bc257b5849a85ad0e853e/vi/vi_VN/vais1000/medium/MODEL_CARD),
  [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
- Recordings: "VAIS-1000: a Vietnamese Speech Synthesis Corpus",
  <https://ieee-dataport.org/documents/vais-1000-vietnamese-speech-synthesis-corpus>, CC BY 4.0.
- Trained from a voice that was made with the recordings of Hi-Fi TTS, <https://www.openslr.org/109>, CC BY 4.0.
- Pronunciation: `lexicon-vi.txt` from the [voice models of sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx/releases/tag/tts-models),
  Apache-2.0.

## Paradee, English (Heart, Isabella, Puck, Fable)

- Voices: [Paradee-8M-v1.3](https://huggingface.co/sahilmahendrakar/Paradee-8M-v1.3),
  [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0), made from
  [Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M), Apache-2.0.
- Pronunciation: `lexicon-us-en.txt` and `lexicon-gb-en.txt` from the
  [Kokoro package of sherpa-onnx](https://huggingface.co/csukuangfj/kokoro-int8-multi-lang-v1_0), Apache-2.0, with the
  word lists of [misaki](https://github.com/hexgrad/misaki), Apache-2.0.
- Unknown words: the network of [g2p_en](https://github.com/Kyubyong/g2p), Apache-2.0, by Kyubyong Park and Jongseok Kim.

## Paradee, Chinese (Mandarin 023)

- Voice and pronunciation: [paradee-zh-8m-bilingual](https://huggingface.co/greenerdalii/paradee-zh-8m-bilingual),
  [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0), Copyright 2026 the Paradee-zh authors (green-dalii). Made
  from [Kokoro-82M-v1.1-zh](https://huggingface.co/hexgrad/Kokoro-82M-v1.1-zh), Apache-2.0, whose Chinese recordings
  were granted by LongMaoData.
- `paradee_g2p.bin` holds the word lists of [jieba](https://github.com/fxsjy/jieba), MIT, Copyright (c) 2013 Sun Junyi,
  and [pypinyin](https://github.com/mozillazg/python-pinyin), MIT, Copyright (c) 2016 mozillazg, 闲耘.
- `src-tauri/crates/lingua-local/src/speech/sounds/chinese.rs` and `chinese_words.rs` follow the makers' own program for
  this file and the tone rules of [misaki](https://github.com/hexgrad/misaki) and
  [PaddleSpeech](https://github.com/PaddlePaddle/PaddleSpeech), all Apache-2.0. They are rewritten and shortened.

## Piper, German (Thorsten, Kerstin)

- Thorsten: [piper-voices](https://huggingface.co/rhasspy/piper-voices/blob/97f2183611472245675bc257b5849a85ad0e853e/de/de_DE/thorsten/medium/MODEL_CARD),
  [CC0](https://creativecommons.org/publicdomain/zero/1.0/), recorded for
  [Thorsten-Voice](https://github.com/thorstenMueller/Thorsten-Voice).
- Kerstin: [piper-voices](https://huggingface.co/rhasspy/piper-voices/blob/97f2183611472245675bc257b5849a85ad0e853e/de/de_DE/kerstin/medium/MODEL_CARD),
  CC0. Trained from a voice that was made with the recordings of Hi-Fi TTS, <https://www.openslr.org/109>, CC BY 4.0.
- Pronunciation: word list of [gruut-lang-de](https://pypi.org/project/gruut-lang-de/2.0.1/), MIT, Copyright (c) 2020
  Michael Hansen, see `gruut.txt`. It is a part of the program.

## Piper, French (Siwis, Pierre)

- Siwis: [piper-voices](https://huggingface.co/rhasspy/piper-voices/blob/97f2183611472245675bc257b5849a85ad0e853e/fr/fr_FR/siwis/medium/MODEL_CARD),
  [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Recordings: "The SIWIS French Speech Synthesis Database",
  <https://datashare.ed.ac.uk/handle/10283/2353>, CC BY 4.0.
- Pierre: [piper-voices](https://huggingface.co/rhasspy/piper-voices/blob/97f2183611472245675bc257b5849a85ad0e853e/fr/fr_FR/upmc/medium/MODEL_CARD),
  [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). Recordings: UPMC Pierre,
  <https://github.com/marytts/upmc-pierre-data>, CC BY-SA 4.0. LINGUA does not change the file.
- Both were trained from a voice that was made with the recordings of Hi-Fi TTS, <https://www.openslr.org/109>,
  CC BY 4.0.
- Pronunciation: word list of [gruut-lang-fr](https://pypi.org/project/gruut-lang-fr/2.0.2/), MIT, Copyright (c) 2020
  Michael Hansen, see `gruut.txt`. It is a part of the program.

## Piper, Spanish (DaveFX, Sharvard)

- DaveFX: [piper-voices](https://huggingface.co/rhasspy/piper-voices/blob/97f2183611472245675bc257b5849a85ad0e853e/es/es_ES/davefx/medium/MODEL_CARD),
  CC0.
- Sharvard: [piper-voices](https://huggingface.co/rhasspy/piper-voices/blob/97f2183611472245675bc257b5849a85ad0e853e/es/es_ES/sharvard/medium/MODEL_CARD),
  [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/). Recordings: "Sharvard Corpus", University of Edinburgh,
  <https://datashare.ed.ac.uk/handle/10283/574>, CC BY 3.0. Trained from a voice that was made with the recordings of
  Hi-Fi TTS, <https://www.openslr.org/109>, CC BY 4.0.
