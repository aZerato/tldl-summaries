//! Orchestration: probe → WAV 16 kHz → ASR → LLM → UI output.
//! (docs/architecture.md §5)

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{asr, config::LlmProvider, diar, llm, media};

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// "probe" | "convert" | "asr" | "diar" | "llm" | "done"
    pub step: String,
    /// Position (seconds for convert/asr, tokens for llm, 0 otherwise)
    pub position: f64,
    /// Duration/total in the same unit
    pub total: f64,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PipelineOutput {
    pub transcription: asr::Transcription,
    pub summary_markdown: String,
    /// `Some` if the summary is unavailable (LLM model absent — F4).
    pub summary_error: Option<String>,
    pub asr_model: String,
    pub llm_model: String,
    /// Device used (F10): e.g. "CPU", "NVIDIA …".
    pub device: String,
    /// Fallback note (F10): `Some` if GPU requested but absent.
    pub device_note: Option<String>,
    /// Source file path (F13): read in the result page player (Tauri
    /// asset protocol).
    pub file: String,
    /// Duration of the **source file** (probe) — not the section's.
    pub duration_secs: f64,
    /// F14: start of the processed section, in the source file (s).
    /// `0` if the whole file was processed.
    pub section_start: f64,
    /// F14: end of the processed section, in the source file (s).
    /// `= duration_secs` if the whole file was processed.
    pub section_end: f64,
    /// F9: diarization degradation note — `Some` if the speakers are
    /// unavailable (model/ONNX Runtime absent — same pattern as the
    /// unavailable summary).
    pub diar_error: Option<String>,
}

pub struct PipelineOptions {
    pub asr_model: String,
    pub llm_model: String,
    pub language: String,
    pub temperature: f32,
    /// Resolved GPU (F10): `true` if the GPU is actually used.
    pub use_gpu: bool,
    /// LLM (F10): `-1` = GPU (all layers), `0` = CPU.
    pub n_gpu_layers: i32,
    /// Name of the resolved device (F10): e.g. "CPU", "NVIDIA …".
    pub device: String,
    /// Fallback note (F10): `Some` if GPU requested but absent.
    pub device_note: Option<String>,
    /// User prompt context (F15) — only affects the **LLM summary** (the
    /// transcription stays faithful to the audio); empty = "meeting"
    /// context.
    pub context_instructions: String,
    /// F14: processed section — **absolute** bounds in the source file
    /// (seconds). `section_start = 0` and `section_end` = total duration =
    /// whole file.
    pub section_start: f64,
    pub section_end: f64,
    /// F9: speaker separation enabled (Settings "Separation").
    pub diarize: bool,
    /// F9: forced speaker count; `0` = auto (detected).
    pub diar_speakers: u8,
    /// F17: remote LLM provider (OpenAI-compatible) — `None` = local LLM
    /// (llama.cpp) by default. Opt-in "at your own risk" (the summary
    /// transits over the network).
    pub llm_provider: Option<LlmProvider>,
}

/// Runs the full pipeline. `progress` is called at each step.
pub fn run(
    input: &str,
    opts: &PipelineOptions,
    progress: &mut dyn FnMut(&Progress),
) -> Result<PipelineOutput, String> {
    progress(&Progress {
        step: "probe".into(),
        position: 0.0,
        total: 0.0,
    });

    // 1) Media probe (format, duration, tracks).
    let info = media::probe(input).map_err(|e| format!("sonde média : {e}"))?;
    if !info.has_audio {
        return Err("aucune piste audio détectée dans ce fichier".into());
    }

    // F14: processed section — absolute bounds in the source, clamped to
    // the probed duration. Null / out-of-bounds values = "whole file"
    // fallback.
    let (section_start, section_end) =
        effective_section(opts.section_start, opts.section_end, info.duration_secs)
            .ok_or_else(|| "section vide : le début doit précéder la fin".to_string())?;

    // 2) → 4) under a temp folder, cleaned up systematically (C1/C4).
    let work = temp_dir()?;
    let wav = work.join("audio-16k.wav");
    let res = run_inner(input, &wav, info, opts, section_start, section_end, progress);
    let _ = std::fs::remove_dir_all(&work);
    res
}

/// F14: clamps the requested section to the file bounds and validates that
/// it is non-empty. `end = 0` is the **"whole" sentinel** (end = file
/// duration); `start = 0` = start of file. Returns clamped `(start, end)`,
/// or `None` if the section is empty / incoherent (end ≤ start).
fn effective_section(start: f64, end: f64, duration: f64) -> Option<(f64, f64)> {
    let s = start.clamp(0.0, duration);
    let e = if end <= 0.0 {
        duration
    } else {
        end.clamp(0.0, duration)
    };
    if e <= s {
        return None;
    }
    Some((s, e))
}

fn run_inner(
    input: &str,
    wav: &std::path::Path,
    info: media::MediaInfo,
    opts: &PipelineOptions,
    section_start: f64,
    section_end: f64,
    progress: &mut dyn FnMut(&Progress),
) -> Result<PipelineOutput, String> {
    // 2) WAV PCM 16 kHz mono conversion — the **section** [start, end] only
    //    (C5: video → audio in the app; F14: section work).
    let section_dur = section_end - section_start;
    progress(&Progress {
        step: "convert".into(),
        position: 0.0,
        total: section_dur,
    });
    media::to_wav_16k(std::path::Path::new(input), wav, section_start, section_end)
        .map_err(|e| format!("conversion WAV : {e}"))?;
    progress(&Progress {
        step: "convert".into(),
        position: section_dur,
        total: section_dur,
    });

    // 3) Transcription (whisper.cpp) — the WAV carries **the section**, so
    //    the emitted timestamps are relative to the section (0-based). We
    //    shift them by `section_start` so they stay **aligned on the
    //    source file**: the result page player (F13, which reads the
    //    source) jumps to the right spot with no modification.
    let mut tr = asr::transcribe(
        wav,
        &asr::AsrConfig {
            model: opts.asr_model.clone(),
            language: opts.language.clone(),
        },
        opts.use_gpu,
        &mut |pos, dur| {
            progress(&Progress {
                step: "asr".into(),
                position: pos,
                total: dur,
            });
        },
    )
    .map_err(|e| format!("ASR : {e}"))?;
    // 3b) F9: diarization — **before** the section offset (the WAV carries
    //     the section: 0-based bounds), on the same WAV as the ASR.
    let (speakers, diar_error) = if opts.diarize {
        let bounds: Vec<(f64, f64)> =
            tr.segments.iter().map(|s| (s.start, s.end)).collect();
        let (sp, err) = run_diarization(wav, &bounds, opts, progress);
        (sp, err)
    } else {
        (Vec::new(), None)
    };
    for (seg, sp) in tr.segments.iter_mut().zip(speakers) {
        seg.speaker = sp;
        seg.start += section_start;
        seg.end += section_start;
    }

    // 4) Summary (F4) — local LLM (llama.cpp) **or** remote provider (F17).
    //    Graceful degradation if the local model is absent: the
    //    transcription stays usable (each model is independent and
    //    opt-in).
    let llm_model_out = match &opts.llm_provider {
        // F17: it is the **provider-side** model that produces the summary.
        Some(p) => p.model.clone(),
        None => opts.llm_model.clone(),
    };
    let (summary_markdown, summary_error) = match &opts.llm_provider {
        // F17: remote provider (OpenAI-compatible) — opt-in "at your own
        // risk" (prompt + summary transit over the network). No local file:
        // an error (network, HTTP, empty response) goes to the banner, same
        // pattern as the absent LLM (F4).
        Some(p) => {
            let cfg = llm::LlmConfig {
                model: p.model.clone(),
                temperature: opts.temperature,
                max_tokens: 1024,
                provider: Some(p.clone()),
            };
            let r = llm::summarize(&tr, &cfg, &opts.context_instructions, &opts.language, opts.n_gpu_layers, &mut |pos, max| {
                progress(&Progress {
                    step: "llm".into(),
                    position: pos as f64,
                    total: max as f64,
                });
            });
            match r {
                Ok(md) => (md, None),
                Err(e) => (String::new(), Some(e)),
            }
        }
        // Local LLM (llama.cpp) — default (100% local).
        None => {
            if !crate::models::model_path(crate::models::ModelKind::Llm, &opts.llm_model)
                .exists()
            {
                (
                    String::new(),
                    Some(format!(
                        "Modèle LLM « {} » introuvable — résumé indisponible. \
                         Déposez le GGUF dans models/.",
                        opts.llm_model
                    )),
                )
            } else {
                // Graceful degradation: an LLM error (load, context
                // overflow, corrupt GGUF) must not lose the transcription —
                // the summary goes to the banner.
                let cfg = llm::LlmConfig {
                    model: opts.llm_model.clone(),
                    temperature: opts.temperature,
                    max_tokens: 1024,
                    provider: None,
                };
                let r = llm::summarize(&tr, &cfg, &opts.context_instructions, &opts.language, opts.n_gpu_layers, &mut |pos, max| {
                    progress(&Progress {
                        step: "llm".into(),
                        position: pos as f64,
                        total: max as f64,
                    });
                });
                match r {
                    Ok(md) => (md, None),
                    Err(e) => (String::new(), Some(e)),
                }
            }
        }
    };

    progress(&Progress {
        step: "done".into(),
        position: 1.0,
        total: 1.0,
    });

    Ok(PipelineOutput {
        transcription: tr,
        summary_markdown,
        summary_error,
        asr_model: opts.asr_model.clone(),
        // F17: the reported model is the one that produced the summary —
        // the provider's id if active, otherwise the local id.
        llm_model: llm_model_out,
        device: opts.device.clone(),
        device_note: opts.device_note.clone(),
        file: input.to_string(),
        duration_secs: info.duration_secs,
        section_start,
        section_end,
        diar_error,
    })
}

/// F9: diarization of the transcription — `None` if not enabled (handled
/// by the caller). Otherwise: reads the WAV samples (the **section**),
/// ONNX embeddings + clustering in Rust, majority of windows per segment.
///
/// Graceful degradation (F9, same pattern as the absent LLM — F4): model
/// absent (F11 opt-in), ONNX Runtime unavailable or inference failing →
/// no speaker, no impact on transcription or summary; the reason is
/// returned (`diar_error`) for the result page banner.
fn run_diarization(
    wav: &std::path::Path,
    bounds: &[(f64, f64)],
    opts: &PipelineOptions,
    progress: &mut dyn FnMut(&Progress),
) -> (Vec<Option<String>>, Option<String>) {
    let model = crate::models::model_path(
        crate::models::ModelKind::Diar,
        "wespeaker-ecapa-tdnn512",
    );
    if !model.exists() {
        return (
            vec![None; bounds.len()],
            Some(
                "Modèle d'intervenants introuvable — séparation désactivée pour \
                 ce passage. Téléchargez-le (page Configuration) ou déposez \
                 le .onnx dans models/."
                    .to_string(),
            ),
        );
    }
    let (samples, _) = match asr::read_wav(wav) {
        Ok(sw) => sw,
        Err(e) => {
            return (
                vec![None; bounds.len()],
                Some(format!("WAV illisible pour la diarisation : {e}")),
            )
        }
    };
    let mut d = match diar::Diarizer::load(&model) {
        Ok(d) => d,
        Err(e) => return (vec![None; bounds.len()], Some(e)),
    };
    // F9: 0 = auto (the count is **detected** — trough of the merge curve +
    // collapse, `diar::auto_k`); N = forcing: exactly N clusters (the
    // user's explicit choice prevails).
    let mode = if opts.diar_speakers == 0 {
        diar::ClusterMode::Auto
    } else {
        diar::ClusterMode::Count {
            n: opts.diar_speakers as u32,
        }
    };
    progress(&Progress {
        step: "diar".into(),
        position: 0.0,
        total: 1.0,
    });
    match d.run(&samples, bounds, &mode, &mut |done, total| {
        progress(&Progress {
            step: "diar".into(),
            position: done as f64,
            total: total as f64,
        });
    }) {
        Ok(s) => (s, None),
        Err(e) => (vec![None; bounds.len()], Some(e)),
    }
}

/// Re-summary without re-transcription (F15/F16): only the **LLM** step is
/// re-run, on an existing transcription (reused as-is — no probe, no
/// conversion, no ASR).
///
/// `context_instructions`: prompt context (F15) — only affects the
/// summary, never the transcription. `language`: auto / fr / en —
/// drives the summary prompt (F20), as in `run`. `n_gpu_layers`: GPU
/// offload (F10).
/// `progress`: receives the "llm" then "done" steps (same protocol as
/// `run` — the import progress bar uses it).
pub fn re_summary(
    transcription: &asr::Transcription,
    llm_model: &str,
    temperature: f32,
    context_instructions: &str,
    language: &str,
    n_gpu_layers: i32,
    // F17: remote LLM provider — `None` = local LLM (llama.cpp).
    llm_provider: Option<&LlmProvider>,
    progress: &mut dyn FnMut(&Progress),
) -> Result<String, String> {
    progress(&Progress {
        step: "llm".into(),
        position: 0.0,
        total: 0.0,
    });
    // The summary is the only product here: an LLM error (model absent,
    // load, crash, network) is returned as-is — no fallback possible (the
    // original transcription stays intact in the history).
    let (model, provider) = match llm_provider {
        Some(p) => (p.model.clone(), Some(p.clone())),
        None => (llm_model.to_string(), None),
    };
    let cfg = llm::LlmConfig {
        model,
        temperature,
        max_tokens: 1024,
        provider,
    };
    let r = llm::summarize(
        transcription,
        &cfg,
        context_instructions,
        language,
        n_gpu_layers,
        &mut |pos, max| {
            progress(&Progress {
                step: "llm".into(),
                position: pos as f64,
                total: max as f64,
            });
        },
    );
    progress(&Progress {
        step: "done".into(),
        position: 1.0,
        total: 1.0,
    });
    r
}

#[cfg(test)]
mod e2e {
    use super::*;

    /// E2E F3: full pipeline (probe → WAV → whisper → LLM-gated).
    ///
    /// Requires `TLDL_E2E_INPUT` (media file); otherwise ignored.
    /// `TLDL_FFMPEG_DIR` for the bundled FFmpeg.
    #[test]
    fn pipeline_e2e() {
        let input = std::env::var("TLDL_E2E_INPUT").unwrap_or_default();
        if input.is_empty() || !std::path::Path::new(&input).exists() {
            eprintln!("skip : TLDL_E2E_INPUT absent");
            return;
        }
        let mut progress = move |_: &Progress| {};
        let out = run(
            &input,
            &PipelineOptions {
                asr_model: "small".into(),
                llm_model: "qwen25-7b-q4".into(),
                language: "auto".into(),
                temperature: 0.3,
                use_gpu: false,
                n_gpu_layers: 0,
                device: "CPU".into(),
                device_note: None,
                context_instructions: String::new(),
                section_start: 0.0,
                section_end: 0.0,
                // F9: inactive here — no speaker model expected.
                diarize: false,
                diar_speakers: 0,
                // F17: local LLM here (the remote provider is UI opt-in).
                llm_provider: None,
            },
            &mut progress,
        );
        match out {
            Ok(o) => {
                assert!(
                    o.summary_error.is_some(),
                    "LLM absent : summary_error attendu (dégradation gracie)"
                );
                assert!(
                    !o.transcription.segments.is_empty(),
                    "aucun segment produit"
                );
                eprintln!(
                    "OK langue={:?} segments={} texte={:?}",
                    o.transcription.language,
                    o.transcription.segments.len(),
                    o.transcription.text
                );
            }
            Err(e) => panic!("pipeline : {e}"),
        }
    }
}

#[cfg(test)]
mod serde_tests {
    use super::*;

    /// Wire contract: the types returned to the frontend are written in
    /// `camelCase` (Tauri only converts command arguments, not the
    /// returns). The frontend reads `summaryMarkdown`, `durationSecs`, … —
    /// not the snake_case fields.
    #[test]
    fn pipeline_output_keys_are_camel_case() {
        let out = PipelineOutput {
            transcription: asr::Transcription {
                text: "t".into(),
                segments: vec![asr::Segment {
                    start: 0.0,
                    end: 1.0,
                    text: "x".into(),
                    speaker: Some("Intervenante 1".into()),
                }],
                language: "fr".into(),
            },
            summary_markdown: "s".into(),
            summary_error: None,
            asr_model: "small".into(),
            llm_model: "qwen25-1.5b-q4".into(),
            device: "CPU".into(),
            device_note: None,
            file: "media.wav".into(),
            duration_secs: 42.0,
            section_start: 0.0,
            section_end: 42.0,
            diar_error: None,
        };
        let v = serde_json::to_value(&out).unwrap();
        assert_eq!(v["summaryMarkdown"], "s");
        assert_eq!(v["summaryError"], serde_json::Value::Null);
        assert_eq!(v["asrModel"], "small");
        assert_eq!(v["llmModel"], "qwen25-1.5b-q4");
        assert_eq!(v["device"], "CPU");
        assert_eq!(v["deviceNote"], serde_json::Value::Null);
        assert_eq!(v["file"], "media.wav");
        assert_eq!(v["durationSecs"], 42.0);
        // F14: the section is indeed written on the wire in camelCase.
        assert_eq!(v["sectionStart"], 0.0);
        assert_eq!(v["sectionEnd"], 42.0);
        // F9: the segment's speaker goes on the wire in camelCase, and so
        // does the degradation note.
        assert_eq!(
            v["transcription"]["segments"][0]["speaker"],
            "Intervenante 1"
        );
        assert_eq!(v["diarError"], serde_json::Value::Null);
        // The snake_case fields must not appear on the wire.
        for k in [
            "summary_markdown",
            "summary_error",
            "asr_model",
            "llm_model",
            "device_note",
            "duration_secs",
            "section_start",
            "section_end",
            "diar_error",
            "speaker",
        ] {
            assert!(
                v.get(k).is_none(),
                "clé snake_case {k} trouvée au fil (le frontend lit du camelCase)"
            );
        }
    }
}

#[cfg(test)]
mod section_tests {
    use super::*;

    /// F14: the requested section is clamped to the file duration and
    /// validated (non-empty). `0`/`0` = "whole" → whole-file fallback.
    #[test]
    fn effective_section_bounds_and_validates() {
        // Whole file (null values).
        assert_eq!(effective_section(0.0, 0.0, 100.0), Some((0.0, 100.0)));
        // Regular section.
        assert_eq!(effective_section(30.0, 60.0, 100.0), Some((30.0, 60.0)));
        // Section that overruns the end of the file: clamped to the duration.
        assert_eq!(effective_section(30.0, 500.0, 100.0), Some((30.0, 100.0)));
        // Negative start: clamped to 0.
        assert_eq!(effective_section(-5.0, 60.0, 100.0), Some((0.0, 60.0)));
        // Empty section (end ≤ start): refused.
        assert_eq!(effective_section(60.0, 30.0, 100.0), None);
        assert_eq!(effective_section(30.0, 30.0, 100.0), None);
        // File of duration 0: any section is empty.
        assert_eq!(effective_section(0.0, 0.0, 0.0), None);
    }

    /// F14: the segments (relative to the section, 0-based) are offset by
    /// `start` to stay aligned on the source file.
    #[test]
    fn segments_are_offset_by_section_start() {
        let mut tr = asr::Transcription {
            text: "t".into(),
            segments: vec![
                asr::Segment { start: 0.0, end: 5.0, text: "a".into(), speaker: None },
                asr::Segment { start: 10.0, end: 12.0, text: "b".into(), speaker: None },
            ],
            language: "fr".into(),
        };
        let start = 30.0;
        for seg in &mut tr.segments {
            seg.start += start;
            seg.end += start;
        }
        assert_eq!(tr.segments[0].start, 30.0);
        assert_eq!(tr.segments[0].end, 35.0);
        assert_eq!(tr.segments[1].start, 40.0);
        assert_eq!(tr.segments[1].end, 42.0);
    }
}

/// Working temp folder (intermediate WAV), erased at the end.
fn temp_dir() -> Result<PathBuf, String> {
    let id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("tldl-summaries-{id}"));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}
