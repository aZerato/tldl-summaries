//! ASR — transcription (whisper.cpp, ADR-002).
//!
//! Wiring: C++ shim (`c/tldl_whisper_shim.cpp`) + static `whisper` and `ggml`
//! libs compiled by CMake in `build.rs`.
//!
//! Input audio: WAV PCM s16 16 kHz mono, produced by `media::to_wav_16k`.

use serde::{Deserialize, Serialize};
use std::os::raw::{c_char, c_int};
use std::path::Path;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    /// Segment start, in seconds
    pub start: f64,
    /// Segment end, in seconds
    pub end: f64,
    pub text: String,
    /// F9: speaker of the segment ("Speaker 1", …) — diarization.
    /// `None` if separation is disabled or unavailable (model absent);
    /// the field is absent from the JSON in that case (no migration: earlier
    /// rows re-read via `#[serde(default)]`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker: Option<String>,
}

// `Deserialize`: the transcription is re-read from `records.transcription_json`
// for a re-summary without re-transcription (F15/F16 — `commands::re_summarize`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transcription {
    /// Full text (concatenated segments)
    pub text: String,
    /// Timestamped segments
    pub segments: Vec<Segment>,
    /// Detected language (ISO code, "fr", "en", ...)
    pub language: String,
}

#[derive(Debug, Clone)]
pub struct AsrConfig {
    /// Model identifier (catalog: models.rs)
    pub model: String,
    /// "auto" | "fr" | ...
    pub language: String,
}

mod ffi {
    use std::os::raw::{c_char, c_int};

    /// Opaque handle (C shim side). The `u8` field (non-empty) is required:
    /// a ZST is not FFI-safe — the type only exists behind
    /// `*mut`/`*const TldlWhisper` (never dereferenced by value).
    #[repr(transparent)]
    pub struct TldlWhisper(u8);

    // Linking via `#[link]` (and not `build.rs`): the build script directives
    // would apply to *all* targets of the package, and the `tldl-llm` binary
    // would then inherit whisper.cpp's ggml 0.29.0 — but its `ggml_*` symbols
    // must be resolved against llama.cpp's ggml (see `src/tldl_llm_bin.rs`).
    // Order: shim → whisper → ggml.
    #[link(name = "tldl_whisper_shim", kind = "static")]
    #[link(name = "whisper", kind = "static")]
    #[link(name = "ggml", kind = "static")]
    #[link(name = "ggml-base", kind = "static")]
    #[link(name = "ggml-cpu", kind = "static")]
    extern "C" {
        pub fn tldl_whisper_init(
            model_path: *const c_char,
            use_gpu: c_int,
            n_threads: c_int,
        ) -> *const TldlWhisper;
        pub fn tldl_whisper_free(w: *const TldlWhisper);
        pub fn tldl_whisper_transcribe_s16(
            w: *const TldlWhisper,
            samples: *const i16,
            n_samples: c_int,
            language: *const c_char,
        ) -> c_int;
        pub fn tldl_whisper_get_progress() -> c_int;
        pub fn tldl_whisper_n_segments(w: *const TldlWhisper) -> c_int;
        pub fn tldl_whisper_get_segment_time(
            w: *const TldlWhisper,
            i: c_int,
            t0_cs: *mut i64,
            t1_cs: *mut i64,
        );
        pub fn tldl_whisper_get_segment_text(
            w: *const TldlWhisper,
            i: c_int,
            buf: *mut c_char,
            buf_len: c_int,
        ) -> c_int;
        pub fn tldl_whisper_lang_str(w: *const TldlWhisper, buf: *mut c_char, buf_len: c_int) -> c_int;
        // Last C++ exception caught at the FFI boundary (the shim is C++ to
        // `try/catch` whisper.cpp/ggml exceptions — else a hard `0xC000001D`
        // crash). Read after a NULL init / a -1 transcribe to surface the
        // *message* to the UI instead of a silent crash.
        pub fn tldl_whisper_last_error(buf: *mut c_char, buf_len: c_int) -> c_int;
    }
}
use ffi::TldlWhisper;

// F10: GPU backend archives (whisper.cpp), linked only if the build compiled
// them in (`TLDL_GPU` variable — see build.rs). The `ggml` registry here
// references them (`GGML_USE_*`): the archive must follow `ggml`/`ggml-base`
// in link order, hence *after* `ffi`. A `#[link]` on a *module* is ignored
// by rustc (`unused_attributes` warning) — it only applies to `extern`
// blocks, hence the empty blocks here.
#[cfg(tldl_gpu_cuda)]
#[link(name = "ggml-cuda", kind = "static")]
extern "C" {}
// CUDA import libs (cudart / cublas): referenced by the objects of
// `ggml-cuda`. The toolkit's `lib` folder is placed by build.rs
// (`rustc-link-search`). The `kind` is OS-dependent: on *Windows* the
// toolkit ships the *import* libs (`cudart.lib`/`cublas.lib` in
// `lib/x64`) — a `static` link finds them; on *GNU* it ships the *shared*
// libs (`libcudart.so`/`libcublas.so` in `lib64`) — a `dylib` link emits
// `-lcudart`/`-lcublas`, which find the `.so` (a `static` link would look
// for the absent `libcudart.a`/`libcublas.a`). No `cuda` (driver) link:
// `GGML_CUDA_NO_VMM=ON` (build.rs) keeps `ggml-cuda` off the CUDA driver
// API — a hard import of the driver would break load on GPU-less machines
// (C3); the driver is dlopen'd by cublas/cudart at first use.
// `cublasLt` is NOT linked: `ggml-cuda` references only `cublas` symbols
// (`cublasGemmEx`/`cublasSgemm`/…); `libcublas.so`/`cublas64_12.dll`
// carries a load-time dep on `cublasLt`, which the installers satisfy by
// bundling `libcublasLt.so.12`/`cublasLt64_12.dll` (the staging step).
#[cfg(all(tldl_gpu_cuda, target_os = "windows"))]
#[link(name = "cudart", kind = "static")]
extern "C" {}
#[cfg(all(tldl_gpu_cuda, target_os = "windows"))]
#[link(name = "cublas", kind = "static")]
extern "C" {}
#[cfg(all(tldl_gpu_cuda, not(target_os = "windows")))]
#[link(name = "cudart", kind = "dylib")]
extern "C" {}
#[cfg(all(tldl_gpu_cuda, not(target_os = "windows")))]
#[link(name = "cublas", kind = "dylib")]
extern "C" {}
#[cfg(tldl_gpu_vulkan)]
#[link(name = "ggml-vulkan", kind = "static")]
extern "C" {}
// Vulkan *loader*: the `ggml-vulkan` archive references the `vk*`
// API; the *static* archive propagates none of it, and the build
// script's `dylib=vulkan` does not reach *every* link line (only
// in-source `#[link]` is guaranteed — cf. the Metal `#[link]`s below).
// The name is OS-dependent (cf. `cudart`/`cublas` above): the SDK
// ships the *import* lib as `vulkan-1.lib` (the loader's DLL is
// `vulkan-1.dll`) — MSVC `dylib` + `vulkan-1` resolves `vulkan-1.lib`;
// on GNU it is `libvulkan.so` via `-lvulkan`. The `tldl-llm` binary
// carries its own copy (cf. `src/tldl_llm_bin.rs`).
#[cfg(all(tldl_gpu_vulkan, target_os = "windows"))]
#[link(name = "vulkan-1", kind = "dylib")]
extern "C" {}
#[cfg(all(tldl_gpu_vulkan, not(target_os = "windows")))]
#[link(name = "vulkan", kind = "dylib")]
extern "C" {}
#[cfg(tldl_gpu_metal)]
#[link(name = "ggml-metal", kind = "static")]
extern "C" {}
// Metal + ObjC runtime: `ggml-metal`'s `.m` objects reference the
// Metal/MetalKit/Foundation frameworks (`_MTLCopyAllDevices`,
// `MTLCreateSystemDefaultDevice`, …) AND the ObjC runtime
// (`_objc_retain`/`_objc_msgSend`/…) — clang does not auto-link `libobjc`
// outside Xcode, and the *static* archive propagates none of it. Carried
// HERE, *after* `ggml-metal` (link order: the archive, then its dylib deps)
// — the working in-source pattern (cf. `cudart`/`cublas` above); the build
// script's `framework=`/`dylib=objc` are a double measure. Default `dylib`
// kind → `-lobjc` → `libobjc.A.dylib` (macOS-shipped).
#[cfg(tldl_gpu_metal)]
#[link(name = "objc")]
extern "C" {}
#[cfg(tldl_gpu_metal)]
#[link(name = "Foundation", kind = "framework")]
extern "C" {}
#[cfg(tldl_gpu_metal)]
#[link(name = "Metal", kind = "framework")]
extern "C" {}
#[cfg(tldl_gpu_metal)]
#[link(name = "MetalKit", kind = "framework")]
extern "C" {}

/// Whisper engine (RAII handle; the C++ is freed on drop).
struct Engine {
    ptr: *const TldlWhisper,
}

impl Engine {
    /// Reads the last C++ exception caught at the FFI boundary ("" if none).
    /// The shim is C++ so it can `try/catch` whisper.cpp/ggml exceptions
    /// (else an uncaught one unwinds across the FFI → a hard `0xC000001D`
    /// crash); this surfaces the *message* to the UI instead.
    fn last_error() -> String {
        let mut buf = vec![0u8; 1024];
        let len = unsafe {
            ffi::tldl_whisper_last_error(buf.as_mut_ptr() as *mut c_char, buf.len() as c_int)
        };
        if len <= 0 {
            return String::new();
        }
        String::from_utf8_lossy(&buf[..(len as usize).min(buf.len())]).trim().to_string()
    }

    fn load(model: &Path, use_gpu: bool) -> Result<Self, String> {
        // Nul-terminated path: the C side expects a `char*`, not a slice.
        let cpath = std::ffi::CString::new(model.to_string_lossy().into_owned())
            .map_err(|e| format!("chemin du modèle invalide : {e}"))?;
        let ptr = unsafe {
            ffi::tldl_whisper_init(cpath.as_ptr(), use_gpu as c_int, 0)
        };
        if ptr.is_null() {
            // A C++ exception was caught at the FFI boundary (or a load
            // failure): surface the *message* (else a hard `0xC000001D`
            // crash) — it tells the root cause (bad/corrupt model, GPU
            // device init, OOM).
            let e = Self::last_error();
            let detail = if e.is_empty() { String::new() } else { format!(" ({e})") };
            return Err(format!(
                "whisper : chargement du modèle impossible — {}{}",
                model.display(),
                detail
            ));
        }
        Ok(Self { ptr })
    }

    /// Runs the transcription (blocking — call on a dedicated thread).
    fn transcribe(&self, samples: &[i16], language: &str) -> Result<(), String> {
        // whisper_full() counts samples in int32: ~41 h at 16 kHz.
        if samples.len() > i32::MAX as usize {
            return Err("audio trop longue pour une passe unique (> 41 h) — \
                         le morcellement est post-MVP"
                .into());
        }
        // Nul-terminated language (the C side expects a `char*`).
        let clang = std::ffi::CString::new(language.to_string())
            .map_err(|e| format!("langue invalide : {e}"))?;
        let code = unsafe {
            ffi::tldl_whisper_transcribe_s16(
                self.ptr,
                samples.as_ptr(),
                samples.len() as c_int,
                clang.as_ptr(),
            )
        };
        if code != 0 {
            // A C++ exception was caught at the FFI boundary (decode OOM /
            // tokenization / …): surface the *message* (else a hard crash).
            let e = Self::last_error();
            return Err(if e.is_empty() {
                format!("whisper_full a échoué (code {code})")
            } else {
                format!("whisper_full a échoué (code {code}) : {e}")
            });
        }
        Ok(())
    }

    /// Segments + language + full text, once `transcribe` is done.
    fn segments(&self) -> Result<(Vec<Segment>, String, String), String> {
        let n = unsafe { ffi::tldl_whisper_n_segments(self.ptr) };
        if n < 0 {
            return Err("whisper n'a produit aucun segment (audio vide ?)".into());
        }
        let mut segments = Vec::with_capacity(n as usize);
        let mut full = String::new();
        for i in 0..n {
            let (t0, t1) = {
                let mut a: i64 = 0;
                let mut b: i64 = 0;
                unsafe {
                    ffi::tldl_whisper_get_segment_time(self.ptr, i, &mut a, &mut b)
                }
                (a, b)
            };
            let mut buf = vec![0u8; 8192];
            let len = unsafe {
                ffi::tldl_whisper_get_segment_text(
                    self.ptr,
                    i,
                    buf.as_mut_ptr() as *mut c_char,
                    buf.len() as c_int,
                )
            };
            if len < 0 {
                return Err("lecture du segment impossible".into());
            }
            let text = String::from_utf8_lossy(&buf[..len as usize]).trim().to_string();
            if !text.is_empty() {
                if !full.is_empty() {
                    full.push(' ');
                }
                full.push_str(&text);
            }
            segments.push(Segment {
                start: t0 as f64 / 100.0,
                end: t1 as f64 / 100.0,
                text,
                speaker: None,
            });
        }

        let mut lang = [0u8; 16];
        let ll = unsafe {
            ffi::tldl_whisper_lang_str(
                self.ptr,
                lang.as_mut_ptr() as *mut c_char,
                lang.len() as c_int,
            )
        };
        let language = if ll > 0 {
            String::from_utf8_lossy(&lang[..ll as usize]).to_string()
        } else {
            "auto".to_string()
        };
        Ok((segments, language, full.trim().to_string()))
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        unsafe { ffi::tldl_whisper_free(self.ptr) }
    }
}

/// Transcribes a WAV PCM s16 16 kHz mono.
///
/// `progress` is called periodically with (position, duration) in seconds;
/// the transcription itself runs on a dedicated thread (whisper_full is
/// blocking), progress is read via the shim's global variable.
pub fn transcribe(
    wav: &Path,
    cfg: &AsrConfig,
    use_gpu: bool,
    progress: &mut dyn FnMut(f64, f64),
) -> Result<Transcription, String> {
    let model_path = crate::models::model_path(crate::models::ModelKind::Asr, &cfg.model);
    if !model_path.exists() {
        return Err(format!(
            "modèle ASR introuvable : {} — déposez le fichier .bin dans \
             models/",
            model_path.display()
        ));
    }
    let (samples, rate) = read_wav(wav)
        .map_err(|e| format!("WAV illisible ({}) : {e}", wav.display()))?;
    if rate != 16_000 {
        return Err(format!(
            "fréquence d'échantillonnage non prise en charge : {rate} Hz (16000 attendu)"
        ));
    }
    let dur = samples.len() as f64 / 16_000.0;

    let (tx, rx) = mpsc::channel();
    let worker_language = cfg.language.clone();
    let worker = thread::spawn(move || {
        let res = run(&model_path, samples, &worker_language, use_gpu);
        let _ = tx.send(res);
    });

    loop {
        let p = unsafe { ffi::tldl_whisper_get_progress() };
        let p = if p < 0 { 0 } else if p > 100 { 100 } else { p };
        progress(dur * p as f64 / 100.0, dur);
        match rx.try_recv() {
            Ok(r) => {
                let _ = worker.join();
                return r;
            }
            Err(mpsc::TryRecvError::Empty) => {
                thread::sleep(Duration::from_millis(100));
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                let _ = worker.join();
                return Err("thread ASR interrompu".into());
            }
        }
    }
}

/// Model load + transcription + reading the segments.
fn run(
    model: &Path,
    samples: Vec<i16>,
    language: &str,
    use_gpu: bool,
) -> Result<Transcription, String> {
    let engine = Engine::load(model, use_gpu)?;
    engine.transcribe(&samples, language)?;
    let (segments, language, text) = engine.segments()?;
    Ok(Transcription {
        text,
        segments,
        language,
    })
}

/// Reads a RIFF WAV file: returns (s16 LE samples, Hz rate).
/// Constraint: PCM 16-bit mono (otherwise error). Public: the pipeline
/// re-reads the WAV for diarization (F9), on the same samples.
pub fn read_wav(path: &Path) -> Result<(Vec<i16>, u32), String> {
    let b = std::fs::read(path).map_err(|e| e.to_string())?;
    if b.len() < 44 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err("fichier non WAV (en-tête RIFF/WAVE manquant)".into());
    }
    let mut pos: usize = 12;
    let mut rate: u32 = 0;
    let mut fmt_ok = false;
    loop {
        if pos + 8 > b.len() {
            break;
        }
        let cid = &b[pos..pos + 4];
        let csz = u32::from_le_bytes([b[pos + 4], b[pos + 5], b[pos + 6], b[pos + 7]]) as usize;
        pos += 8;
        let body = &b[pos..(pos + csz).min(b.len())];
        pos += csz;
        if cid == b"fmt " {
            // PCM fmt chunk: 16 bytes minimum (wFormatTag, nChannels,
            // dwSamplesPerSec, dwAvgBytesPerSec, wBlockAlign,
            // wBitsPerSample). The reader stops at index 15 (bits).
            if body.len() < 16 {
                return Err("chunk fmt tronqué".into());
            }
            let audio = u16::from_le_bytes([body[0], body[1]]);
            let channels = u16::from_le_bytes([body[2], body[3]]);
            rate = u32::from_le_bytes([body[4], body[5], body[6], body[7]]);
            let bits = u16::from_le_bytes([body[14], body[15]]);
            if audio != 1 {
                return Err("audio non PCM (PCM attendu)".into());
            }
            if channels != 1 {
                return Err("stéréo non pris en charge (mono attendu)".into());
            }
            if bits != 16 {
                return Err("profondeur non prise en charge (16 bits attendu)".into());
            }
            fmt_ok = true;
        } else if cid == b"data" {
            if !fmt_ok {
                return Err("chunk data avant fmt".into());
            }
            let n = body.len() / 2;
            let mut samples = vec![0i16; n];
            for (i, s) in samples.iter_mut().enumerate() {
                *s = i16::from_le_bytes([body[2 * i], body[2 * i + 1]]);
            }
            return Ok((samples, rate));
        }
    }
    Err("aucun chunk data dans le WAV".into())
}
