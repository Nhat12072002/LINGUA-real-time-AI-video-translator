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
