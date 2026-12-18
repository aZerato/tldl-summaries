//! `tldl-llm` — LLM engine (llama.cpp b10884) in a **dedicated process**.
//!
//! Why a separate process: whisper.cpp v1.9.5 ships its own `ggml`
//! (0.29.0) and llama.cpp b10884 ships its own; the two export the
//! **same C symbols** (`ggml_*`). In a single binary, the linker resolves
//! each name against only one of the two versions — the "losing" engine
//! then runs against the hostile ggml ABI (SIGSEGV in
//! `ggml_compute_forward_map_custom1`, 242/242 symbols interposed).
//! Renaming the *archives* does not rename the *symbols*. → each engine
//! gets its own binary (the ASR and the LLM never run in parallel anyway;
//! see docs/architecture.md §5).
//!
//! Usage:
//!   tldl-llm <gguf> <prompt_file> [max_tokens] [temperature] [n_gpu_layers] \
//!             [repeat_penalty] [penalty_window]
//!   n_gpu_layers: -1 = GPU (all layers), 0 = CPU (default) — F10.
//!   repeat_penalty / penalty_window: sampling repetition penalty
//!   (see engine.rs); optional, default values = engine constants.
//!
//! Protocol:
//!   - stdout: the generated Markdown (and nothing else),
//!   - stderr: `tldl-progress <produced> <max>` lines (1 line/token),
//!     otherwise free-form error messages,
//!   - exit code: 0 = OK, 1 = error.
//!
//! Linking: the `#[link]` below confine the llama.cpp libraries to this
//! binary; the app binary only links the ggml of whisper.cpp
//! (`src/asr/mod.rs`).

#[link(name = "tldl_llama_shim", kind = "static")]
#[link(name = "llama", kind = "static")]
#[link(name = "tldl_ggml", kind = "static")]
#[link(name = "tldl_ggml-base", kind = "static")]
#[link(name = "tldl_ggml-cpu", kind = "static")]
extern "C" {}

// F10: GPU backend archives (ggml of llama.cpp, renamed `tldl_ggml*`
// by build.rs), present only if `TLDL_GPU` compiled them in; the
// `tldl_ggml` registry references them (`GGML_USE_*`), hence *after* the
// links above. `#[link]` on a *module* = ignored by rustc: empty
// `extern` blocks. The CUDA import libs (cudart / cublas) follow:
// referenced by the objects of `tldl_ggml-cuda`. No `cuda` (driver) link:
// `GGML_CUDA_NO_VMM=ON` (build.rs) keeps `tldl_ggml-cuda` off the CUDA
// driver API (a hard import of the driver would break load on GPU-less
// machines, C3; the driver is dlopen'd by cublas/cudart at first use).
#[cfg(tldl_gpu_cuda)]
#[link(name = "tldl_ggml-cuda", kind = "static")]
extern "C" {}
// CUDA import libs — `kind` OS-dependent (see `src/asr/mod.rs` for the
// full rationale): Windows `static` (the import libs `cudart.lib`/
// `cublas.lib` in `lib/x64`); GNU `dylib` (the shared `libcudart.so`/
// `libcublas.so` in `lib64`, via `-lcudart`/`-lcublas` — a `static` link
// would look for the absent `libcudart.a`/`libcublas.a`). `cublasLt` is
// not linked: `libcublas` carries the load-time dep; the installers
// bundle it (the staging step).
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
#[link(name = "tldl_ggml-vulkan", kind = "static")]
extern "C" {}
// Vulkan *loader*: the `tldl_ggml-vulkan` archive references the
// `vk*` API; the *static* archive propagates none of it, and the
// build script's `dylib=vulkan` does not reach *this* binary's link
// line (only in-source `#[link]` does — cf. the Metal `#[link]`s
// below). The name is OS-dependent (cf. `cudart`/`cublas` above):
// the SDK ships the *import* lib as `vulkan-1.lib` (the loader's
// DLL is `vulkan-1.dll`) — MSVC `dylib` + `vulkan-1` resolves
// `vulkan-1.lib`; on GNU it is `libvulkan.so` via `-lvulkan`.
#[cfg(all(tldl_gpu_vulkan, target_os = "windows"))]
#[link(name = "vulkan-1", kind = "dylib")]
extern "C" {}
#[cfg(all(tldl_gpu_vulkan, not(target_os = "windows")))]
#[link(name = "vulkan", kind = "dylib")]
extern "C" {}
#[cfg(tldl_gpu_metal)]
#[link(name = "tldl_ggml-metal", kind = "static")]
extern "C" {}
// Metal + ObjC runtime: `tldl_ggml-metal`'s `.m` objects reference the
// Metal/MetalKit/Foundation frameworks (`_MTLCopyAllDevices`,
// `MTLCreateSystemDefaultDevice`, …) AND the ObjC runtime
// (`_objc_retain`/`_objc_msgSend`/…) — clang does not auto-link `libobjc`
// outside Xcode, and the *static* archive propagates none of it. Carried
// HERE, *after* `tldl_ggml-metal` (link order: the archive, then its dylib
// deps) — the WORKING in-source pattern (cf. `cudart`/`cublas` above, cf.
// `Accelerate` below): the build script's `framework=`/`dylib=objc` do
// NOT reach *this* binary's link line (the `stdc++` note, lines below —
// the link command adds `Accelerate` but not `Metal`, empirically).
// Default `dylib` kind → `-lobjc` → `libobjc.A.dylib` (macOS-shipped).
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

// C++ runtime: the ggml/llama objects reference `operator new`,
// `__gxx_personality_seh0`, … — on the GNU target, Rust does not link
// `libstdc++` by default. The `dylib=stdc++` directive of the build script
// did not reach the link line of *this* binary (the `#[link]` on the
// right did): it is pinned here, in the same `-Wl,-Bstatic`
// block (after the objects → correct link order).
#[cfg(target_env = "gnu")]
#[link(name = "stdc++")]
extern "C" {}

// Apple: libc++ (the ggml/llama objects reference `operator new`,
// `__cxa_*`, …). The build script also emits `dylib=c++` (the app); the
// double measure is harmless (a duplicate `-lc++`).
#[cfg(target_os = "macos")]
#[link(name = "c++")]
extern "C" {}

// Apple: Accelerate (vDSP/BLAS). Now inert: `GGML_ACCELERATE` is pinned
// `OFF` (pure-CPU build), so the `tldl_ggml*` archives reference no
// `_vDSP_*` — the framework link is a no-op. Kept (double measure with
// the build script's `framework=Accelerate`) for a future vDSP revisit.
#[cfg(target_os = "macos")]
#[link(name = "Accelerate", kind = "framework")]
extern "C" {}

// ggml-cpu (llama.cpp) probes the CPU name in the registry
// (HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0) → advapi32.dll.
#[cfg(target_os = "windows")]
#[link(name = "advapi32")]
extern "C" {}

mod engine;

use std::env;
use std::io::Write;
use std::os::raw::c_int;

fn main() {
    let argv: Vec<String> = env::args().skip(1).map(|s| s.trim().to_string()).collect();
    let (Some(gguf), Some(prompt_file)) = (argv.first().cloned(), argv.get(1).cloned()) else {
        eprintln!("usage : tldl-llm <gguf> <fichier_prompt> [max_tokens] [temperature] [n_gpu_layers] [repeat_penalty] [penalty_window]");
        std::process::exit(2);
    };
    let max_tokens: u32 = argv.get(2).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let temperature: f32 = argv.get(3).and_then(|s| s.parse().ok()).unwrap_or(0.3);
    // F10: GPU offload. -1 = all layers, 0 (default) = CPU.
    let n_gpu_layers: i32 = argv.get(4).and_then(|s| s.parse().ok()).unwrap_or(0);
    // Repetition penalty + window (sampling, see engine.rs): optional,
    // default values = the engine constants.
    let repeat_penalty: f32 = argv.get(5).and_then(|s| s.parse().ok()).unwrap_or(engine::REPEAT_PENALTY);
    let penalty_window: c_int = argv.get(6).and_then(|s| s.parse().ok()).unwrap_or(engine::PENALTY_WINDOW);

    let prompt = match std::fs::read_to_string(&prompt_file) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("tldl-llm : lecture du prompt ({prompt_file}) impossible : {e}");
            std::process::exit(1);
        }
    };

    let eng = match engine::Engine::load(&gguf, n_gpu_layers as c_int) {
        Ok(e) => e,
        Err(m) => {
            eprintln!("tldl-llm : {m}");
            std::process::exit(1);
        }
    };

    // Progress: 1 line/token on stderr, read by the parent process.
    let out = eng.generate(
        &prompt,
        temperature,
        max_tokens,
        repeat_penalty,
        penalty_window,
        &mut |n, max| {
            let _ = write!(std::io::stderr(), "tldl-progress {n} {max}\n");
        },
    );
    match out {
        Ok(text) => {
            let _ = std::io::stdout().write_all(text.as_bytes());
            let _ = std::io::stdout().flush();
        }
        Err(m) => {
            eprintln!("tldl-llm : {m}");
            std::process::exit(1);
        }
    }
}
