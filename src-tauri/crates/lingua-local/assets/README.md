# Files that are built into the program

| File | Origin | Licence | SHA-256 |
| --- | --- | --- | --- |
| `silero_vad.onnx` | Voice detector [Silero VAD](https://github.com/snakers4/silero-vad), version 4, 16 kHz only, as exported by sherpa-onnx: <https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/silero_vad.onnx> | MIT, Copyright (c) 2020-present Silero Team | `9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6` |
| `ced_tiny.onnx` | [CED-Tiny](https://huggingface.co/mispeech/ced-tiny) by Xiaomi, which names the sounds in a recording, with weights of 8 bits as exported by sherpa-onnx: `model.int8.onnx` at <https://huggingface.co/k2-fsa/sherpa-onnx-ced-tiny-audio-tagging-2024-04-19> | [Apache-2.0](../../../../licenses/CED.txt) | `73aa22e783115f6a4ae169b36089907e07d0fd44795595eddea9c1bfc74cc945` |
| `nemotron-encoder.onnx` | The encoder of [Nemotron 3.5 ASR Streaming 0.6B](https://huggingface.co/nvidia/nemotron-3.5-asr-streaming-0.6b) by NVIDIA, changed for LINGUA with [`scripts/models/nemotron_encoder.py`](../../../../scripts/models/README.md). It works only together with the installed model, whose weights it uses. | [OpenMDW-1.1](../../../../licenses/OpenMDW-1.1.txt) | `55374ce823500a2d579b722ed382f6d04060ffca41b8ebb48f3c41d418b0cb77` |
| `supertonic_estimator.onnx` | The vector estimator of [Supertonic 3](https://huggingface.co/Supertone/supertonic-3), changed for LINGUA with [`scripts/models/supertonic_estimator.py`](../../../../scripts/models/README.md). It works only together with the installed model, whose weights it uses. | [BigScience Open RAIL-M](../../../../licenses/README.md), Copyright (c) 2026 Supertone Inc. | `7348c10acc12c0db19d74562fe57c74d97729cde631f5cf800df65f619e95435` |
| `german.txt.gz` | 279,635 German words with their sounds, from [gruut-lang-de](https://pypi.org/project/gruut-lang-de/2.0.1/) 2.0.1 | MIT, Copyright (c) 2020 Michael Hansen | `5e1433b5f043adeb496288066668c417ee6dbf3611811afd99b2b7219bfaf378` |
| `french.txt.gz` | 83,018 French words with their sounds, from [gruut-lang-fr](https://pypi.org/project/gruut-lang-fr/2.0.2/) 2.0.2 | MIT, Copyright (c) 2020 Michael Hansen | `1869642ced174cd112c189b0c1ea1934a98e33c7a127997b8959e5937df9f1f3` |

`test-speech.wav` is only used by the tests. It was generated for LINGUA with Supertonic 3 (voice M1, 16 kHz, 16 bit)
and is not a recording of a person.

The word lists are the table `word_phonemes` of `espeak/lexicon.db` in these packages: the first pronunciation of every
word, one word in a line, sorted, as a gzip file. Words with a hyphen, a space or a digit are left out, because LINGUA
reads their parts. From the French sounds, the marks and the final z that are only heard before a vowel are left out,
because LINGUA adds these itself.
