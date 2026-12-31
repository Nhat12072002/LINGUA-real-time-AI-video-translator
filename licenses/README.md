# Licences of the parts that others made

LINGUA contains two small models, changed parts of two larger ones, and libraries of others. This folder belongs to every copy of LINGUA, and the program is only complete with it.

| Part | Licence |
| --- | --- |
| Changed graph of Supertonic 3 | Open RAIL-M, see [below](#supertonic-3) |
| Changed encoder of Nemotron 3.5 ASR Streaming by NVIDIA | [OpenMDW-1.1](OpenMDW-1.1.txt). [`scripts/models`](../scripts/models/README.md) describes the changes |
| Silero VAD | [MIT](Silero-VAD.txt) |
| CED-Tiny by Xiaomi, which tells speech from other sounds | [Apache-2.0](CED.txt) |
| List of frequent words in 32 languages, `src-tauri/crates/lingua-engine/src/words.txt` | Counted in the sentences of the contributors of [Tatoeba](https://tatoeba.org), [CC BY 2.0 FR](https://creativecommons.org/licenses/by/2.0/fr/). It contains no sentence |
| German and French words with their sounds, `german.txt.gz` and `french.txt.gz` in `src-tauri/crates/lingua-local/assets` | From gruut-lang-de and gruut-lang-fr, [MIT](gruut.txt) |
| ONNX Runtime, `onnxruntime.dll` | [MIT](ONNX-Runtime.txt), and the [notices](ONNX-Runtime-ThirdPartyNotices.txt) of the libraries inside |
| sherpa-onnx, `sherpa-onnx-c-api.dll` | Apache-2.0, and the [licences](sherpa-onnx-libraries.txt) of the libraries inside |
| All libraries from Cargo and npm | `THIRD-PARTY.txt`, which `scripts/licenses.mjs` writes for every release |
| Rules for Chinese pronunciation, `chinese.rs` and `chinese_words.rs` in `src-tauri/crates/lingua-local/src/speech/sounds` | Follow programs under Apache-2.0, see [voices.md](voices.md) |
| Quick voices, which LINGUA downloads when the user asks for them | See [voices.md](voices.md) |

## Supertonic 3

Copyright (c) 2026 Supertone Inc. Published at <https://huggingface.co/Supertone/supertonic-3> under the BigScience Open RAIL-M License: [`supertonic-3-LICENSE.txt`](supertonic-3-LICENSE.txt).

**What LINGUA contains.** One file, `src-tauri/crates/lingua-local/assets/supertonic_estimator.onnx`. It is built into the program. The other files of the model, with all large weights, are downloaded from their publisher when the user installs the voices.

**This file was changed for LINGUA.** It is made from `vector_estimator.int8.onnx` of the int8 version of Supertonic 3 at <https://huggingface.co/csukuangfj2/sherpa-onnx-supertonic-3-tts-int8-2026-05-11>. The changes:

- Convolutions with a kernel of 1 became matrix products.
- The operations that apply the masks for text and sound were removed.
- The weights were taken out. The file names their places inside the installed `vector_estimator.int8.onnx` instead.

[`scripts/models/supertonic_estimator.py`](../scripts/models/supertonic_estimator.py) makes these changes, and the [description](../scripts/models/README.md) beside it gives the reasons. LINGUA also offers mixtures of the published voices. It calculates them on the computer of the user and does not change a file for them.

**What users have to accept.** The model and the changed file may not be used for the purposes in Attachment A of the licence. Paragraph 5 obliges everybody who uses or passes on LINGUA to respect them. Among other things it is forbidden to imitate a person without their consent, to spread generated speech without saying clearly that a machine made it, and to harm, deceive or discriminate against others. The text of the licence is what counts, not this summary.

**The rules for preparing text** in `src-tauri/crates/lingua-local/src/speech/supertonic/text.rs` follow the sample code of the makers, <https://github.com/supertone-inc/supertonic>, Copyright (c) 2025 Supertone Inc., MIT License: [`supertonic-code-LICENSE.txt`](supertonic-code-LICENSE.txt).

LINGUA is not connected with Supertone Inc. and not endorsed by it.
