//! Model (GGUF) catalog and local model directory.
//!
//! Reference: docs/models.md.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelKind {
    Asr,
    Llm,
    /// F9: speaker embedding model (ONNX, diarization).
    Diar,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub id: String,
    pub kind: ModelKind,
    pub name: String,
    /// GGUF file weight, in MB (estimation)
    pub size_mb: u32,
    /// Quantization ("f16", "Q4_K_M", ...)
    pub quant: String,
    /// Estimated RAM/VRAM, in GB
    pub ram_gb: f32,
    /// Default of the "balanced" profile (docs/models.md)
    pub is_default: bool,
    /// Model already present in models/
    pub available: bool,
    /// Download URL (Hugging Face) — F11, opt-in.
    /// Not sent to the frontend (`skip`): the UI only has the `available` state.
    #[serde(skip)]
    pub source: Option<String>,
}

/// Progress of a model download — emitted on the
/// `model-download-progress` event (F11).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    pub id: String,
    /// Bytes received.
    pub received: u64,
    /// Total size (0 if unknown — no `Content-Length`).
    pub total: u64,
}

/// Cancellation tokens of ongoing downloads (key = model id).
static CANCELLERS: LazyLock<Mutex<HashMap<String, Arc<AtomicBool>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn register_canceller(id: &str) -> Result<Arc<AtomicBool>, String> {
    let mut map = CANCELLERS.lock().unwrap();
    if map.contains_key(id) {
        return Err("un téléchargement est déjà en cours pour ce modèle".into());
    }
    let c = Arc::new(AtomicBool::new(false));
    map.insert(id.to_string(), c.clone());
    Ok(c)
}

pub fn deregister_canceller(id: &str) {
    CANCELLERS.lock().unwrap().remove(id);
}

/// Cancel an ongoing download (F11).
/// Returns `true` if there was a download to cancel.
pub fn cancel_download(id: &str) -> bool {
    let map = CANCELLERS.lock().unwrap();
    match map.get(id) {
        Some(c) => {
            c.store(true, Ordering::SeqCst);
            true
        }
        None => false,
    }
}

/// App data directory (%LOCALAPPDATA% / ~/.local/share /
/// ~/Library/Application Support), subfolder `app.tldl.summaries`.
pub fn app_data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("app.tldl.summaries")
}

/// Model folder (outside git).
pub fn models_dir() -> PathBuf {
    app_data_dir().join("models")
}

/// Expected path of a model (ASR: whisper `.bin`, LLM: `.gguf`,
/// F9 diarization: `.onnx` embeddings).
pub fn model_path(kind: ModelKind, id: &str) -> PathBuf {
    let name = match kind {
        ModelKind::Asr => format!("whisper-{id}.bin"),
        ModelKind::Llm => format!("llm-{id}.gguf"),
        ModelKind::Diar => format!("diar-{id}.onnx"),
    };
    models_dir().join(name)
}

/// Static catalog — see docs/models.md (measured values replace
/// estimates as benchmarks progress, F12).
///
/// Sources: ASR = `ggerganov/whisper.cpp` (f16); LLM = `ggml-org`
/// (Gemma) + `bartowski` (Qwen / Llama), all Q4_K_M. The manual drop into
/// `models/` remains the offline path (F11): the URL is only the opt-in
/// convenience.
pub fn catalog() -> Vec<ModelInfo> {
    vec![
        ModelInfo {
            id: "tiny".into(),
            kind: ModelKind::Asr,
            name: "Whisper tiny".into(),
            size_mb: 75,
            quant: "f16".into(),
            ram_gb: 0.5,
            is_default: false,
            available: false,
            source: Some(
                "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.bin"
                    .into(),
            ),
        },
        ModelInfo {
            id: "base".into(),
            kind: ModelKind::Asr,
            name: "Whisper base".into(),
            size_mb: 150,
            quant: "f16".into(),
            ram_gb: 1.0,
            is_default: false,
            available: false,
            source: Some(
                "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin"
                    .into(),
            ),
        },
        ModelInfo {
            id: "small".into(),
            kind: ModelKind::Asr,
            name: "Whisper small".into(),
            size_mb: 480,
            quant: "f16".into(),
            ram_gb: 1.5,
            is_default: true,
            available: false,
            source: Some(
                "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.bin"
                    .into(),
            ),
        },
        ModelInfo {
            id: "medium".into(),
            kind: ModelKind::Asr,
            name: "Whisper medium".into(),
            size_mb: 1550,
            quant: "f16".into(),
            ram_gb: 3.0,
            is_default: false,
            available: false,
            source: Some(
                "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-medium.bin"
                    .into(),
            ),
        },
        ModelInfo {
            id: "large-v3-turbo".into(),
            kind: ModelKind::Asr,
            name: "Whisper large-v3-turbo".into(),
            size_mb: 1620,
            quant: "f16".into(),
            ram_gb: 3.5,
            is_default: false,
            available: false,
            source: Some("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo.bin"
                    .into()),
        },
        ModelInfo {
            id: "qwen25-1.5b-q4".into(),
            kind: ModelKind::Llm,
            name: "Qwen2.5 1.5B Q4_K_M".into(),
            size_mb: 1000,
            quant: "Q4_K_M".into(),
            ram_gb: 2.0,
            is_default: false,
            available: false,
            source: Some(
                "https://huggingface.co/bartowski/Qwen2.5-1.5B-Instruct-GGUF/resolve/main/Qwen2.5-1.5B-Instruct-Q4_K_M.gguf"
                    .into(),
            ),
        },
        ModelInfo {
            id: "qwen25-3b-q4".into(),
            kind: ModelKind::Llm,
            name: "Qwen2.5 3B Q4_K_M".into(),
            size_mb: 2100,
            quant: "Q4_K_M".into(),
            ram_gb: 3.5,
            is_default: false,
            available: false,
            source: Some(
                "https://huggingface.co/bartowski/Qwen2.5-3B-Instruct-GGUF/resolve/main/Qwen2.5-3B-Instruct-Q4_K_M.gguf"
                    .into(),
            ),
        },
        ModelInfo {
            id: "gemma3-4b-q4".into(),
            kind: ModelKind::Llm,
            name: "Gemma 3 4B Q4_K_M".into(),
            size_mb: 2700,
            quant: "Q4_K_M".into(),
            ram_gb: 4.0,
            is_default: false,
            available: false,
            source: Some(
                "https://huggingface.co/ggml-org/gemma-3-4b-it-GGUF/resolve/main/gemma-3-4b-it-Q4_K_M.gguf"
                    .into(),
            ),
        },
        ModelInfo {
            id: "qwen25-7b-q4".into(),
            kind: ModelKind::Llm,
            name: "Qwen2.5 7B Q4_K_M".into(),
            size_mb: 4700,
            quant: "Q4_K_M".into(),
            ram_gb: 7.0,
            is_default: true,
            available: false,
            source: Some(
                "https://huggingface.co/bartowski/Qwen2.5-7B-Instruct-GGUF/resolve/main/Qwen2.5-7B-Instruct-Q4_K_M.gguf"
                    .into(),
            ),
        },
        ModelInfo {
            id: "llama31-8b-q4".into(),
            kind: ModelKind::Llm,
            name: "Llama 3.1 8B Q4_K_M".into(),
            size_mb: 4900,
            quant: "Q4_K_M".into(),
            ram_gb: 7.0,
            is_default: false,
            available: false,
            source: Some(
                "https://huggingface.co/bartowski/Meta-Llama-3.1-8B-Instruct-GGUF/resolve/main/Meta-Llama-3.1-8B-Instruct-Q4_K_M.gguf"
                    .into(),
            ),
        },
        ModelInfo {
            id: "gemma3-12b-q4".into(),
            kind: ModelKind::Llm,
            name: "Gemma 3 12B Q4_K_M".into(),
            size_mb: 7500,
            quant: "Q4_K_M".into(),
            ram_gb: 10.0,
            is_default: false,
            available: false,
            source: Some(
                "https://huggingface.co/ggml-org/gemma-3-12b-it-GGUF/resolve/main/gemma-3-12b-it-Q4_K_M.gguf"
                    .into(),
            ),
        },
        // F9: speaker embeddings (ONNX) — Wespeaker ECAPA-TDNN,
        // export `voxceleb_ECAPA512.onnx` (192-d), the only format read by
        // the pipeline (not the repo's PyTorch `.pt`). docs/models.md §7.
        ModelInfo {
            id: "wespeaker-ecapa-tdnn512".into(),
            kind: ModelKind::Diar,
            name: "Wespeaker ECAPA-TDNN 512".into(),
            size_mb: 24,
            quant: "f32".into(),
            ram_gb: 0.1,
            is_default: true,
            available: false,
            source: Some(
                "https://huggingface.co/Wespeaker/wespeaker-voxceleb-ecapa-tdnn512/resolve/main/voxceleb_ECAPA512.onnx"
                    .into(),
            ),
        },
    ]
}

/// Catalog + local state (model already downloaded or dropped by hand).
pub fn status() -> Vec<ModelInfo> {
    catalog()
        .into_iter()
        .map(|m| ModelInfo {
            available: model_path(m.kind, &m.id).exists(),
            ..m
        })
        .collect()
}

/// Model download (F11, opt-in): Hugging Face source.
///
/// Write into `models/` via a **temporary file** (`.part`) +
/// **atomic rename**: a cancel/failure never leaves a half model, and
/// `status()` therefore does not declare it available.
///
/// - `progress` receives (bytes received, total bytes) on each chunk.
/// - Cancellation goes through `cancel_download(id)` (the token is read here).
/// - Returns `Ok(())` if downloaded **or cancelled**; `Err` on network failure.
pub fn download(
    kind: ModelKind,
    id: &str,
    url: &str,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<(), String> {
    let fname = match kind {
        ModelKind::Asr => format!("whisper-{id}.bin"),
        ModelKind::Llm => format!("llm-{id}.gguf"),
        ModelKind::Diar => format!("diar-{id}.onnx"),
    };
    let dir = models_dir();
    let target = dir.join(&fname);
    if target.exists() {
        return Err("ce modèle est déjà présent — pas de téléchargement à faire".into());
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!("{fname}.part"));

    let client = reqwest::blocking::Client::builder()
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()
        .map_err(|e| format!("HTTP : {e}"))?;
    let mut resp = client
        .get(url)
        .send()
        .map_err(|e| format!("réseau : {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!(
            "HTTP {} — le fichier n'est pas disponible (le modèle existe-t-il ?)",
            status.as_u16()
        ));
    }
    let total: u64 = resp.content_length().unwrap_or(0);

    let mut file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    let mut buf = [0u8; 256 * 1024];
    let mut received: u64 = 0;
    let mut cancelled = false;
    let mut out: Result<(), String> = Ok(());
    'write: loop {
        if cancel.load(Ordering::SeqCst) {
            cancelled = true;
            break 'write;
        }
        match resp.read(&mut buf) {
            Ok(0) => break 'write,
            Ok(n) => match file.write_all(&buf[..n]) {
                Ok(()) => {
                    received += n as u64;
                    progress(received, total);
                }
                Err(e) => {
                    out = Err(format!("écriture disque (espace suffisant ?) : {e}"));
                    break 'write;
                }
            },
            Err(e) => {
                out = Err(format!("lecture du flux : {e}"));
                break 'write;
            }
        }
    }
    // Explicit close BEFORE remove_file / rename: under Windows the handle
    // locks the file (no deletion/rename on an open file).
    drop(file);
    match out {
        Ok(()) if cancelled => {
            let _ = std::fs::remove_file(&tmp);
            Ok(()) // cancellation = not an error for the UI
        }
        Ok(()) if received == 0 => {
            let _ = std::fs::remove_file(&tmp);
            Err("fichier vide (0 octet) — téléchargement interrompu".into())
        }
        Ok(()) => std::fs::rename(&tmp, &target).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            e.to_string()
        }),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Delete a local model (F11): removes the file from `models/`.
///
/// Refused if a download is in progress for this model (the `.part` is
/// then active). The deleted model becomes "to download" again in the UI;
/// a model selected in the config triggers the usual graceful
/// degradation (F4).
pub fn delete(kind: ModelKind, id: &str) -> Result<(), String> {
    if CANCELLERS.lock().unwrap().contains_key(id) {
        return Err(
            "un téléchargement est en cours pour ce modèle — annulez-le d'abord".into(),
        );
    }
    let path = model_path(kind, id);
    if !path.exists() {
        return Err("aucun modèle local à supprimer".into());
    }
    std::fs::remove_file(&path)
        .map_err(|e| format!("suppression impossible (fichier en usage ?) : {e}"))
}
