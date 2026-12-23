# Changed models

LINGUA uses models as their makers publish them. A script in this folder describes every exception, so that everybody can check it and make it again.

## `nemotron_encoder.py`: instant text with less than half of the work

Nemotron 3.5 ASR Streaming listens in chunks of 320 ms. Its encoder does nearly all of the work, and the public export repeats much of it for every chunk. The script writes another graph for the same calculation:

- The export remembers the inputs of the attention and computes the keys and values of 56 old vectors again and again. The new graph remembers the keys and values themselves.
- The keys for the distance between two vectors never change, so they are constants.
- Query, key and value come from one matrix product instead of three.
- Every size is fixed. A third of the 3223 nodes is gone, most of them only computed shapes.
- The new graph contains no large weights. For each one it names the place inside the installed file. Nobody has to download the model twice, and the graph fits only this one file.

One chunk takes 76 ms instead of 198 ms (median, two threads, Ryzen 5 5600H). Of 351 words in Vietnamese recordings 55 were wrong instead of 57.

| | |
| --- | --- |
| Made from | `encoder.int8.onnx` in [csukuangfj2/sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-320ms-int8-2026-06-11](https://huggingface.co/csukuangfj2/sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-320ms-int8-2026-06-11/tree/424ce58898995b713f84341f2e1492f9207a26aa), revision `424ce58898995b713f84341f2e1492f9207a26aa`: 657,601,518 bytes, SHA-256 `f79c3fcc149f268b54b7d5754bdc2ba5c47c16b1fc70d15728a56f6efbf60ca5` |
| Result | `src-tauri/crates/lingua-local/assets/nemotron-encoder.onnx` |
| Licence | [OpenMDW-1.1](../../licenses/OpenMDW-1.1.txt), like the [model of NVIDIA](https://huggingface.co/nvidia/nemotron-3.5-asr-streaming-0.6b) itself |

Make it again when `catalog.rs` names another file. This needs Python 3.13 with `onnx` 1.24.0 and `numpy`. The first path is that of the file above, for example in the folder of the installed model:

```
python nemotron_encoder.py encoder.int8.onnx ../../src-tauri/crates/lingua-local/assets/nemotron-encoder.onnx
```

Afterwards change the checksum in `assets/README.md`. The tests with real models show whether the words are still right.
