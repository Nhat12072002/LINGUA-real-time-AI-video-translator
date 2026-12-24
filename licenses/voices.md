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
