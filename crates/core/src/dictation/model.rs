use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Parakeet,
    Qwen,
}
impl Family {
    pub const ALL: [Self; 2] = [Self::Parakeet, Self::Qwen];
    pub fn name(self) -> &'static str {
        match self {
            Self::Parakeet => "Parakeet",
            Self::Qwen => "Qwen",
        }
    }
    pub fn summary(self) -> String {
        match self {
            Self::Parakeet => tr!("Fast and memory-efficient"),
            Self::Qwen => tr!("More languages, but slower"),
        }
    }
    /// The one an engine starts with.
    pub fn first(self) -> Model {
        match self {
            Self::Parakeet => Model::Redux,
            Self::Qwen => Model::QwenSmall,
        }
    }
}

/// The models the original offers, as far as someone publishes them in a form that runs on Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Model {
    #[serde(rename = "redux")]
    Redux,
    #[serde(rename = "ultra")]
    Ultra,
    #[serde(rename = "qwen-0.6b")]
    QwenSmall,
}
impl Model {
    pub const ALL: [Self; 3] = [Self::Redux, Self::Ultra, Self::QwenSmall];
    pub fn raw(self) -> &'static str {
        match self {
            Self::Redux => "redux",
            Self::Ultra => "ultra",
            Self::QwenSmall => "qwen-0.6b",
        }
    }
    pub fn from_raw(raw: &str) -> Self {
        Self::ALL.into_iter().find(|m| m.raw() == raw).unwrap_or(Self::Redux)
    }
    pub fn family(self) -> Family {
        match self {
            Self::Redux | Self::Ultra => Family::Parakeet,
            Self::QwenSmall => Family::Qwen,
        }
    }
    pub fn is_qwen(self) -> bool {
        self.family() == Family::Qwen
    }
    pub fn folder_name(self) -> String {
        if self.is_qwen() { self.raw().into() } else { format!("parakeet-{}", self.raw()) }
    }
    pub fn variant(self) -> &'static str {
        match self {
            Self::Redux => "Redux",
            Self::Ultra => "Ultra",
            Self::QwenSmall => "0.6B",
        }
    }
    pub fn summary(self) -> String {
        match self {
            Self::Redux => tr!("Lightweight and efficient."),
            Self::Ultra => tr!("Higher accuracy, larger download."),
            Self::QwenSmall => tr!("Understands the most languages."),
        }
    }
    pub fn coverage(self) -> String {
        match self {
            Self::Redux => tr!("%@ languages", "10"),
            Self::Ultra => tr!("%@ languages", "25"),
            Self::QwenSmall => tr!("30 languages and 22 Chinese dialects"),
        }
    }
    /// What has to be there for it to work, below its folder.
    pub fn files(self) -> &'static [&'static str] {
        match self {
            Self::Redux => &["encoder.int8.onnx", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt"],
            Self::Ultra => &["encoder.int8.onnx", "encoder.int8.weights", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt"],
            Self::QwenSmall => &[
                "conv_frontend.onnx",
                "encoder.int8.onnx",
                "decoder.int8.onnx",
                "tokenizer/vocab.json",
                "tokenizer/merges.txt",
                "tokenizer/tokenizer_config.json",
            ],
        }
    }
    pub fn installed_bytes(self) -> u64 {
        match self {
            Self::Redux => 138_473_916,
            Self::Ultra => 671_648_094,
            Self::QwenSmall => 987_015_347,
        }
    }
    /// The archive its files come in: where, how many bytes, and its SHA-256.
    pub fn archive(self) -> (&'static str, u64, &'static str) {
        match self {
            Self::Redux => (
                "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-fast-conformer-transducer-be-de-en-es-fr-hr-it-pl-ru-uk-20k-int8.tar.bz2",
                106_546_673,
                "06072bad277f0f4c29cc866d7c62b0e47936da39afafeae453faa925025ccad6",
            ),
            Self::Ultra => (
                "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2",
                488_140_948,
                "45894326b0394a80b928be7f80dad937e94275acd0ebbd8de356c95f4d539f9d",
            ),
            Self::QwenSmall => (
                "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-qwen3-asr-0.6B-int8-2026-03-25.tar.bz2",
                878_702_423,
                "393f8a14e2f5fb96746aaab342997a40641001fbd5bf9592a080a8329178ee96",
            ),
        }
    }
}
