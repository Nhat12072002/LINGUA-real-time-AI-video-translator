# Files that are built into the program

| File | Origin | Licence | SHA-256 |
| --- | --- | --- | --- |
| `silero_vad.onnx` | Voice detector [Silero VAD](https://github.com/snakers4/silero-vad), version 4, 16 kHz only, as exported by sherpa-onnx: <https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/silero_vad.onnx> | MIT, Copyright (c) 2020-present Silero Team | `9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6` |
| `german.txt.gz` | 279,635 German words with their sounds, from [gruut-lang-de](https://pypi.org/project/gruut-lang-de/2.0.1/) 2.0.1 | MIT, Copyright (c) 2020 Michael Hansen | `5e1433b5f043adeb496288066668c417ee6dbf3611811afd99b2b7219bfaf378` |
| `french.txt.gz` | 83,018 French words with their sounds, from [gruut-lang-fr](https://pypi.org/project/gruut-lang-fr/2.0.2/) 2.0.2 | MIT, Copyright (c) 2020 Michael Hansen | `1869642ced174cd112c189b0c1ea1934a98e33c7a127997b8959e5937df9f1f3` |

`test-speech.wav` is only used by the tests. It was generated for LINGUA with Supertonic 3 (voice M1, 16 kHz, 16 bit)
and is not a recording of a person.

The word lists are the table `word_phonemes` of `espeak/lexicon.db` in these packages: the first pronunciation of every
word, one word in a line, sorted, as a gzip file. Words with a hyphen, a space or a digit are left out, because LINGUA
reads their parts. From the French sounds, the marks and the final z that are only heard before a vowel are left out,
because LINGUA adds these itself.
