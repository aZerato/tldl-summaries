//! API exposée au frontend (Tauri commands).

use tauri::{AppHandle, Emitter, State};

use crate::{asr, config::Config, gpu, media, models, pipeline, storage, AppState};

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressEvent {
    pub step: String,
    pub position: f64,
    pub total: f64,
}

/// Sonde d'un fichier (format, durée, pistes).
#[tauri::command]
pub fn probe_media(path: String) -> Result<media::MediaInfo, String> {
    media::probe(&path)
}

/// Pipeline complet (sonde → WAV → ASR → LLM).
/// La progression est émise à l'événement `pipeline-progress`.
#[tauri::command]
pub async fn run_pipeline(
    app: AppHandle,
    state: State<'_, AppState>,
    input: String,
    asr_model: String,
    llm_model: String,
    language: String,
    // Id du contexte de prompt (F15) ; `None` = contexte par défaut.
    context_id: Option<i64>,
    // F14 : section traitée (secondes, bornes absolues du fichier source).
    // `None`/valeur nulle = fichier complet (le pipeline borne à la sonde).
    section_start: Option<f64>,
    section_end: Option<f64>,
    // F9 : nombre d'intervenants demandé au moment de la transcription ;
    // `0` = auto (détecté par le clustering).
    diar_speakers: u8,
) -> Result<pipeline::PipelineOutput, String> {
    // F15 : résolution du contexte (nom pour la consignation, instructions
    // pour le prompt **LLM — le résumé**, jamais la transcription) avant le
    // pipeline. F20 : le contexte par défaut (aucun) est consigné **vide** —
    // c'est l'UI qui le traduit (« contexte par défaut » / « default
    // context »), pas un libellé FR figé dans la donnée.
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
    // F9 : le on/off se lit dans la config courante (comme le GPU — pas un
    // argument de commande) ; le nombre d'intervenants est un argument de
    // commande (demandé au moment de la transcription, 0 = auto).
    let diarize = state.config.lock().unwrap().diarize;
    // F17 : provider LLM distant — lu dans la config courante (comme le
    // GPU / la séparation) ; `None` = LLM local par défaut (100 % local).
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
    // F10 : résolution du device (auto-détection ; bascule CPU si le GPU
    // demandé est absent — C3 « GPU optionnel, CPU viable »).
    let dev = gpu::resolve(use_gpu);
    let input_copy = input.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        // F14 : section traitée — `None` = valeur par défaut (le pipeline
        // borne à la sonde : 0 = début, 0 = « tout » → fichier complet).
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

    // F7 : consignation automatique dans l'historique (SQLite).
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
            // F14 : la section traitée (bornes absolues du source).
            output.section_start,
            output.section_end,
        )
        .map_err(|e| format!("historique : {e}"))?;
    }

    Ok(output)
}

/// Re-résumé d'un enregistrement **sans re-transcrire** (F15/F16) : la
/// transcription stockée (`transcription_json`) est relue et seule l'étape
/// LLM est relancée, avec le contexte choisi. Un **nouvel** enregistrement est
/// consigné (même transcription, nouveau résumé) ; en cas d'erreur LLM,
/// aucun n'est créé (l'ancien reste intact).
///
/// Le contexte n'agit que sur le résumé — jamais sur la transcription.
#[tauri::command]
pub async fn re_summarize(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    // Id du contexte de prompt (F15) ; `None` = contexte par défaut.
    context_id: Option<i64>,
) -> Result<storage::HistoryRecord, String> {
    let rec = state
        .storage
        .lock()
        .unwrap()
        .get(id)
        .map_err(|e| format!("historique : {e}"))?;
    let transcription = transcription_from_record(&rec)?;
    // F15 : contexte (nom pour la consignation, instructions pour le prompt
    // LLM — le résumé, jamais la transcription). F20 : contexte par défaut
    // (aucun) consigné vide — traduit par l'UI, pas de libellé FR en donnée.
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
    // Modèle/temperature/langue/device : ceux de la config courante (F10 :
    // bascule CPU si le GPU demandé est absent) — F20 : la langue pilote le
    // prompt de résumé comme dans le pipeline.
    let (llm_model, temperature, language, use_gpu) = {
        let c = state.config.lock().unwrap();
        (c.llm_model.clone(), c.temperature, c.language.clone(), c.use_gpu)
    };
    // F17 : provider LLM distant (config courante) — `None` = LLM local.
    let llm_provider = state.config.lock().unwrap().llm_provider.clone();
    let dev = gpu::resolve(use_gpu);
    // Les valeurs consommées par la closure : la closure est `move` — on
    // prélève ce qu'elle utilise, et on garde `dev.name` pour la consignation.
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

    // Consignation : la transcription (texte + JSON) est reportée à
    // l'identique ; seul le résumé change.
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
            // F14 : la section de l'enregistrement d'origine est préservée
            // (le re-résumé ne re-tranche pas).
            rec.section_start,
            rec.section_end,
        )
        .map_err(|e| format!("historique : {e}"))?
    };
    // F19 : le nouveau résumé reste rangé dans le dossier de
    // l'enregistrement d'origine (s'il y en est un).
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

/// Transcription d'un enregistrement, relue pour un re-résumé : le JSON
/// stocké (texte + segments + langue) s'il est lisible, sinon le texte seul
/// (lignes antérieures à la migration — mêmes replis que `toOutput` côté
/// frontend).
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

/// Catalogue des modèles + état local + modèles hors catalogue (F18).
///
/// Le catalogue statique (models.rs) est complété par les modèles
/// téléchargés via URL (config `custom_models`) : ils apparaissent au
/// sélecteur et sont sélectionnables comme n'importe quel autre modèle.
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

/// F18 : Hugging Face — une URL `/blob/<rév>/<fichier>` sert la *page* du
/// fichier (HTML), le fichier brut est servi par `/resolve/<rév>/<fichier>`.
/// On normalise avant téléchargement (les liens copiés d'un navigateur sont
/// souvent en `/blob/`) — la détection est insensible à la casse, la
/// casse du repo est conservée.
fn hf_raw_url(url: &str) -> String {
    match url.to_ascii_lowercase().find("/blob/") {
        Some(pos) => format!("{}/resolve/", &url[..pos]),
        None => url.to_string(),
    }
}

/// F18 : un fichier modèle ne fait jamais quelques Ko — en dessous de ce
/// seuil, le téléchargement est une page web (ex. `/blob/` HF), pas un
/// modèle. Le plus petit modèle légitime du catalogue fait ~24 Mo (ONNX).
const MIN_MODEL_BYTES: u64 = 10 * 1024 * 1024;

/// F18 : téléchargement d'un modèle **hors catalogue** via une URL (mode
/// avancé). Le fichier est posé dans `models/` (même contrat que F11 —
/// `.part` + renommage atomique, annulation gérée) et le modèle est
/// **enregistré** (config `custom_models`) pour apparaître au sélecteur et
/// être sélectionnable.
///
/// `kind` : "asr" | "llm" | "diar" — la nature du modèle (pilote le nom de
/// fichier : `whisper-<id>.bin` / `llm-<id>.gguf` / `diar-<id>.onnx`).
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
    // `Ok` = téléchargé **ou** annulé : on n'enregistre que si le fichier est
    // bien là (une annulation n'enregistre rien).
    let _ = res?;
    let path = models::model_path(kind, &id);
    if !path.exists() {
        return Ok(());
    }
    // F18 : un fichier de quelques Ko est une page web (ex. une URL `/blob/`
    // qui aurait échappé), pas un modèle — refusé et retiré, pas
    // enregistré.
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

/// Téléchargement d'un modèle (F11, opt-in).
///
/// La progression est émise à l'événement `model-download-progress`.
/// Résout en `Ok` si téléchargé **ou annulé** ; `Err` si échec réseau/lecture.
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

/// Annule un téléchargement de modèle en cours (F11).
/// Retourne `true` s'il y avait un téléchargement à annuler.
#[tauri::command]
pub fn cancel_model_download(id: String) -> bool {
    models::cancel_download(&id)
}

/// Supprime un modèle local (F11) : le fichier est retiré de `models/`.
///
/// F18 : un modèle **hors catalogue** est reconnu via `custom_models`
/// (config) — la suppression retire aussi son enregistrement (sinon il
/// resterait « à télécharger » sans jamais l'avoir été). Le fichier est
/// retiré s'il est là : un modèle dont le fichier a disparu reste
/// supprimable, c'est l'enregistrement qui compte.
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

/// Historique des traitements (plus récents en premier).
#[tauri::command]
pub fn list_history(
    state: State<'_, AppState>,
    limit: Option<i64>,
) -> Result<Vec<storage::HistoryRecord>, String> {
    state.storage.lock().unwrap().list(limit.unwrap_or(50))
}

/// Enregistrement complet de l'historique (réouverture — F7).
#[tauri::command]
pub fn get_history(
    state: State<'_, AppState>,
    id: i64,
) -> Result<storage::HistoryRecord, String> {
    state.storage.lock().unwrap().get(id)
}

/// Recherche plein texte dans l'historique (F7).
#[tauri::command]
pub fn search_history(
    state: State<'_, AppState>,
    query: String,
) -> Result<Vec<storage::HistoryRecord>, String> {
    state.storage.lock().unwrap().search(&query)
}

/// Résultats déjà produits pour un fichier (F16) — plus récents en premier.
#[tauri::command]
pub fn history_for_file(
    state: State<'_, AppState>,
    file: String,
) -> Result<Vec<storage::HistoryRecord>, String> {
    state.storage.lock().unwrap().find_by_file(&file)
}

/// Supprime un enregistrement de l'historique (F7) ; erreur si introuvable.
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

/// Crée un dossier de rangement (F19) ; renvoie l'id de la ligne.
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

/// Dossiers de rangement (F19) + nombre d'enregistrements de chacun.
#[tauri::command]
pub fn list_folders(state: State<'_, AppState>) -> Result<Vec<storage::Folder>, String> {
    state.storage.lock().unwrap().list_folders()
}

/// Supprime un dossier (F19) ; ses résultats repassent « Sans dossier »
/// (jamais supprimés) ; erreur si introuvable.
#[tauri::command]
pub fn delete_folder(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    state
        .storage
        .lock()
        .unwrap()
        .delete_folder(id)
        .map_err(|e| format!("dossiers : {e}"))
}

/// Rangement (F19) : déplace un enregistrement vers un dossier, ou vers
/// « Sans dossier » (`folder_id = None`).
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

/// Rangement de groupe (F19) : tous les enregistrements d'un fichier
/// (même transcription) vers un dossier, ou « Sans dossier »
/// (`folder = None`) — atomique, le groupe n'est jamais partagé.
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

/// Enregistrements rangés dans un dossier (F19) — `folder = None` =
/// « Sans dossier ». Plus récents en premier.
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

/// Contextes de prompt (F15) — favoris d'abord.
#[tauri::command]
pub fn list_contexts(
    state: State<'_, AppState>,
) -> Result<Vec<storage::PromptContext>, String> {
    state.storage.lock().unwrap().list_contexts()
}

/// Crée (`id = None`) ou met à jour (`id = Some`) un contexte de prompt.
/// Renvoie l'id de la ligne.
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

/// Supprime un contexte de prompt (F15).
#[tauri::command]
pub fn delete_context(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    state
        .storage
        .lock()
        .unwrap()
        .delete_context(id)
        .map_err(|e| format!("contexte : {e}"))
}

/// Bascule le statut favori d'un contexte (F15).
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

/// Devices de calcul disponibles (F10) — CPU et GPU/iGPU détectés par
/// le ggml de whisper.cpp (lié dans l'app).
#[tauri::command]
pub fn list_devices() -> Vec<gpu::DeviceInfo> {
    gpu::list_devices()
}

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> Config {
    state.config.lock().unwrap().clone()
}

/// F8 : écrit un export au chemin choisi — le contenu (txt / md / srt /
/// json) est construit **côté frontend**, qui détient les données du
/// résultat affiché ; le Rust se charge uniquement de l'écriture du
/// fichier (la destination vient du dialog d'enregistrement natif,
/// `tauri-plugin-dialog`).
#[tauri::command]
pub fn save_export(path: String, content: String) -> Result<(), String> {
    std::fs::write(&path, content).map_err(|e| format!("écriture de l'export : {e}"))
}

/// F18 : `custom_models` est **propriétaire du backend** — seul
/// `download_custom_model` l'ajoute, seul `delete_model` le retire.
/// Le frontend étale une config qui peut être périmée (ex. un choix de
/// modèle posé après un téléchargement) : la config entrante est
/// enregistrée telle quelle, sauf ce champ, qui est reporté de l'état
/// courant.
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

    /// F18 : une `set_config` du frontend (qui étale une config périmée —
    /// ex. un choix de modèle posé après un téléchargement) ne doit pas
    /// effacer `custom_models` : le champ est reporté de l'état courant.
    #[test]
    fn set_config_preserves_custom_models() {
        let mut current = Config::default();
        current.custom_models.push(CustomModel {
            id: "custom".into(),
            kind: ModelKind::Llm,
            name: "Modèle custom".into(),
            size_mb: 1000,
        });
        // La config entrante (côté UI) ne le connaît pas : vide.
        let incoming = Config::default();
        let merged = merge_owned_custom_models(&current, incoming);
        assert_eq!(merged.custom_models.len(), 1);
        assert_eq!(merged.custom_models[0].id, "custom");
        // Le reste de la config entrante est pris tel quel.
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
            // F14 : section complète (0 / durée) — le re-résumé ne
            // re-tranche pas, il préserve ces bornes.
            section_start: 0.0,
            section_end: 42.0,
        }
    }

    /// Ligne post-migration : le JSON est relisible — texte, segments et
    /// langue reviennent tels quels (le re-résumé ne transcrit pas).
    #[test]
    fn record_json_roundtrips() {
        let json = r#"{"text":"T1. T2.","segments":[{"start":0.0,"end":1.5,"text":"T1."}],"language":"fr"}"#;
        let tr = transcription_from_record(&rec(Some(json))).expect("relecture");
        assert_eq!(tr.text, "T1. T2.");
        assert_eq!(tr.segments.len(), 1);
        assert_eq!(tr.segments[0].end, 1.5);
        assert_eq!(tr.language, "fr");
    }

    /// Ligne antérieure à la migration (pas de JSON) : repli sur le texte
    /// seul — le re-résumé reste possible (le prompt ne lit que le texte).
    #[test]
    fn record_without_json_falls_back_to_text() {
        let tr = transcription_from_record(&rec(None)).expect("replis texte seul");
        assert_eq!(tr.text, "Texte intégral de la rencontre.");
        assert!(tr.segments.is_empty());
        assert_eq!(tr.language, "");
    }

    /// JSON illisible : erreur explicite (pas de repli silencieux).
    #[test]
    fn record_corrupt_json_is_an_error() {
        assert!(transcription_from_record(&rec(Some("{pas du json"))).is_err());
    }
}
