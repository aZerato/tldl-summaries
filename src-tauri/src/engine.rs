//! LLM engine (llama.cpp b10884) — FFI to the C++ shim
//! (`c/tldl_llama_shim.cpp`).
//!
//! Compiled **only** by the `tldl-llm` binary
//! (`src/tldl_llm_bin.rs`): the LLM runs in a dedicated process, not in the
//! app — the ggml of whisper.cpp and the ggml of llama.cpp cannot share the
//! same process (see `tldl_llm_bin.rs`).
//!
//! Optional GPU (C3, F10): `n_gpu_layers` (-1 = GPU, 0 = CPU) is passed at
//! load time; no effect if the build enables no GPU backend. OpenMP
//! disabled.

use std::os::raw::{c_char, c_int, c_void};

/// Context size (tokens): prompt + summary.
pub const N_CTX: c_int = 8192;
/// Top-p of the sampling chain.
const TOP_P: f32 = 0.95;
/// Fixed seed: reproducible summary for an identical prompt.
const SEED: u32 = 0;
/// Repetition penalty (see C shim): breaks degenerate sampling loops —
/// without it, the model re-recites the same block up to `max_tokens` with
/// no EOS (e.g. "summarize in 10 sentences").
/// 1.2 = Ollama's default value; 1.3 tested and abandoned: on short inputs
/// the model starts commenting on its own rules instead of summarizing.
pub const REPEAT_PENALTY: f32 = 1.2;
/// Window (tokens) of the repetition penalty: it must cover the period of
/// the repeated block, otherwise the loop sustains itself (see C shim).
pub const PENALTY_WINDOW: c_int = 64;

/// llama.cpp engine (model + context) — freed via `Drop`.
pub struct Engine {
    raw: *mut ffi::TldlLlama,
}

impl Engine {
    /// Reads the last C++ exception caught at the FFI boundary ("" if none).
    /// The shim is C++ so it can `try/catch` llama.cpp/ggml exceptions (else
    /// an uncaught one unwinds across the FFI → a hard `0xC000001D` crash in
    /// `tldl-llm`); this surfaces the *message* to the caller.
    fn last_error() -> String {
        let mut buf = vec![0u8; 1024];
        let len = unsafe {
            ffi::tldl_llama_last_error(buf.as_mut_ptr() as *mut c_char, buf.len() as c_int)
        };
        if len <= 0 {
            return String::new();
        }
        String::from_utf8_lossy(&buf[..(len as usize).min(buf.len())]).trim().to_string()
    }

    /// Loads a GGUF. `model_path`: path of the `.gguf` file;
    /// `n_gpu_layers`: `-1` = GPU (all layers), `0` = CPU (F10).
    pub fn load(model_path: &str, n_gpu_layers: c_int) -> Result<Self, String> {
        unsafe {
            let cpath = std::ffi::CString::new(model_path).map_err(|e| e.to_string())?;
            let mut e: *mut ffi::TldlLlama = std::ptr::null_mut();
            let mut err = [0u8; 512];
            let rc = ffi::tldl_llama_load(
                cpath.as_ptr(),
                N_CTX,
                n_gpu_layers,
                &mut e,
                err.as_mut_ptr() as *mut c_char,
                err.len() as c_int,
            );
            if rc != 0 {
                let msg = String::from_utf8_lossy(&err).trim_end().to_string();
                return Err(if msg.is_empty() {
                    "llama.cpp : chargement du modèle échoué".into()
                } else {
                    msg
                });
            }
            Ok(Self { raw: e })
        }
    }

    /// Generates from a UTF-8 prompt — the `user` message of the dialogue:
    /// the shim applies the model's chat template (the GGUF's, or "chatml"
    /// if the vocabulary is ChatML-typed — e.g. Qwen2.5) before
    /// tokenization (fix, LLM carry). `progress`: (tokens produced, max).
    pub fn generate(
        &self,
        prompt: &str,
        temperature: f32,
        max_tokens: u32,
        repeat_penalty: f32,
        penalty_window: c_int,
        progress: &mut dyn FnMut(u32, u32),
    ) -> Result<String, String> {
        let bytes = prompt.as_bytes();
        let out_max = (max_tokens as usize) * 32;
        let mut out = vec![0u8; out_max];
        // The C callback receives the (fat) pointer of the closure by
        // address: `fat` must stay alive for the whole call.
        let mut fat: *mut dyn FnMut(u32, u32) = progress as *mut dyn FnMut(u32, u32);
        let n = unsafe {
            ffi::tldl_llama_generate(
                self.raw,
                bytes.as_ptr() as *const c_char,
                bytes.len() as c_int,
                max_tokens as c_int,
                temperature,
                TOP_P,
                SEED,
                repeat_penalty,
                penalty_window,
                out.as_mut_ptr() as *mut c_char,
                out_max as c_int,
                Some(progress_cb),
                &mut fat as *mut *mut dyn FnMut(u32, u32) as *mut c_void,
            )
        };
        if n < 0 {
            // A C++ exception was caught at the FFI boundary (decode OOM /
            // tokenization / …): surface the *message* (else a hard crash in
            // `tldl-llm`).
            let e = Self::last_error();
            return Err(if e.is_empty() {
                "llama.cpp : génération échouée".into()
            } else {
                format!("llama.cpp : génération échouée : {e}")
            });
        }
        if n == 0 {
            return Err(
                "le modèle n'a produit aucun token (dépassement de contexte ?)".into(),
            );
        }
        Ok(String::from_utf8_lossy(&out[..n as usize]).trim_end().to_string())
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        unsafe {
            ffi::tldl_llama_free(self.raw);
        }
        self.raw = std::ptr::null_mut();
    }
}

/// Progress callback (C ABI): `user` is the address of a stored
/// `*mut dyn FnMut(u32, u32)` (a "fat" pointer); it is read back to
/// reconstitute the Rust closure.
extern "C" fn progress_cb(produced: c_int, max: c_int, user: *mut c_void) {
    unsafe {
        let fp = std::ptr::read(user as *const *mut dyn FnMut(u32, u32));
        let f: &mut dyn FnMut(u32, u32) = &mut *fp;
        f(produced as u32, max as u32);
    }
}

/// FFI declarations (shim `c/tldl_llama_shim.cpp`).
mod ffi {
    use std::os::raw::{c_char, c_int, c_void};

    /// Opaque: llama.cpp engine (model + context + vocabulary). The `u8`
    /// field (non-empty) is required — a ZST is not FFI-safe; the type only
    /// exists behind `*mut TldlLlama` (never dereferenced by value).
    #[repr(transparent)]
    pub struct TldlLlama(u8);

    extern "C" {
        pub fn tldl_llama_load(
            path: *const c_char,
            n_ctx: c_int,
            n_gpu_layers: c_int,
            out: *mut *mut TldlLlama,
            err: *mut c_char,
            err_len: c_int,
        ) -> c_int;
        pub fn tldl_llama_free(e: *mut TldlLlama);
        pub fn tldl_llama_generate(
            e: *mut TldlLlama,
            prompt: *const c_char,
            prompt_len: c_int,
            max_tokens: c_int,
            temperature: f32,
            top_p: f32,
            seed: u32,
            repeat_penalty: f32,
            penalty_window: c_int,
            out: *mut c_char,
            out_max: c_int,
            cb: Option<extern "C" fn(c_int, c_int, *mut c_void)>,
            user: *mut c_void,
        ) -> c_int;
        // Last C++ exception caught at the FFI boundary (the shim is C++ to
        // `try/catch` llama.cpp/ggml exceptions — else a hard `0xC000001D`
        // crash in `tldl-llm`). Read after a -1 generate to surface the
        // *message* instead of a silent crash.
        pub fn tldl_llama_last_error(buf: *mut c_char, buf_len: c_int) -> c_int;
    }
}
