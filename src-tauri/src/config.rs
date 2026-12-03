//! Configuration de l'app (persistance JSON dans le répertoire de données).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::models::ModelKind;

/// F17 : provider LLM distant (OpenAI-compatible) — opt-in « à ses risques ».
///
/// Quand il est actif, l'étape **résumé** pointe ce provider au lieu du
/// binaire `tldl-llm` local (llama.cpp) : le prompt est envoyé à
/// `{base_url}/chat/completions`. C'est le seul cas où l'app sort de la
/// machine (le prompt + le résumé transitent sur le réseau) — d'où l'opt-in
/// assumé (le 100 % local reste la valeur par défaut : `llm_provider = None`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmProvider {
    /// Base URL OpenAI-compatible — ex. `http://localhost:11434/v1` (Ollama),
    /// `http://localhost:8080/v1` (llama-server), une API web. La requête
    /// part sur `{base_url}/chat/completions`.
    pub base_url: String,
    /// Identifiant du modèle **côté provider** (ex. `llama3.1`,
    /// `qwen2.5:7b`) — pas l'id du catalogue local.
    pub model: String,
    /// Clé API — beaucoup de providers locaux n'en demandent pas.
    #[serde(default)]
    pub api_key: String,
}

/// F18 : modèle téléchargé **hors catalogue** via une URL (mode avancé) —
/// enregistré pour apparaître au sélecteur de modèles et être sélectionnable.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomModel {
    /// Identifiant — devient le nom de fichier local (`llm-<id>.gguf`,
    /// `whisper-<id>.bin`, `diar-<id>.onnx`).
    pub id: String,
    /// Nature du modèle (ASR / LLM / intervenants).
    pub kind: ModelKind,
    /// Libellé d'affichage (sélecteur de modèles).
    pub name: String,
    /// Poids estimé, en Mo (affichage) ; `0` = inconnu.
    #[serde(default)]
    pub size_mb: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    /// "leger" | "equilibre" | "puissant"
    pub profile: String,
    /// Identifiant du modèle ASR (catalogue : models.rs)
    pub asr_model: String,
    /// Identifiant du modèle LLM (catalogue : models.rs)
    pub llm_model: String,
    /// "auto" | "fr" | ...
    pub language: String,
    /// Température LLM (résumé déterministe par défaut)
    pub temperature: f32,
    /// Utiliser le GPU s'il en existe un (F10) ; `gpu::resolve` bascule
    /// CPU (avec note) si la build ou la machine n'en a pas.
    #[serde(default)]
    pub use_gpu: bool,
    /// F9 : séparation des intervenants (diarisation) activée. Le nombre
    /// d'intervenants (auto / N) n'est **pas** persisté ici : il est demandé
    /// au moment de la transcription (argument `run_pipeline`).
    #[serde(default)]
    pub diarize: bool,
    /// F17 : provider LLM distant (OpenAI-compatible) — `None` = LLM local
    /// (llama.cpp) par défaut. Opt-in « à ses risques » (le résumé transite
    /// sur le réseau).
    #[serde(default)]
    pub llm_provider: Option<LlmProvider>,
    /// F18 : modèles téléchargés hors catalogue via URL (mode avancé).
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
