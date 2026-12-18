//! GPU acceleration (F10): ggml device detection + CPU/GPU resolution,
//! with a CPU fallback if the requested GPU is absent.
//!
//! C3 ("Lean but performant: optional GPU, viable CPU"): the GPU backend
//! is enabled at *build* time (`TLDL_GPU` variable — see `build.rs`), never
//! by default. The detection below queries the device registry of the ggml
//! of whisper.cpp, linked in the app (`src/asr/mod.rs`): the
//! `ggml_backend_dev_*` symbols are resolved there. On a CPU-only build
//! (the default), only the CPU device is present and resolution always
//! falls back to the CPU — the same binary stays viable without a GPU.

use serde::Serialize;
use std::os::raw::c_char;

/// An available ggml device (CPU, GPU, iGPU…).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    /// Readable name (e.g. "CPU", "NVIDIA GeForce RTX 4060").
    pub name: String,
    /// "cpu" | "gpu" | "igpu" | "accel".
    pub kind: String,
}

/// Result of the device resolution for a pipeline.
#[derive(Debug, Clone)]
pub struct DeviceResolution {
    /// Name of the resolved device (e.g. "CPU", "NVIDIA …").
    pub name: String,
    /// "cpu" | "gpu".
    pub kind: String,
    /// ASR (whisper `use_gpu`): `true` if GPU.
    pub use_gpu: bool,
    /// LLM (llama `n_gpu_layers`): `-1` = all layers, `0` = CPU.
    pub n_gpu_layers: i32,
    /// `true` if the GPU was requested but absent (CPU fallback — C3).
    pub fallback: bool,
}

/// List of the available ggml devices (exposed to the UI — F10).
pub fn list_devices() -> Vec<DeviceInfo> {
    let n = unsafe { ffi::ggml_backend_dev_count() };
    let mut out = Vec::new();
    for i in 0..n {
        let d = unsafe { ffi::ggml_backend_dev_get(i) };
        if d.is_null() {
            continue;
        }
        let t = unsafe { ffi::ggml_backend_dev_type(d) };
        let kind = match t {
            0 => "cpu",
            1 => "gpu",
            2 => "igpu",
            3 => "accel",
            _ => "autre",
        };
        // The readable name of a ggml device is in `description`: the real
        // processor name for the CPU (e.g. "Intel(R) Core(TM) i9-14900K"),
        // the GPU name for a CUDA/iGPU (e.g. "NVIDIA GeForce RTX 4070 Ti
        // SUPER"); `name` is only the backend slug there ("CPU", "CUDA0").
        // Prefer `description` when it is provided, otherwise fall back to
        // `name` (e.g. "CPU" if the processor name is unknown).
        let name = cstr(unsafe { ffi::ggml_backend_dev_name(d) });
        let description = cstr(unsafe { ffi::ggml_backend_dev_description(d) });
        let display = if !description.is_empty() {
            description
        } else {
            name
        };
        out.push(DeviceInfo {
            name: if display.is_empty() {
                format!("{kind} {i}")
            } else {
                display
            },
            kind: kind.to_string(),
        });
    }
    out
}

/// Resolves the device for a pipeline (F10):
/// - `use_gpu = false` → CPU forced;
/// - `use_gpu = true` → the first detected GPU/iGPU device, otherwise a CPU
///   fallback (`fallback = true`) if the build or the machine has none.
pub fn resolve(use_gpu: bool) -> DeviceResolution {
    if !use_gpu {
        return DeviceResolution {
            name: "CPU".to_string(),
            kind: "cpu".into(),
            use_gpu: false,
            n_gpu_layers: 0,
            fallback: false,
        };
    }
    for d in list_devices() {
        if d.kind == "gpu" || d.kind == "igpu" {
            return DeviceResolution {
                name: d.name,
                kind: d.kind,
                use_gpu: true,
                n_gpu_layers: -1,
                fallback: false,
            };
        }
    }
    // GPU requested but absent (CPU-only build or no device): CPU fallback.
    DeviceResolution {
        name: "CPU".to_string(),
        kind: "cpu".into(),
        use_gpu: false,
        n_gpu_layers: 0,
        fallback: true,
    }
}

/// Reads a nul-terminated `const char*` into a `String` (empty if `NULL`).
fn cstr(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe { std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned() }
}

/// FFI declarations of the ggml device registry (whisper.cpp, linked in the app).
///
/// The device type is opaque (a pointer): only scalar functions +
/// `const char*` are needed, no struct layout — no C shim required.
mod ffi {
    use std::os::raw::{c_char, c_int, c_void};

    #[link(name = "ggml", kind = "static")]
    extern "C" {
        pub fn ggml_backend_dev_count() -> usize;
        pub fn ggml_backend_dev_get(index: usize) -> *const c_void;
        pub fn ggml_backend_dev_name(d: *const c_void) -> *const c_char;
        pub fn ggml_backend_dev_description(d: *const c_void) -> *const c_char;
        pub fn ggml_backend_dev_type(d: *const c_void) -> c_int;
    }
}
