//! API exposed to the frontend (Tauri commands).

use tauri::{AppHandle, Emitter, State};

use crate::{asr, config::Config, gpu, media, models, pipeline, storage, AppState};

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressEvent {
    pub step: String,
    pub position: f64,
    pub total: f64,
}

/// Probe a file (format, duration, tracks).
#[tauri::command]
pub fn probe_media(path: String) -> Result<media::MediaInfo, String> {
    media::probe(&path)
}

/// Full pipeline (probe → WAV → ASR → LLM).
/// Progress is emitted on the `pipeline-progress` event.
#[tauri::command]
pub async fn run_pipeline(
    app: AppHandle,
    state: State<'_, AppState>,
    input: String,
    asr_model: String,
    llm_model: String,
    language: String,
    // Id of the prompt context (F15); `None` = default context.
    context_id: Option<i64>,
    // F14: processed section (seconds, absolute bounds of the source file).
    // `None`/null value = whole file (the pipeline clamps to the probe).
    section_start: Option<f64>,
    section_end: Option<f64>,
    // F9: number of speakers requested at transcription time;
    // `0` = auto (detected by clustering).
    diar_speakers: u8,
) -> Result<pipeline::PipelineOutput, String> {
    // F15: context resolution (name for the record, instructions for the
    // **LLM prompt — the summary**, never the transcription) before the
    // pipeline. F20: the default context (none) is recorded **empty** —
    // the UI translates it in the current language, not a FR label fixed
    // in the data.
    let (context_instructions, context_name) = match context_id {
        Some(id) => {
            let c = state
                .storage
                .lock()
                .unwrap()
                .get_context(id)
                .map_err(|e| format!("contexte : {e}"))?;
            (c.instructions, c.name)
        }
        None => (String::new(), String::new()),
    };
    // F9: the on/off is read from the current config (like the GPU — not a
    // command argument); the number of speakers is a command argument
    // (requested at transcription time, 0 = auto).
    let diarize = state.config.lock().unwrap().diarize;
    // F17: remote LLM provider — read from the current config (like the
    // GPU / the separation); `None` = local LLM by default (100% local).
    let llm_provider = state.config.lock().unwrap().llm_provider.clone();
    let (asr_model, llm_model, language, temperature, use_gpu) = {
        let c = state.config.lock().unwrap();
        (
            if asr_model.is_empty() {
                c.asr_model.clone()
            } else {
                asr_model
            },
            if llm_model.is_empty() {
                c.llm_model.clone()
            } else {
                llm_model
            },
            if language.is_empty() {
                c.language.clone()
            } else {
                language
            },
            c.temperature,
            c.use_gpu,
        )
    };
    // F10: device resolution (auto-detection; CPU fallback if the requested
    // GPU is absent — C3 "optional GPU, viable CPU").
    let dev = gpu::resolve(use_gpu);
    let input_copy = input.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        // F14: processed section — `None` = default (the pipeline clamps to
        // the probe: 0 = start, 0 = "whole" → whole file).
        let section_start = section_start.unwrap_or(0.0);
        let section_end = section_end.unwrap_or(0.0);
        let opts = pipeline::PipelineOptions {
            asr_model,
            llm_model,
            language,
            temperature,
            use_gpu: dev.use_gpu,
            n_gpu_layers: dev.n_gpu_layers,
            device: dev.name.clone(),
            device_note: dev.fallback.then(|| {
                "GPU demandé mais non détecté — exécution sur CPU.".to_string()
            }),
            context_instructions,
            section_start,
            section_end,
            diarize,
            diar_speakers,
            llm_provider,
        };
        pipeline::run(&input_copy, &opts, &mut |p| {
            let _ = app.emit(
                "pipeline-progress",
                &ProgressEvent {
                    step: p.step.clone(),
                    position: p.position,
                    total: p.total,
                },
            );
        })
    })
    .await
    .map_err(|_| "thread pipeline interrompu".to_string())?;
    let output = res?;

    // F7: automatic record in the history (SQLite).
    {
        let transcription_json = serde_json::to_string(&output.transcription)
            .map_err(|e| e.to_string())?;
        let created = storage::now_epoch();
        let st = state.storage.lock().unwrap();
        st.save(
            &input,
            created,
            output.duration_secs,
            &output.asr_model,
            &output.llm_model,
            &output.device,
            &context_name,
            &output.transcription.text,
            &transcription_json,
            &output.summary_markdown,
            // F14: the processed section (absolute bounds of the source).
            output.section_start,
            output.section_end,
        )
        .map_err(|e| format!("historique : {e}"))?;
    }

    Ok(output)
}

/// Re-summary of a record **without re-transcribing** (F15/F16): the stored
/// transcription (`transcription_json`) is re-read and only the LLM step is
/// re-run, with the chosen context. A **new** record is made (same
/// transcription, new summary); on an LLM error, none is made (the old one
/// stays intact).
///
/// The context only affects the summary — never the transcription.
#[tauri::command]
pub async fn re_summarize(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    // Id of the prompt context (F15); `None` = default context.
    context_id: Option<i64>,
) -> Result<storage::HistoryRecord, String> {
    let rec = state
        .storage
        .lock()
        .unwrap()
        .get(id)
        .map_err(|e| format!("historique : {e}"))?;
    let transcription = transcription_from_record(&rec)?;
    // F15: context (name for the record, instructions for the LLM prompt —
    // the summary, never the transcription). F20: default context (none)
    // recorded empty — translated by the UI, no FR label in the data.
    let (context_instructions, context_name) = match context_id {
        Some(cid) => {
            let c = state
                .storage
                .lock()
                .unwrap()
                .get_context(cid)
                .map_err(|e| format!("contexte : {e}"))?;
            (c.instructions, c.name)
        }
        None => (String::new(), String::new()),
    };
    // Model/temperature/language/device: those of the current config (F10:
    // CPU fallback if the requested GPU is absent) — F20: the language
    // drives the summary prompt as in the pipeline.
    let (llm_model, temperature, language, use_gpu) = {
        let c = state.config.lock().unwrap();
        (c.llm_model.clone(), c.temperature, c.language.clone(), c.use_gpu)
    };
    // F17: remote LLM provider (current config) — `None` = local LLM.
    let llm_provider = state.config.lock().unwrap().llm_provider.clone();
    let dev = gpu::resolve(use_gpu);
    // The values consumed by the closure: the closure is `move` — we take
    // what it uses, and keep `dev.name` for the record.
    let n_gpu_layers = dev.n_gpu_layers;
    let device_name = dev.name.clone();
    let llm_model_run = llm_model.clone();
    let language_run = language.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        pipeline::re_summary(
            &transcription,
            &llm_model_run,
            temperature,
            &context_instructions,
            &language_run,
            n_gpu_layers,
            llm_provider.as_ref(),
            &mut |p| {
                let _ = app.emit(
                    "pipeline-progress",
                    &ProgressEvent {
                        step: p.step.clone(),
                        position: p.position,
                        total: p.total,
                    },
                );
            },
        )
    })
    .await
    .map_err(|_| "thread résumé interrompu".to_string())?;
    let summary_markdown = res?;

    // Record: the transcription (text + JSON) is carried over as-is; only
    // the summary changes.
    let new_id = {
        let st = state.storage.lock().unwrap();
        st.save(
            &rec.file,
            storage::now_epoch(),
            rec.duration_secs,
            &rec.asr_model,
            &llm_model,
            &device_name,
            &context_name,
            &rec.transcription,
            rec.transcription_json.as_deref().unwrap_or_default(),
            &summary_markdown,
            // F14: the section of the original record is preserved (the
            // re-summary does not re-slice).
            rec.section_start,
            rec.section_end,
        )
        .map_err(|e| format!("historique : {e}"))?
    };
    // F19: the new summary stays filed in the folder of the original
    // record (if it has one).
    if rec.folder_id.is_some() {
        state
            .storage
            .lock()
            .unwrap()
            .move_record(new_id, rec.folder_id)
            .map_err(|e| format!("dossiers : {e}"))?;
    }
    let st = state.storage.lock().unwrap();
    st.get(new_id).map_err(|e| format!("historique : {e}"))
}

/// Transcription of a record, re-read for a re-summary: the stored JSON
/// (text + segments + language) if it is readable, otherwise the text alone
/// (rows from before the migration — same fallbacks as `toOutput` on the
/// frontend side).
fn transcription_from_record(rec: &storage::HistoryRecord) -> Result<asr::Transcription, String> {
    match &rec.transcription_json {
        Some(j) => serde_json::from_str(j)
            .map_err(|e| format!("transcription de l'enregistrement illisible : {e}")),
        None => Ok(asr::Transcription {
            text: rec.transcription.clone(),
            segments: Vec::new(),
            language: String::new(),
        }),
    }
}

/// Model catalog + local state + out-of-catalog models (F18).
///
/// The static catalog (models.rs) is completed by the models downloaded
/// via URL (config `custom_models`): they show up in the picker and are
/// selectable like any other model.
#[tauri::command]
pub fn list_models(state: State<'_, AppState>) -> Vec<models::ModelInfo> {
    let mut v = models::status();
    for c in state.config.lock().unwrap().custom_models.iter() {
        v.push(models::ModelInfo {
            id: c.id.clone(),
            kind: c.kind,
            name: c.name.clone(),
            size_mb: c.size_mb,
            quant: "—".into(),
            ram_gb: 0.0,
            is_default: false,
            available: models::model_path(c.kind, &c.id).exists(),
            source: None,
        });
    }
    v
}

/// F18: Hugging Face — a `/blob/<rev>/<file>` URL serves the file's *page*
/// (HTML), the raw file is served by `/resolve/<rev>/<file>`. We normalize
/// before download (links copied from a browser are often `/blob/`) — the
/// detection is case-insensitive, the repo's casing is preserved.
fn hf_raw_url(url: &str) -> String {
    match url.to_ascii_lowercase().find("/blob/") {
        Some(pos) => format!("{}/resolve/", &url[..pos]),
        None => url.to_string(),
    }
}

/// F18: a model file is never a few KB — below this threshold, the download
/// is a web page (e.g. HF `/blob/`), not a model. The smallest legitimate
/// model in the catalog is ~24 MB (ONNX).
const MIN_MODEL_BYTES: u64 = 10 * 1024 * 1024;

/// F18: download a model **outside the catalog** via a URL (advanced mode).
/// The file is placed in `models/` (same contract as F11 — `.part` + atomic
/// rename, cancellation handled) and the model is **registered** (config
/// `custom_models`) to show up in the picker and be selectable.
///
/// `kind`: "asr" | "llm" | "diar" — the nature of the model (drives the
/// file name: `whisper-<id>.bin` / `llm-<id>.gguf` / `diar-<id>.onnx`).
#[tauri::command]
pub async fn download_custom_model(
    app: AppHandle,
    state: State<'_, AppState>,
    kind: models::ModelKind,
    id: String,
    name: String,
    size_mb: u32,
    url: String,
) -> Result<(), String> {
    let id = id.trim().to_string();
    let name = name.trim().to_string();
    if id.is_empty() || name.is_empty() {
        return Err("un identifiant et un nom sont requis".into());
    }
    if models::catalog().iter().any(|m| m.id == id) {
        return Err("cet identifiant est déjà au catalogue — choisissez-en un autre".into());
    }
    if state.config.lock().unwrap().custom_models.iter().any(|m| m.id == id) {
        return Err("ce modèle est déjà enregistré (supprimez-le d'abord)".into());
    }
    let canceller = models::register_canceller(&id)
        .map_err(|_| "un téléchargement est déjà en cours pour ce modèle".to_string())?;
    let id_dl = id.clone();
    let url_dl = hf_raw_url(&url);
    let res = tauri::async_runtime::spawn_blocking(move || {
        models::download(kind, &id_dl, &url_dl, canceller.as_ref(), &mut |r, t| {
            let _ = app.emit(
                "model-download-progress",
                &models::DownloadProgress {
                    id: id_dl.clone(),
                    received: r,
                    total: t,
                },
            );
        })
    })
    .await
    .map_err(|_| "téléchargement interrompu".to_string())?;
    models::deregister_canceller(&id);
    // `Ok` = downloaded **or** cancelled: we only register if the file is
    // indeed there (a cancellation registers nothing).
    let _ = res?;
    let path = models::model_path(kind, &id);
    if !path.exists() {
        return Ok(());
    }
    // F18: a file of a few KB is a web page (e.g. a `/blob/` URL that
    // slipped through), not a model — refused and removed, not registered.
    let len = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    if len < MIN_MODEL_BYTES {
        let _ = std::fs::remove_file(&path);
        return Err(format!(
            "le fichier téléchargé fait seulement {len} octets — trop petit pour être un modèle. L'URL pointe probablement vers une page web : utilisez l'URL directe du fichier (Hugging Face : « resolve/… », pas « blob/… »)"
        ));
    }
    {
        let mut c = state.config.lock().unwrap();
        if !c.custom_models.iter().any(|m| m.id == id) {
            c.custom_models.push(crate::config::CustomModel {
                id: id.clone(),
                kind,
                name,
                size_mb,
            });
            c.save().map_err(|e| format!("config : {e}"))?;
        }
    }
    Ok(())
}

/// Download a model (F11, opt-in).
///
/// Progress is emitted on the `model-download-progress` event.
/// Resolves to `Ok` if downloaded **or cancelled**; `Err` on network/read
/// failure.
#[tauri::command]
pub async fn download_model(app: AppHandle, id: String) -> Result<(), String> {
    let model = models::catalog()
        .into_iter()
        .find(|m| m.id == id)
        .ok_or_else(|| "modèle inconnu".to_string())?;
    let source = model
        .source
        .clone()
        .ok_or_else(|| "ce modèle n'est pas téléchargeable (dépôt manuel : models/)".to_string())?;
    let kind = model.kind;

    let cancel = models::register_canceller(&id)
        .map_err(|_| "un téléchargement est déjà en cours pour ce modèle".to_string())?;

    let key = id.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        models::download(kind, &key, &source, cancel.as_ref(), &mut |r, t| {
            let _ = app.emit(
                "model-download-progress",
                &models::DownloadProgress {
                    id: key.clone(),
                    received: r,
                    total: t,
                },
            );
        })
    })
    .await
    .map_err(|_| "téléchargement interrompu".to_string())?;

    models::deregister_canceller(&id);
    res
}

/// Cancel an in-progress model download (F11).
/// Returns `true` if there was a download to cancel.
#[tauri::command]
pub fn cancel_model_download(id: String) -> bool {
    models::cancel_download(&id)
}

/// Delete a local model (F11): the file is removed from `models/`.
///
/// F18: an **out-of-catalog** model is recognized via `custom_models`
/// (config) — the deletion also removes its registration (otherwise it
/// would stay "to download" without ever having been). The file is removed
/// if it is there: a model whose file has disappeared stays deletable, it
/// is the registration that counts.
#[tauri::command]
pub fn delete_model(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let kind = {
        let c = state.config.lock().unwrap();
        match c.custom_models.iter().find(|m| m.id == id) {
            Some(cm) => cm.kind,
            None => models::catalog()
                .into_iter()
                .find(|m| m.id == id)
                .ok_or_else(|| "modèle inconnu".to_string())?
                .kind,
        }
    };
    let path = models::model_path(kind, &id);
    if path.exists() {
        models::delete(kind, &id)?;
    }
    let mut c = state.config.lock().unwrap();
    if let Some(pos) = c.custom_models.iter().position(|m| m.id == id) {
        c.custom_models.remove(pos);
        c.save().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// History of the runs (newest first).
#[tauri::command]
pub fn list_history(
    state: State<'_, AppState>,
    limit: Option<i64>,
) -> Result<Vec<storage::HistoryRecord>, String> {
    state.storage.lock().unwrap().list(limit.unwrap_or(50))
}

/// Full history record (re-opening — F7).
#[tauri::command]
pub fn get_history(
    state: State<'_, AppState>,
    id: i64,
) -> Result<storage::HistoryRecord, String> {
    state.storage.lock().unwrap().get(id)
}

/// Full-text search in the history (F7).
#[tauri::command]
pub fn search_history(
    state: State<'_, AppState>,
    query: String,
) -> Result<Vec<storage::HistoryRecord>, String> {
    state.storage.lock().unwrap().search(&query)
}

/// Results already produced for a file (F16) — newest first.
#[tauri::command]
pub fn history_for_file(
    state: State<'_, AppState>,
    file: String,
) -> Result<Vec<storage::HistoryRecord>, String> {
    state.storage.lock().unwrap().find_by_file(&file)
}

/// Delete a history record (F7); error if not found.
#[tauri::command]
pub fn delete_history(
    state: State<'_, AppState>,
    id: i64,
) -> Result<(), String> {
    state
        .storage
        .lock()
        .unwrap()
        .delete_record(id)
        .map_err(|e| format!("historique : {e}"))
}

/// Create a filing folder (F19); returns the row id.
#[tauri::command]
pub fn create_folder(state: State<'_, AppState>, name: String) -> Result<i64, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("un nom de dossier est requis".into());
    }
    state
        .storage
        .lock()
        .unwrap()
        .create_folder(name)
        .map_err(|e| format!("dossiers : {e}"))
}

/// Filing folders (F19) + record count of each.
#[tauri::command]
pub fn list_folders(state: State<'_, AppState>) -> Result<Vec<storage::Folder>, String> {
    state.storage.lock().unwrap().list_folders()
}

/// Delete a folder (F19); its results go back to "No folder" (never
/// deleted); error if not found.
#[tauri::command]
pub fn delete_folder(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    state
        .storage
        .lock()
        .unwrap()
        .delete_folder(id)
        .map_err(|e| format!("dossiers : {e}"))
}

/// Filing (F19): move a record to a folder, or to "No folder"
/// (`folder_id = None`).
#[tauri::command]
pub fn move_record(
    state: State<'_, AppState>,
    id: i64,
    folder_id: Option<i64>,
) -> Result<(), String> {
    state
        .storage
        .lock()
        .unwrap()
        .move_record(id, folder_id)
        .map_err(|e| format!("dossiers : {e}"))
}

/// Group filing (F19): all the records of a file (same transcription) to a
/// folder, or "No folder" (`folder = None`) — atomic, the group is never
/// split.
#[tauri::command]
pub fn move_file_to_folder(
    state: State<'_, AppState>,
    file: String,
    folder: Option<i64>,
) -> Result<usize, String> {
    state
        .storage
        .lock()
        .unwrap()
        .move_file_records(&file, folder)
        .map_err(|e| format!("dossiers : {e}"))
}

/// Records filed in a folder (F19) — `folder = None` = "No folder". Newest
/// first.
#[tauri::command]
pub fn list_history_folder(
    state: State<'_, AppState>,
    folder: Option<i64>,
    limit: Option<i64>,
) -> Result<Vec<storage::HistoryRecord>, String> {
    state
        .storage
        .lock()
        .unwrap()
        .list_in_folder(folder, limit.unwrap_or(50))
}

/// Prompt contexts (F15) — favorites first.
#[tauri::command]
pub fn list_contexts(
    state: State<'_, AppState>,
) -> Result<Vec<storage::PromptContext>, String> {
    state.storage.lock().unwrap().list_contexts()
}

/// Create (`id = None`) or update (`id = Some`) a prompt context.
/// Returns the row id.
#[tauri::command]
pub fn save_context(
    state: State<'_, AppState>,
    id: Option<i64>,
    name: String,
    instructions: String,
) -> Result<i64, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("un nom de contexte est requis".into());
    }
    let instructions = instructions.trim_end();
    let st = state.storage.lock().unwrap();
    match id {
        None => st.create_context(name, instructions),
        Some(i) => {
            st.update_context(i, name, instructions)
                .map_err(|e| format!("contexte : {e}"))?;
            Ok(i)
        }
    }
}

/// Delete a prompt context (F15).
#[tauri::command]
pub fn delete_context(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    state
        .storage
        .lock()
        .unwrap()
        .delete_context(id)
        .map_err(|e| format!("contexte : {e}"))
}

/// Toggle the favorite status of a context (F15).
#[tauri::command]
pub fn set_context_favorite(
    state: State<'_, AppState>,
    id: i64,
    favorite: bool,
) -> Result<(), String> {
    state
        .storage
        .lock()
        .unwrap()
        .set_context_favorite(id, favorite)
        .map_err(|e| format!("contexte : {e}"))
}

/// Available compute devices (F10) — CPU and GPU/iGPU detected by the
/// ggml of whisper.cpp (linked in the app).
#[tauri::command]
pub fn list_devices() -> Vec<gpu::DeviceInfo> {
    gpu::list_devices()
}

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> Config {
    state.config.lock().unwrap().clone()
}

/// F8: writes an export to the chosen path — the content (txt / md / srt /
/// json) is built **on the frontend**, which holds the data of the
/// displayed result; the Rust only handles writing the file (the
/// destination comes from the native save dialog, `tauri-plugin-dialog`).
#[tauri::command]
pub fn save_export(path: String, content: String) -> Result<(), String> {
    std::fs::write(&path, content).map_err(|e| format!("écriture de l'export : {e}"))
}

/// F18: `custom_models` is **owned by the backend** — only
/// `download_custom_model` adds to it, only `delete_model` removes from it.
/// The frontend flattens a config that may be stale (e.g. a model choice
/// made after a download): the incoming config is stored as-is, except
/// this field, which is carried over from the current state.
fn merge_owned_custom_models(current: &Config, mut incoming: Config) -> Config {
    incoming.custom_models = current.custom_models.clone();
    incoming
}

#[tauri::command]
pub fn set_config(
    state: State<'_, AppState>,
    config: Config,
) -> Result<(), String> {
    let mut c = state.config.lock().unwrap();
    *c = merge_owned_custom_models(&c, config);
    c.save()
}

#[cfg(test)]
mod tests {
    use super::{merge_owned_custom_models, transcription_from_record};
    use crate::config::{Config, CustomModel};
    use crate::models::ModelKind;
    use crate::storage::HistoryRecord;

    /// F18: a `set_config` from the frontend (which flattens a stale config —
    /// e.g. a model choice made after a download) must not wipe
    /// `custom_models`: the field is carried over from the current state.
    #[test]
    fn set_config_preserves_custom_models() {
        let mut current = Config::default();
        current.custom_models.push(CustomModel {
            id: "custom".into(),
            kind: ModelKind::Llm,
            name: "Modèle custom".into(),
            size_mb: 1000,
        });
        // The incoming config (UI side) doesn't know it: empty.
        let incoming = Config::default();
        let merged = merge_owned_custom_models(&current, incoming);
        assert_eq!(merged.custom_models.len(), 1);
        assert_eq!(merged.custom_models[0].id, "custom");
        // The rest of the incoming config is taken as-is.
        assert_eq!(merged.language, Config::default().language);
    }

    fn rec(json: Option<&str>) -> HistoryRecord {
        HistoryRecord {
            id: 1,
            file: "f.wav".into(),
            created: 1_700_000_000,
            duration_secs: 42.0,
            asr_model: "small".into(),
            llm_model: "qwen25-7b-q4".into(),
            device: "CPU".into(),
            context_name: String::new(),
            transcription: "Texte intégral de la rencontre.".into(),
            transcription_json: json.map(str::to_string),
            summary_markdown: String::new(),
            folder_id: None,
            // F14: full section (0 / duration) — the re-summary does not
            // re-slice, it preserves these bounds.
            section_start: 0.0,
            section_end: 42.0,
        }
    }

    /// Post-migration row: the JSON is re-readable — text, segments and
    /// language come back as-is (the re-summary does not transcribe).
    #[test]
    fn record_json_roundtrips() {
        let json = r#"{"text":"T1. T2.","segments":[{"start":0.0,"end":1.5,"text":"T1."}],"language":"fr"}"#;
        let tr = transcription_from_record(&rec(Some(json))).expect("relecture");
        assert_eq!(tr.text, "T1. T2.");
        assert_eq!(tr.segments.len(), 1);
        assert_eq!(tr.segments[0].end, 1.5);
        assert_eq!(tr.language, "fr");
    }

    /// Pre-migration row (no JSON): fallback to text only — the re-summary
    /// stays possible (the prompt only reads the text).
    #[test]
    fn record_without_json_falls_back_to_text() {
        let tr = transcription_from_record(&rec(None)).expect("replis texte seul");
        assert_eq!(tr.text, "Texte intégral de la rencontre.");
        assert!(tr.segments.is_empty());
        assert_eq!(tr.language, "");
    }

    /// Unreadable JSON: explicit error (no silent fallback).
    #[test]
    fn record_corrupt_json_is_an_error() {
        assert!(transcription_from_record(&rec(Some("{pas du json"))).is_err());
    }
}
