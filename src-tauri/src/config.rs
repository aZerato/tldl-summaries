//! App configuration (JSON persistence in the data directory).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::models::ModelKind;

/// F17: remote LLM provider (OpenAI-compatible) — opt-in "at your own risk".
///
/// When it is active, the **summary** step points at this provider instead
/// of the local `tldl-llm` binary (llama.cpp): the prompt is sent to
/// `{base_url}/chat/completions`. This is the only case where the app leaves
/// the machine (prompt + summary transit over the network) — hence the
/// explicit opt-in (100 % local remains the default: `llm_provider = None`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmProvider {
    /// OpenAI-compatible base URL — e.g. `http://localhost:11434/v1`
    /// (Ollama), `http://localhost:8080/v1` (llama-server), a web API. The
    /// request goes to `{base_url}/chat/completions`.
    pub base_url: String,
    /// Model id **on the provider side** (e.g. `llama3.1`, `qwen2.5:7b`) —
    /// not the id from the local catalog.
    pub model: String,
    /// API key — many local providers don't ask for one.
    #[serde(default)]
    pub api_key: String,
}

/// F18: model downloaded **outside the catalog** via a URL (advanced mode) —
/// registered so it shows up in the model picker and can be selected.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomModel {
    /// Identifier — becomes the local file name (`llm-<id>.gguf`,
    /// `whisper-<id>.bin`, `diar-<id>.onnx`).
    pub id: String,
    /// Nature of the model (ASR / LLM / speakers).
    pub kind: ModelKind,
    /// Display label (model picker).
    pub name: String,
    /// Estimated size, in MB (display); `0` = unknown.
    #[serde(default)]
    pub size_mb: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    /// "leger" | "equilibre" | "puissant"
    pub profile: String,
    /// ASR model identifier (catalog: models.rs)
    pub asr_model: String,
    /// LLM model identifier (catalog: models.rs)
    pub llm_model: String,
    /// "auto" | "fr" | ...
    pub language: String,
    /// LLM temperature (deterministic summary by default)
    pub temperature: f32,
    /// Use the GPU if one exists (F10); `gpu::resolve` falls back to CPU
    /// (with a note) if the build or the machine has none.
    #[serde(default)]
    pub use_gpu: bool,
    /// F9: speaker separation (diarization) enabled. The number of speakers
    /// (auto / N) is **not** persisted here: it is requested at transcription
    /// time (a `run_pipeline` argument).
    #[serde(default)]
    pub diarize: bool,
    /// F17: remote LLM provider (OpenAI-compatible) — `None` = local LLM
    /// (llama.cpp) by default. Opt-in "at your own risk" (the summary transits
    /// over the network).
    #[serde(default)]
    pub llm_provider: Option<LlmProvider>,
    /// F18: models downloaded outside the catalog via URL (advanced mode).
    #[serde(default)]
    pub custom_models: Vec<CustomModel>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            profile: "equilibre".into(),
            asr_model: "small".into(),
            llm_model: "qwen25-7b-q4".into(),
            language: "auto".into(),
            temperature: 0.3,
            use_gpu: false,
            diarize: false,
            llm_provider: None,
            custom_models: Vec::new(),
        }
    }
}

impl Config {
    fn path() -> PathBuf {
        crate::models::app_data_dir().join("config.json")
    }

    pub fn load() -> Config {
        match std::fs::read_to_string(Self::path()) {
            Ok(raw) => serde_json::from_str(&raw).unwrap_or_else(|_| {
                eprintln!("config.json illisible : valeurs par défaut utilisées");
                Config::default()
            }),
            Err(_) => Config::default(),
        }
    }

    pub fn save(&self) -> Result<(), String> {
        if let Some(parent) = Self::path().parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let raw = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(Self::path(), raw).map_err(|e| e.to_string())
    }
}
