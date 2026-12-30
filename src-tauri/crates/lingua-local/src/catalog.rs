//! The models that LINGUA can download. Every file is pinned to one revision, size and hash.

mod quick;

use crate::recognition::RecognitionModel;
use lingua_types::{LocalModel, LocalModelKind};
use std::sync::LazyLock;

/// One file of a model.
#[derive(Debug, Clone, Copy)]
pub struct ModelFile {
    /// Place inside the model folder, with `/` between folders.
    pub path: &'static str,
    pub url: &'static str,
    pub size: u64,
    /// SHA-256 in lower-case hexadecimal digits.
    pub sha256: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct CatalogEntry {
    pub id: &'static str,
    pub kind: LocalModelKind,
    pub name: &'static str,
    pub description: &'static str,
    /// LINGUA language codes. Empty means any language.
    pub languages: &'static [&'static str],
    pub license: &'static str,
    pub license_url: &'static str,
    /// Page of the people who made the model.
    pub source_url: &'static str,
    pub speed: u8,
    pub quality: u8,
    pub recommended: bool,
    pub revision: &'static str,
    pub files: &'static [ModelFile],
}

impl CatalogEntry {
    pub fn download_bytes(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }

    pub fn describe(&self, installed: bool) -> LocalModel {
        LocalModel {
            id: self.id.into(),
            kind: self.kind,
            name: self.name.into(),
            description: self.description.into(),
            languages: self.languages.iter().map(|l| (*l).into()).collect(),
            detects_language: RecognitionModel::from_id(self.id).is_some_and(|m| m.capabilities().language_detection),
            download_bytes: self.download_bytes(),
            license: self.license.into(),
            license_url: Some(self.license_url.into()),
            source_url: self.source_url.into(),
            speed: self.speed,
            quality: self.quality,
            recommended: self.recommended,
            installed,
        }
    }
}

const APACHE_2: &str = "https://www.apache.org/licenses/LICENSE-2.0";
const CC0: &str = "https://creativecommons.org/publicdomain/zero/1.0/";
const CC_BY_4: &str = "https://creativecommons.org/licenses/by/4.0/";

/// Files of one HuggingFace repository. `$folder` is empty or ends with a slash.
macro_rules! hugging_face {
    ($repository:literal, $revision:literal, $folder:literal, [$(($path:literal, $size:literal, $sha256:literal)),* $(,)?]) => {
        &[$(ModelFile {
            path: $path,
            url: concat!("https://huggingface.co/", $repository, "/resolve/", $revision, "/", $folder, $path),
            size: $size,
            sha256: $sha256,
        }),*]
    };
}

pub static CATALOG: LazyLock<Vec<CatalogEntry>> = LazyLock::new(|| [MODELS, quick::PACKS].concat());

pub fn find(id: &str) -> Option<&'static CatalogEntry> {
    CATALOG.iter().find(|entry| entry.id == id)
}

const MODELS: &[CatalogEntry] = &[
    CatalogEntry {
        id: "cohere-transcribe-2-nano",
        kind: LocalModelKind::Recognition,
        name: "Cohere Transcribe 2 Nano",
        description: "Recognises speech in 14 languages, Vietnamese included. The best choice for most people: \
                      accurate, and several times faster than the speaker even on a laptop.",
        languages: &[
            "ar", "de", "el", "en", "es", "fr", "it", "ja", "ko", "nl", "pl", "pt", "vi", "zh-Hans", "zh-Hant",
        ],
        license: "Apache-2.0",
        license_url: APACHE_2,
        source_url: "https://huggingface.co/CohereLabs/cohere-transcribe-2.0-nano",
        speed: 5,
        quality: 5,
        recommended: true,
        revision: "e8087fbfca7657daa7b26e19b91f4c4ce4f366ac",
        files: hugging_face!(
            "csukuangfj/sherpa-onnx-cohere-transcribe-2.0-nano-int8",
            "e8087fbfca7657daa7b26e19b91f4c4ce4f366ac",
            "",
            [
                (
                    "cohere-encoder.int8.onnx",
                    754_558_826,
                    "7625f9d004119645e2060e4838ac89eeece62b7908d69b210a4d33af56723104"
                ),
                (
                    "cohere-decoder.int8.onnx",
                    199_935_724,
                    "2cf352c3c11f894d5bee528a5adbaa66751dd541655996085e3fb0d7a52ed706"
                ),
                ("tokens.txt", 207_432, "21ab6cd6f8e45f78021764f2e904e66434ff3a82508463a7f0a218eada320899"),
            ]
        ),
    },
    CatalogEntry {
        id: "qwen3-asr-0.6b",
        kind: LocalModelKind::Recognition,
        name: "Qwen3-ASR 0.6B",
        description: "Recognises speech in 30 languages, among them Thai, Hindi, Indonesian, Malay and Cantonese. \
                      Keeps up with the speaker on a laptop, but subtitles appear later than with the smaller models.",
        languages: &[
            "zh-Hans", "zh-Hant", "en", "yue", "ar", "de", "fr", "es", "pt", "id", "it", "ko", "ru", "th", "vi", "ja",
            "tr", "hi", "ms", "nl", "sv", "da", "fi", "pl", "cs", "tl", "fa", "el", "hu", "ro",
        ],
        license: "Apache-2.0",
        license_url: APACHE_2,
        source_url: "https://huggingface.co/Qwen/Qwen3-ASR-0.6B",
        speed: 3,
        quality: 4,
        recommended: false,
        revision: "68818b2313fe77bd06f6a7c5068ff3ef59d02b8a",
        files: hugging_face!(
            "csukuangfj2/sherpa-onnx-qwen3-asr-0.6B-int8-2026-03-25",
            "68818b2313fe77bd06f6a7c5068ff3ef59d02b8a",
            "",
            [
                ("decoder.int8.onnx", 755_914_231, "4f6885be5959ae26af3089d38ee7972c5fafbeeb1cf8d5e76eab6d8b61ca5771"),
                ("encoder.int8.onnx", 182_491_662, "60748d3e6744a57c9c91e1b17424a6c2990567e8adceb0783940c03ed98fa9d9"),
                ("conv_frontend.onnx", 44_148_281, "d22dc4423e0940e49884e903d2ea2f7e5567c14fc1aed97e4e26d6b8f208ef9e"),
                ("tokenizer/vocab.json", 2_776_833, "ca10d7e9fb3ed18575dd1e277a2579c16d108e32f27439684afa0e10b1440910"),
                (
                    "tokenizer/tokenizer_config.json",
                    12_487,
                    "4942d005604266809309cabc9f4e9cb89ce855d59b14681fdc0e1cc62ea26c4c"
                ),
                ("tokenizer/merges.txt", 1_671_853, "8831e4f1a044471340f7c0a83d7bd71306a5b867e95fd870f74d0c5308a904d5"),
            ]
        ),
    },
    CatalogEntry {
        id: "parakeet-tdt-0.6b-v3",
        kind: LocalModelKind::Recognition,
        name: "Parakeet TDT 0.6B v3",
        description: "Recognises speech in 24 European languages and knows the time of every word. Very fast on a \
                      laptop. Does not know Vietnamese, Chinese, Japanese or Korean.",
        languages: &[
            "en", "es", "fr", "de", "bg", "hr", "cs", "da", "nl", "et", "fi", "el", "hu", "it", "lv", "lt", "pl", "pt",
            "ro", "sk", "sl", "sv", "ru", "uk",
        ],
        license: "CC-BY-4.0",
        license_url: CC_BY_4,
        source_url: "https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3",
        speed: 5,
        quality: 4,
        recommended: false,
        revision: "47ae16ffe8296c615b38407145d645adf5f9e8c0",
        files: hugging_face!(
            "csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8",
            "47ae16ffe8296c615b38407145d645adf5f9e8c0",
            "",
            [
                ("encoder.int8.onnx", 653_312_901, "269c3819b33395c9a85b68afa6378d76cb52ccb2f38cb9e657285c23e0a1ebe8"),
                ("decoder.int8.onnx", 11_845_274, "0222a86147299d4dee90edf95b6d13827edb42ad8b7c9cf0b2582f030937c0b5"),
                ("joiner.int8.onnx", 6_355_277, "cbd02f3696e9944970111fb439d9c3fd365a80374565f13f2b9c7007d253fc98"),
                ("tokens.txt", 93_939, "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d"),
            ]
        ),
    },
    CatalogEntry {
        id: "whisper-small",
        kind: LocalModelKind::Recognition,
        name: "Whisper small",
        description: "Recognises speech in 47 languages and detects the language by itself. For languages that the \
                      other models do not know. Slow on a laptop, and weak in Vietnamese.",
        languages: &[
            "en", "zh-Hans", "zh-Hant", "de", "es", "ru", "ko", "fr", "ja", "pt", "tr", "pl", "nl", "ar", "sv", "it",
            "id", "hi", "fi", "vi", "he", "uk", "el", "ms", "cs", "ro", "da", "hu", "ta", "no", "th", "ur", "hr", "bg",
            "lt", "sk", "te", "fa", "lv", "bn", "sr", "sl", "et", "km", "lo", "my", "tl",
        ],
        license: "MIT",
        license_url: "https://github.com/openai/whisper/blob/main/LICENSE",
        source_url: "https://huggingface.co/openai/whisper-small",
        speed: 2,
        quality: 3,
        recommended: false,
        revision: "8f3c18b358db4d1f2fc1eae49d75cd20989e4309",
        files: hugging_face!(
            "csukuangfj/sherpa-onnx-whisper-small",
            "8f3c18b358db4d1f2fc1eae49d75cd20989e4309",
            "",
            [
                (
                    "small-encoder.int8.onnx",
                    112_442_483,
                    "4cbe7b22fa9026b843b60a68640c747de05bafb1a11b57edc0e66c232d9f33a9"
                ),
                (
                    "small-decoder.int8.onnx",
                    262_226_114,
                    "acad50b5c782696e91b55914cc5ab4f756f1532f76e22aa6fc615f39fb69a8ee"
                ),
                ("small-tokens.txt", 816_730, "b34b360dbb493e781e479794586d661700670d65564001f23024971d1f2fa126"),
            ]
        ),
    },
    CatalogEntry {
        id: "nemotron-streaming-0.6b",
        kind: LocalModelKind::InstantText,
        name: "Nemotron 3.5 Streaming",
        description: "Writes words down while they are spoken, and the quick translation follows them. The finished \
                      line still comes from the more careful model. For computers with 16 GB of memory or more. Made \
                      by NVIDIA.",
        languages: &[
            "en", "es", "zh-Hans", "hi", "ar", "fr", "de", "ja", "ru", "pt", "ko", "it", "nl", "pl", "tr", "uk", "ro",
            "cs", "hu", "sv", "da", "fi", "sk", "hr", "bg", "vi", "et", "no",
        ],
        license: "OpenMDW-1.1",
        license_url: "https://openmdw.ai/license/1-1/",
        source_url: "https://huggingface.co/nvidia/nemotron-3.5-asr-streaming-0.6b",
        speed: 5,
        quality: 3,
        recommended: false,
        revision: "424ce58898995b713f84341f2e1492f9207a26aa",
        files: hugging_face!(
            "csukuangfj2/sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-320ms-int8-2026-06-11",
            "424ce58898995b713f84341f2e1492f9207a26aa",
            "",
            [
                ("encoder.int8.onnx", 657_601_518, "f79c3fcc149f268b54b7d5754bdc2ba5c47c16b1fc70d15728a56f6efbf60ca5"),
                ("decoder.int8.onnx", 14_978_075, "19f9c98fc6d0a2c33a65a43b36fdb2e914c26c0aa9764be3aebc502a1e982fb0"),
                ("joiner.int8.onnx", 9_504_438, "4101c7c679a0bc30483794b27a059e34e79232aa2068d78d51231a22c8b0d7ce"),
                ("tokens.txt", 131_440, "729cc103155bafa785f9cd45746cd41cabe97eab7182fc04d594129587958f8a"),
            ]
        ),
    },
    CatalogEntry {
        id: "hy-mt3-1.8b",
        kind: LocalModelKind::Translation,
        name: "Hy-MT3 1.8B",
        description: "Translates between all languages of LINGUA and takes the conversation into account. A subtitle \
                      line takes one to two seconds on a laptop.",
        languages: &[
            "vi", "en", "zh-Hans", "zh-Hant", "ja", "ko", "th", "fr", "de", "es", "pt", "it", "ru", "ar", "hi", "id",
            "ms", "nl", "pl", "tr", "uk", "cs", "sv", "da", "fi", "no", "el", "hu", "ro", "bg", "sk", "hr", "sr", "lt",
            "lv", "et", "sl", "he", "fa", "ur", "bn", "ta", "te", "tl", "km", "lo", "my", "yue",
        ],
        license: "Apache-2.0",
        license_url: "https://huggingface.co/tencent/Hy-MT3-1.8B/blob/main/LICENSE.txt",
        source_url: "https://huggingface.co/tencent/Hy-MT3-1.8B",
        speed: 3,
        quality: 4,
        recommended: true,
        revision: "e8a4aa5bf32d07302f624e46dfa04ead6474a7ba",
        files: hugging_face!(
            "skywood/realtrans-hy-mt3-1.8b-onnx-cpu",
            "e8a4aa5bf32d07302f624e46dfa04ead6474a7ba",
            "int4/",
            [
                ("model.onnx", 356_916, "bfb3cea34c9d6b07bfc1cfb2e4ba00f7b165784c4be81438b5ce6ad9a88784e8"),
                ("model.onnx.data", 1_254_119_936, "cb51aa6ca17315fb0ab9a3ed1c41f79d9e2ec8207d6eb22d40505eb831a3c321"),
                ("tokenizer.json", 9_527_287, "b475bbef1b0b2fd57dcb865332b546475bd1ede2deb3bb91bafd0c047a8a530a"),
            ]
        ),
    },
    CatalogEntry {
        id: "supertonic-3",
        kind: LocalModelKind::Voice,
        name: "Supertonic 3",
        description: "Ten natural voices and ten mixtures of them. All speak 31 languages, Vietnamese included. \
                      Fast enough for a laptop. Does not speak Chinese, Thai or Malay.",
        languages: &[
            "en", "ko", "ja", "ar", "bg", "cs", "da", "de", "el", "es", "et", "fi", "fr", "hi", "hr", "hu", "id", "it",
            "lt", "lv", "nl", "pl", "pt", "ro", "ru", "sk", "sl", "sv", "tr", "uk", "vi",
        ],
        license: "OpenRAIL-M",
        license_url: "https://huggingface.co/Supertone/supertonic-3/blob/main/LICENSE",
        source_url: "https://huggingface.co/Supertone/supertonic-3",
        speed: 3,
        quality: 4,
        recommended: true,
        revision: "cca5a0e6c96e1d2c720986bf7e75fcc81dee3ae4",
        files: hugging_face!(
            "csukuangfj2/sherpa-onnx-supertonic-3-tts-int8-2026-05-11",
            "cca5a0e6c96e1d2c720986bf7e75fcc81dee3ae4",
            "",
            [
                (
                    "duration_predictor.int8.onnx",
                    3_700_147,
                    "c3eb91414d5ff8a7a239b7fe9e34e7e2bf8a8140d8375ffb14718b1c639325db"
                ),
                (
                    "text_encoder.int8.onnx",
                    36_416_150,
                    "c7befd5ea8c3119769e8a6c1486c4edc6a3bc8365c67621c881bbb774b9902ff"
                ),
                (
                    "vector_estimator.int8.onnx",
                    78_400_833,
                    "20cd86fa5c6effedfda0e7cffe5b0569ca401c440a0c3a1d72bf39286c0db3fd"
                ),
                ("vocoder.int8.onnx", 25_991_073, "e923d60f53f95eb1ce235f1dc33ec56d9c057823c96fa6f8acf98f32b0da6152"),
                ("unicode_indexer.bin", 262_144, "8402ca48e5189a8950138580b0fff64db6f072f24ac07cd54ba8b2fbb9883b30"),
                ("voice.bin", 517_168, "67d5209b0ee8ce6c74105ffbe12fe6a7628aea3b4ba2fcb308a4a67938a93ce8"),
                ("tts.json", 8_253, "42078d3aef1cd43ab43021f3c54f47d2d75ceb4e75f627f118890128b06a0d09"),
            ]
        ),
    },
    CatalogEntry {
        id: "piper-vi-vais1000",
        kind: LocalModelKind::Voice,
        name: "Piper Vietnamese",
        description: "One female voice with a northern accent that speaks only Vietnamese. Small and quick, \
                      but it sounds plainer than Supertonic.",
        languages: &["vi"],
        license: "CC-BY-4.0",
        license_url: CC_BY_4,
        source_url: "https://huggingface.co/rhasspy/piper-voices/blob/97f2183611472245675bc257b5849a85ad0e853e/vi/vi_VN/vais1000/medium/MODEL_CARD",
        speed: 5,
        quality: 3,
        recommended: false,
        revision: "97f2183611472245675bc257b5849a85ad0e853e",
        files: &[
            ModelFile {
                path: "vi_VN-vais1000-medium.onnx",
                url: "https://huggingface.co/rhasspy/piper-voices/resolve/97f2183611472245675bc257b5849a85ad0e853e/vi/vi_VN/vais1000/medium/vi_VN-vais1000-medium.onnx",
                size: 63_221_984,
                sha256: "0567643f67b8329a46b3f0b549befc58e1e7e21ef558677768068d23a41d8471",
            },
            ModelFile {
                path: "vi_VN-vais1000-medium.onnx.json",
                url: "https://huggingface.co/rhasspy/piper-voices/resolve/97f2183611472245675bc257b5849a85ad0e853e/vi/vi_VN/vais1000/medium/vi_VN-vais1000-medium.onnx.json",
                size: 6_197,
                sha256: "19240ab1eb13e5eb9c7dd00f9d1de5db08ff88d591c5008cbd24f1a25f51e13a",
            },
            ModelFile {
                path: "lexicon-vi.txt",
                url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/lexicon-vi.txt",
                size: 403_469,
                sha256: "c9ba2697952d3bc68d3edb4faa83e6ba93d1d7ec799ee18db1c7b89d4163cddb",
            },
        ],
    },
    CatalogEntry {
        id: "paradee-en",
        kind: LocalModelKind::Voice,
        name: "Paradee English",
        description: "Four English voices, American and British, that start to speak after about a tenth of a \
                      second. Very small copies of the Kokoro voices, so they sound a little plainer than Supertonic.",
        languages: &["en"],
        license: "Apache-2.0",
        license_url: APACHE_2,
        source_url: "https://huggingface.co/sahilmahendrakar/Paradee-8M-v1.3",
        speed: 5,
        quality: 4,
        recommended: false,
        // The voices, the word lists, and the network for unknown words.
        revision: "b569f5efb789af5ba643a44af348427242ceb784 57adb37fc0e8d4bd430cfc1b8f8c2294945b9af2 \
                   c6439c274c42b9724a7fee1dc07ca6a4c68a0538",
        files: &[
            ModelFile {
                path: "paradee_int8.onnx",
                url: "https://huggingface.co/sahilmahendrakar/Paradee-8M-v1.3/resolve/b569f5efb789af5ba643a44af348427242ceb784/onnx/paradee_int8.onnx",
                size: 8_462_503,
                sha256: "f68ed87562d040693dd0dd34e99c11b35ca24294e2149b840503bd1f25a2199f",
            },
            ModelFile {
                path: "config.json",
                url: "https://huggingface.co/sahilmahendrakar/Paradee-8M-v1.3/resolve/b569f5efb789af5ba643a44af348427242ceb784/config.json",
                size: 2_103,
                sha256: "021428dbdf35d2cc1d25f66e012ca2fef0439326eb3d60bea79955e223fdd713",
            },
            ModelFile {
                path: "lexicon-us-en.txt",
                url: "https://huggingface.co/csukuangfj/kokoro-int8-multi-lang-v1_0/resolve/57adb37fc0e8d4bd430cfc1b8f8c2294945b9af2/lexicon-us-en.txt",
                size: 5_956_885,
                sha256: "7daaab53a181be9885b853a8582bf1838186317e5dadacbcef9c426d6fa0da14",
            },
            ModelFile {
                path: "lexicon-gb-en.txt",
                url: "https://huggingface.co/csukuangfj/kokoro-int8-multi-lang-v1_0/resolve/57adb37fc0e8d4bd430cfc1b8f8c2294945b9af2/lexicon-gb-en.txt",
                size: 6_366_635,
                sha256: "c4cbb37316f62210dff52718a7afcaae24f50c032cc75ab47ae67b831d1049e7",
            },
            ModelFile {
                path: "checkpoint20.npz",
                url: "https://raw.githubusercontent.com/Kyubyong/g2p/c6439c274c42b9724a7fee1dc07ca6a4c68a0538/g2p_en/checkpoint20.npz",
                size: 3_342_298,
                sha256: "b8af35e4596d8dd5836dfd3fe9b2ba4f97b9c311efe8879544cbcfcbd566d8c6",
            },
        ],
    },
    CatalogEntry {
        id: "paradee-zh",
        kind: LocalModelKind::Voice,
        name: "Paradee Chinese",
        description: "One female voice that speaks Mandarin, from simplified and traditional letters. Small, and it \
                      starts to speak after about a tenth of a second.",
        languages: &["zh-Hans", "zh-Hant"],
        license: "Apache-2.0",
        license_url: APACHE_2,
        source_url: "https://huggingface.co/greenerdalii/paradee-zh-8m-bilingual",
        speed: 5,
        quality: 4,
        recommended: false,
        revision: "83924123dce1ec45a890738c9e907a6bc136014a",
        files: hugging_face!(
            "greenerdalii/paradee-zh-8m-bilingual",
            "83924123dce1ec45a890738c9e907a6bc136014a",
            "",
            [
                ("paradee_int8.onnx", 8_462_409, "1edd554dd60a1fd0f352efb56e0582bac007bf9e93d74405792336ad2013c9a3"),
                ("config.json", 2_502, "dc33abe55ee6e7a9ed558c9b99fb96619025d9e2827f691d0f748d883b88840f"),
                ("paradee_g2p.bin", 7_828_252, "e2115cd9f92149713872f6b0f25760e4dc0c8e1e912817fef2661bfdc1601246"),
            ]
        ),
    },
    CatalogEntry {
        id: "piper-de-thorsten",
        kind: LocalModelKind::Voice,
        name: "Piper German, Thorsten",
        description: "One male voice that speaks only German. Small and quick, but it sounds plainer than Supertonic.",
        languages: &["de"],
        license: "CC0-1.0",
        license_url: CC0,
        source_url: "https://huggingface.co/rhasspy/piper-voices/blob/97f2183611472245675bc257b5849a85ad0e853e/de/de_DE/thorsten/medium/MODEL_CARD",
        speed: 5,
        quality: 3,
        recommended: false,
        revision: "97f2183611472245675bc257b5849a85ad0e853e",
        files: hugging_face!(
            "rhasspy/piper-voices",
            "97f2183611472245675bc257b5849a85ad0e853e",
            "de/de_DE/thorsten/medium/",
            [
                (
                    "de_DE-thorsten-medium.onnx",
                    63_221_984,
                    "fd270eb3d1ebf91d763f8a0f949b1b1bebdfefaea18c3aaf8577dd34536e064f"
                ),
                (
                    "de_DE-thorsten-medium.onnx.json",
                    6_455,
                    "e5bb7410dcbbcc0be6f4544f6bc66612b315ab5cb3099ec44bb46d860bc7cca9"
                ),
            ]
        ),
    },
    CatalogEntry {
        id: "piper-de-kerstin",
        kind: LocalModelKind::Voice,
        name: "Piper German, Kerstin",
        description: "One female voice that speaks only German. Small and quick, but it sounds plainer than Supertonic.",
        languages: &["de"],
        license: "CC0-1.0",
        license_url: CC0,
        source_url: "https://huggingface.co/rhasspy/piper-voices/blob/97f2183611472245675bc257b5849a85ad0e853e/de/de_DE/kerstin/medium/MODEL_CARD",
        speed: 5,
        quality: 3,
        recommended: false,
        revision: "97f2183611472245675bc257b5849a85ad0e853e",
        files: hugging_face!(
            "rhasspy/piper-voices",
            "97f2183611472245675bc257b5849a85ad0e853e",
            "de/de_DE/kerstin/medium/",
            [
                (
                    "de_DE-kerstin-medium.onnx",
                    63_221_984,
                    "c56d70475fb99248a20e60dafbcd107475e60d7e01deec18ba65201d288d015d"
                ),
                (
                    "de_DE-kerstin-medium.onnx.json",
                    6_390,
                    "cf620f4fa16400f7e49d16b08fda3979d50f12d245870c0657e3b2e7ebf05081"
                ),
            ]
        ),
    },
    CatalogEntry {
        id: "piper-fr-siwis",
        kind: LocalModelKind::Voice,
        name: "Piper French, Siwis",
        description: "One female voice that speaks only French. Small and quick, but it sounds plainer than Supertonic.",
        languages: &["fr"],
        license: "CC-BY-4.0",
        license_url: CC_BY_4,
        source_url: "https://huggingface.co/rhasspy/piper-voices/blob/97f2183611472245675bc257b5849a85ad0e853e/fr/fr_FR/siwis/medium/MODEL_CARD",
        speed: 5,
        quality: 3,
        recommended: false,
        revision: "97f2183611472245675bc257b5849a85ad0e853e",
        files: hugging_face!(
            "rhasspy/piper-voices",
            "97f2183611472245675bc257b5849a85ad0e853e",
            "fr/fr_FR/siwis/medium/",
            [
                (
                    "fr_FR-siwis-medium.onnx",
                    63_221_984,
                    "b1d946fd68d0347155fa59bce0a018924abbef3c1561181db45ca463d83963ef"
                ),
                (
                    "fr_FR-siwis-medium.onnx.json",
                    6_369,
                    "3b3efdbcdcae930c40d8255527170ec5c87bf05e510b67f53d75fd028df40f43"
                ),
            ]
        ),
    },
    CatalogEntry {
        id: "piper-fr-upmc",
        kind: LocalModelKind::Voice,
        name: "Piper French, Pierre",
        description: "One male voice that speaks only French. Small and quick, but it sounds plainer than Supertonic.",
        languages: &["fr"],
        license: "CC-BY-SA-4.0",
        license_url: "https://creativecommons.org/licenses/by-sa/4.0/",
        source_url: "https://huggingface.co/rhasspy/piper-voices/blob/97f2183611472245675bc257b5849a85ad0e853e/fr/fr_FR/upmc/medium/MODEL_CARD",
        speed: 5,
        quality: 3,
        recommended: false,
        revision: "97f2183611472245675bc257b5849a85ad0e853e",
        files: hugging_face!(
            "rhasspy/piper-voices",
            "97f2183611472245675bc257b5849a85ad0e853e",
            "fr/fr_FR/upmc/medium/",
            [
                (
                    "fr_FR-upmc-medium.onnx",
                    76_753_841,
                    "5fb1f33170653efe62f5d209d7c89743c5402e24e6010cb0b66cd39ec836e315"
                ),
                (
                    "fr_FR-upmc-medium.onnx.json",
                    6_307,
                    "ee6df9a4ee72b042c0f8dc666bf3045c8a0c126c71b7bc5e45d2c61bcbdf8954"
                ),
            ]
        ),
    },
    CatalogEntry {
        id: "piper-es-davefx",
        kind: LocalModelKind::Voice,
        name: "Piper Spanish, DaveFX",
        description: "One male voice from Spain that speaks only Spanish. Small and quick, but it sounds plainer than Supertonic.",
        languages: &["es"],
        license: "CC0-1.0",
        license_url: CC0,
        source_url: "https://huggingface.co/rhasspy/piper-voices/blob/97f2183611472245675bc257b5849a85ad0e853e/es/es_ES/davefx/medium/MODEL_CARD",
        speed: 5,
        quality: 3,
        recommended: false,
        revision: "97f2183611472245675bc257b5849a85ad0e853e",
        files: hugging_face!(
            "rhasspy/piper-voices",
            "97f2183611472245675bc257b5849a85ad0e853e",
            "es/es_ES/davefx/medium/",
            [
                (
                    "es_ES-davefx-medium.onnx",
                    63_221_984,
                    "d2c9224e122321aac3c33343957fff4d0f465226cb74c66b0f520ca3f8c0dd07"
                ),
                (
                    "es_ES-davefx-medium.onnx.json",
                    6_175,
                    "7d82d069eccca0f87963bd23c33166fe1ef6d24a6b231543931bfe692397f256"
                ),
            ]
        ),
    },
    CatalogEntry {
        id: "piper-es-sharvard",
        kind: LocalModelKind::Voice,
        name: "Piper Spanish, Sharvard",
        description: "One female voice from Spain that speaks only Spanish. Small and quick, but it sounds plainer than Supertonic.",
        languages: &["es"],
        license: "CC-BY-3.0",
        license_url: "https://creativecommons.org/licenses/by/3.0/",
        source_url: "https://huggingface.co/rhasspy/piper-voices/blob/97f2183611472245675bc257b5849a85ad0e853e/es/es_ES/sharvard/medium/MODEL_CARD",
        speed: 5,
        quality: 3,
        recommended: false,
        revision: "97f2183611472245675bc257b5849a85ad0e853e",
        files: hugging_face!(
            "rhasspy/piper-voices",
            "97f2183611472245675bc257b5849a85ad0e853e",
            "es/es_ES/sharvard/medium/",
            [
                (
                    "es_ES-sharvard-medium.onnx",
                    76_753_841,
                    "234dc4cf0fdb53ccb76b9b2c4d7ef1330364762674c1b78c1b62d8608c528a54"
                ),
                (
                    "es_ES-sharvard-medium.onnx.json",
                    6_160,
                    "c3d92a576c2fb5ac5120c9feeb6dd09e6577a564e20c75b91981ee1ceb441a90"
                ),
            ]
        ),
    },
    CatalogEntry {
        id: "campplus",
        kind: LocalModelKind::SpeakerIdentification,
        name: "CAM++ voice prints",
        description: "Tells the people in a conversation apart by their voices, in any language. Small, and it takes \
                      no noticeable time.",
        languages: &[],
        license: "Apache-2.0",
        license_url: APACHE_2,
        source_url: "https://modelscope.cn/models/iic/speech_campplus_sv_zh_en_16k-common_advanced",
        speed: 5,
        quality: 4,
        recommended: true,
        // The release has no revision of its own, so this is the start of the hash.
        revision: "53cab20ba8f2eb2f",
        files: &[ModelFile {
            path: "3dspeaker_speech_campplus_sv_zh_en_16k-common_advanced.onnx",
            // "recongition" is misspelled in the real address.
            url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/3dspeaker_speech_campplus_sv_zh_en_16k-common_advanced.onnx",
            size: 28_281_165,
            sha256: "53cab20ba8f2eb2f6e2d89ecc18e88ef3222169b61b4419cbc13666744a4574b",
        }],
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use lingua_types::find_language;
    use std::collections::HashSet;

    #[test]
    fn ids_and_languages_are_known_and_unique() {
        let ids: HashSet<_> = CATALOG.iter().map(|e| e.id).collect();
        assert_eq!(ids.len(), CATALOG.len());
        for entry in CATALOG.iter() {
            let languages: HashSet<_> = entry.languages.iter().collect();
            assert_eq!(languages.len(), entry.languages.len(), "{}", entry.id);
            assert!(entry.languages.iter().all(|l| find_language(l).is_some_and(|k| k.code == *l)), "{}", entry.id);
            assert!((1..=5).contains(&entry.speed) && (1..=5).contains(&entry.quality));
        }
    }

    #[test]
    fn every_file_is_pinned_and_stays_inside_its_folder() {
        for entry in CATALOG.iter() {
            let paths: HashSet<_> = entry.files.iter().map(|f| f.path).collect();
            assert_eq!(paths.len(), entry.files.len());
            for file in entry.files {
                assert!(file.url.starts_with("https://") && file.size > 0, "{}", file.url);
                // A Mozilla pack has two trainings, one for each direction.
                let pinned = entry.revision.split_whitespace().any(|revision| file.url.contains(revision));
                assert!(pinned || file.url.contains("github.com"), "{}", file.url);
                assert!(file.sha256.len() == 64 && file.sha256.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
                assert!(file.path.split('/').all(|p| !p.is_empty() && p != ".." && !p.contains(['\\', ':'])));
                assert!(file.url.ends_with(file.path), "{}", file.url);
            }
        }
    }

    #[test]
    fn a_new_computer_gets_one_recommendation_for_each_job() {
        for kind in [
            LocalModelKind::Recognition,
            LocalModelKind::Translation,
            LocalModelKind::Voice,
            LocalModelKind::SpeakerIdentification,
        ] {
            assert_eq!(CATALOG.iter().filter(|e| e.kind == kind && e.recommended).count(), 1, "{kind:?}");
        }
    }

    #[test]
    fn a_model_says_whether_it_tells_the_language() {
        let detects = |id: &str| find(id).unwrap().describe(true).detects_language;
        assert!(detects("cohere-transcribe-2-nano") && detects("qwen3-asr-0.6b"));
        assert!(!detects("parakeet-tdt-0.6b-v3"), "it takes everything for a European language");
        assert!(!detects("supertonic-3"));
    }

    #[test]
    fn a_quick_pack_translates_in_both_directions() {
        let packs: Vec<_> = CATALOG.iter().filter(|e| e.kind == LocalModelKind::QuickTranslation).collect();
        assert_eq!(packs.len(), 15);
        for pack in packs {
            assert_eq!(pack.id.strip_prefix("quick-"), Some(pack.languages[0]));
            assert_eq!(pack.languages[1], "en");
            let count = |start: &str| pack.files.iter().filter(|f| f.path.starts_with(start)).count();
            assert_eq!((count("model."), count("lex.")), (2, 2), "{}", pack.id);
            // One vocabulary for both languages, or two.
            assert_eq!(count("vocab.") + count("srcvocab."), 2, "{}", pack.id);
            assert_eq!(count("srcvocab."), count("trgvocab."), "{}", pack.id);
        }
    }
}
