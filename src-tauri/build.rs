//! Build script: compiles whisper.cpp (static libs `whisper` + `ggml` via CMake)
//! and the C++ shim (`c/tldl_whisper_shim.cpp`), then llama.cpp (b10884: static
//! lib `llama` + its `ggml*` archives via a CMake wrapper, and the shim
//! `c/tldl_llama_shim.cpp`).
//!
//! The *linking* directives (which archives end up in which binary)
//! are NOT here: a build script applies to all targets of the package,
//! and the two engines share the same C symbol namespace `ggml_*` —
//! the app links whisper.cpp's ggml (`src/asr/mod.rs`), the `tldl-llm`
//! binary links llama.cpp's ggml (`src/tldl_llm_bin.rs`), each via `#[link]`.
//!
//! Prerequisites (see docs/architecture.md §10):
//!   - CMake on the PATH (or `TLDL_CMAKE`),
//!   - a C++ toolchain:
//!     a) MSVC (Build Tools, "C++" workload), or
//!     b) MinGW/WinLibs (GCC) — e.g. winget `BrechtSanders.WinLibs.POSIX.MSVCRT`,
//!        the `g++.exe` binary of the toolchain on the PATH, or `TLDL_MINGW_DIR`
//!        pointing at its `bin` folder, or
//!     c) Apple (macOS, build on the Mac — C2): Xcode Command Line Tools
//!        (`xcode-select --install`) — `/usr/bin/c++` (clang++); CMake via
//!        `brew install cmake`, or
//!     d) GCC (Linux): `cc`/`gcc` on the PATH (CMake's default).
//!
//! Rust: target `x86_64-pc-windows-gnu` (toolchain `stable-x86_64-pc-windows-gnu`,
//! `rustup override set` in this folder) — or `x86_64-pc-windows-msvc` if MSVC.

use std::env;
use std::path::Path;
use std::process::Command;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Toolchain {
    /// MSVC: `cl.exe` on the PATH (or VS Build Tools in place).
    Msvc,
    /// MinGW/WinLibs: the `bin` folder of the toolchain (gcc, g++, ninja…).
    Gnu,
    /// Apple (macOS): system `c++` (`/usr/bin/c++`, clang++) — Xcode
    /// Command Line Tools.
    Apple,
    /// GCC (Linux): `cc`/`gcc` on the PATH (CMake's default `Unix Makefiles`).
    Gcc,
}

/// Build gate of the GPU backend (F10, C3 "optional GPU, viable CPU").
///
/// `TLDL_GPU` is a **comma-separated set** of GPU backends, on top of the
/// always-compiled CPU base: `TLDL_GPU=cuda,vulkan` compiles CPU **and**
/// CUDA **and** Vulkan into the same binaries (one app that runs on
/// NVIDIA, AMD and Intel — Vulkan is cross-vendor, CUDA is the NVIDIA
/// perf path). Empty / unset = CPU only (the historical default, kept for
/// the lean build).
///
/// Per-backend prerequisites:
///   - `cuda`: CUDA toolkit (nvcc) required;
///   - `vulkan`: Vulkan SDK (glslc) + SPIRV-Headers required;
///   - `metal`: macOS only.
#[derive(Clone, Copy, PartialEq, Debug)]
struct GpuSet {
    cuda: bool,
    metal: bool,
    vulkan: bool,
}

impl GpuSet {
    fn cuda(&self) -> bool {
        self.cuda
    }
    fn metal(&self) -> bool {
        self.metal
    }
    fn vulkan(&self) -> bool {
        self.vulkan
    }
}

fn gpu_set_from_env() -> Result<GpuSet, String> {
    let v = env::var("TLDL_GPU").unwrap_or_default();
    let mut s = GpuSet {
        cuda: false,
        metal: false,
        vulkan: false,
    };
    for tok in v.split(',') {
        let t = tok.trim().to_lowercase();
        match t.as_str() {
            // CPU is always compiled in (the base); accepted for clarity.
            "" | "cpu" => {}
            "cuda" => s.cuda = true,
            "vulkan" => s.vulkan = true,
            "metal" => {
                // Metal only exists on Apple hosts (C2); the build is
                // cross but the hosting here is the build machine.
                if env::consts::OS != "macos" {
                    return Err(format!(
                        "TLDL_GPU=metal : Metal est macOS uniquement — \
                         relancez la build sur un poste macOS (l'host est {:?}).",
                        env::consts::OS
                    ));
                }
                s.metal = true;
            }
            other => {
                return Err(format!(
                    "TLDL_GPU inattendu : {other:?} (valeurs : cpu, cuda, metal, vulkan)"
                ))
            }
        }
    }
    Ok(s)
}

/// Resolve the Cargo **target root** from `OUT_DIR`.
///
/// `OUT_DIR` is `<target>/<profile>/build/<pkg>/<16-hex>/out`. The C++
/// engines are built under `<target>/<profile>/cbuild` (a SHORT path) rather
/// than under `OUT_DIR`, because `OUT_DIR`'s `<16-hex>` build-script
/// fingerprint + the deep ggml tree push the MSVC object-file paths past
/// the 250-char `CMAKE_OBJECT_PATH_MAX` — the `vulkan-shaders-gen`
/// ExternalProject "working compiler" test then dies with
/// `C1083: Cannot open compiler generated file`. Walking up to the `build/`
/// segment (not a fixed depth) is robust to the package name and to the
/// varying fingerprint.
fn target_root_from_out(out: &Path) -> Option<&Path> {
    let mut cur = out;
    for _ in 0..16 {
        if cur.file_name().and_then(|n| n.to_str()) == Some("build") {
            // `cur` = `<target>/<profile>/build` → the target root is 2 up.
            return cur.parent()?.parent();
        }
        cur = cur.parent()?;
    }
    None
}

fn main() {
    // Tauri context (icons, capabilities, ...) — leave in place. `tldl-llm`
    // is a `[[bin]]` target (src/tldl_llm_bin.rs), auto-bundled: the app
    // build's `cargo build --bins` compiles it into `target/`, and the bundler
    // ships it next to the main exe (the app spawns `tldl-llm` there). It is
    // NOT a `bundle.externalBin` (that would register it a second time -> WiX
    // ICE30). The dev tools (`tldl-manifest`, `tldl-e2e`) are
    // `required-features=["dev-tools"]`, so a release build (feature off)
    // skips them — the installer ships only `tldl` + `tldl-llm`.
    tauri_build::build();

    // F10: gate of the GPU backend (`TLDL_GPU` — a comma-separated set of
    // GPU backends on top of the always-on CPU base; empty = CPU only).
    let gpu = gpu_set_from_env().expect("TLDL_GPU invalide");
    println!("cargo:rerun-if-env-changed=TLDL_GPU");
    // The cfgs drive the `#[link]` of the GPU backend archives (src/asr/
    // mod.rs, src/tldl_llm_bin.rs). Emitted even without a C++ toolchain:
    // `cargo check` does not link, and the real build will apply it if
    // the toolchain is in place.
    if gpu.cuda() {
        println!("cargo:rustc-cfg=tldl_gpu_cuda");
    }
    if gpu.metal() {
        println!("cargo:rustc-cfg=tldl_gpu_metal");
    }
    if gpu.vulkan() {
        println!("cargo:rustc-cfg=tldl_gpu_vulkan");
    }

    let manifest_dir = env::var("CARGO_MANIFEST_DIR").unwrap();
    let out_dir = env::var("OUT_DIR").unwrap();
    let manifest = Path::new(&manifest_dir);
    // `vendor/` lives at the repo root (not in src-tauri/).
    let repo_root = manifest.parent().unwrap();
    let src = repo_root.join("vendor/whisper.cpp");
    let out = Path::new(&out_dir);
    // C++ engine build dirs. MSVC is special-cased just before `build_whisper`
    // (see the `Toolchain::Msvc` note there): it builds under a SHORT
    // `<target>/<profile>/cbuild` path, because the deep `OUT_DIR` broke MSVC's
    // 250-char object limit in the `vulkan-shaders-gen` ExternalProject.
    // Non-MSVC keeps the original `OUT_DIR`-based dirs (Linux/macOS unchanged).
    let mut build_dir = out.join("whisper-build");
    let mut llama_build_dir = out.join("llama-build");

    // Rebuild of the build script if the C sources / the CMake config move.
    println!("cargo:rerun-if-changed={}", manifest.join("c/tldl_whisper_shim.cpp").display());
    println!("cargo:rerun-if-changed={}", src.join("include/whisper.h").display());
    println!("cargo:rerun-if-changed={}", src.join("CMakeLists.txt").display());
    let llama_src = repo_root.join("vendor/llama.cpp");
    println!("cargo:rerun-if-changed={}", manifest.join("c/tldl_llama_shim.cpp").display());
    println!("cargo:rerun-if-changed={}", llama_src.join("include/llama.h").display());
    println!("cargo:rerun-if-changed={}", llama_src.join("CMakeLists.txt").display());

    // No C++ toolchain (CMake + cl.exe or g++)? We do *not compile*
    // whisper.cpp, but we let `cargo check` type-check the Rust.
    // The real build is done on a tooling-equipped machine.
    let toolchain = find_toolchain();
    let cmake = find_cmake();
    if toolchain.is_none() || cmake.is_none() {
        // Precise diagnostic: which part is missing (`toolchain`/`cmake`) —
        // the `PATH` split of `path_sep` (`;` vs `:`) used to hide CMake on
        // Linux, so the warning now prints the resolved state of each.
        println!(
            "cargo:warning=toolchain C++ absente (toolchain={:?} cmake={:?}) : compilation de whisper.cpp ignorée (cargo check uniquement).",
            toolchain, cmake
        );
        return;
    }
    let toolchain = toolchain.unwrap();

    // MSVC only: build the C++ engines under a SHORT path
    // (`<target>/<profile>/cbuild/{whisper,llama}`), not under the deep `OUT_DIR`
    // (`<target>/<profile>/build/<pkg>/<16-hex>/out`). That deep prefix pushed
    // the MSVC object-file paths past the 250-char `CMAKE_OBJECT_PATH_MAX` —
    // the `vulkan-shaders-gen` ExternalProject "working compiler" test died
    // with `C1083: Cannot open compiler generated file`. Still under
    // `target/`, so the CI `target/` cache restores it. The other toolchains
    // (GNU/GCC/Apple) have no such limit: keep the original `OUT_DIR` dirs
    // (the already-working Linux/macOS builds stay byte-identical).
    if toolchain == Toolchain::Msvc {
        let target_root = target_root_from_out(out)
            .expect("OUT_DIR inattendu (pas de segment `build/` — structure Cargo inconnue)");
        // Profile-specific (debug/release) — mirrors `OUT_DIR`'s own
        // `<profile>` segment, so a local `cargo build` (debug) and
        // `cargo build --release` never share C++ archives.
        let profile = env::var("PROFILE").unwrap_or_else(|_| String::from("release"));
        let cbuild = target_root.join(profile).join("cbuild");
        build_dir = cbuild.join("whisper");
        llama_build_dir = cbuild.join("llama");
    }

    build_whisper(&src, &build_dir, &toolchain, &gpu).expect("build CMake de whisper.cpp en échec");

    // The C++ shim (flat API for Rust) — compiled by `cc` as C++ (`.cpp`).
    // C++ (not C) so the shim can `try/catch` the C++ exceptions of
    // whisper.cpp/ggml at the FFI boundary (else `0xC000001D` hard crash);
    // the exported functions keep C linkage (`extern "C"`, cf. the shim).
    let mut b = cc::Build::new();
    b.file(manifest.join("c/tldl_whisper_shim.cpp"));
    b.include(src.join("include"));
    // whisper.h includes ggml.h.
    b.include(src.join("ggml/include"));
    b.warnings(false);
    if let Some(gcc) = gnu_gcc() {
        b.compiler(gcc);
    }
    // MSVC only: pin standard C++ exception handling at the FFI boundary.
    // The shim's `try/catch` only fires if C++ exceptions are ENABLED for
    // its TU — else a `std::bad_alloc` / OOM in whisper.cpp/ggml unwinds
    // across the FFI → hard `0xC000001D` crash (exactly the bug this guard
    // fixes). `/EHsc` is the MSVC default for C++, but a silent `try/catch`
    // that never fires is precisely the failure mode we must not ship; pin
    // it explicitly. (MSVC-only: `/EHsc` is a cl flag — GCC/Clang reject it.)
    if toolchain == Toolchain::Msvc {
        b.flag("/EHsc");
    }
    b.try_compile("tldl_whisper_shim")
        .expect("compilation du shim C++ échouée");

    // Archives produced by CMake: whisper (src/), ggml + ggml-base +
    // ggml-cpu (ggml/src/). Under GCC they come out WITHOUT the `lib`
    // prefix (ggml.a, ggml-base.a, …), whereas GNU ld only looks for
    // `lib<name>.a`: we place prefixed copies in the same folder,
    // then emit the dependent → depending link order (single-pass).
    let libs = collect_link_libs(&build_dir);
    let mut dirs: Vec<std::path::PathBuf> = Vec::new();
    for (_stem, p) in &libs {
        if let Some(d) = p.parent() {
            let dp = d.to_path_buf();
            if !dirs.iter().any(|x| x == &dp) {
                dirs.push(dp);
            }
        }
    }
    for dir in &dirs {
        println!("cargo:rustc-link-search=native={}", dir.display());
    }
    // Prefixed copies (without overwriting an archive placed by CMake).
    for (_stem, p) in &libs {
        if p.extension().is_some_and(|e| e == "a") {
            if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                if !stem.starts_with("lib") {
                    let copy = p.with_file_name(format!("lib{}.a", stem));
                    overwrite_copy(p, &copy);
                }
            }
        }
    }
    // Link order (shim → whisper → ggml): `#[link]` in `src/asr/mod.rs`
    // (not here — cf. header: a build script would apply to both
    // engines, which cannot share the same binary).
    // 2) llama.cpp (F4): CMake wrapper (add_subdirectory vendor/llama.cpp,
    //    LLAMA_STANDALONE=OFF) + C shim. The ggml archives of llama.cpp are
    //    renamed `tldl_ggml*`: same names as whisper.cpp's, different
    //    APIs — we link them under distinct names.
    let llama_ggml_libs =
        build_llama(&llama_src, &llama_build_dir, &toolchain, &gpu)
            .expect("build CMake de llama.cpp en échec");

    // Rust does not link the C++ stdlib: we request it on the GNU targets
    // (`stdc++`) and on Apple (`c++`, libc++). "dylib" values:
    // shared by both engines, no risk — the static
    // archives only pull the symbols out if referenced.
    if toolchain == Toolchain::Gnu || toolchain == Toolchain::Gcc {
        println!("cargo:rustc-link-lib=dylib=stdc++");
    }
    if toolchain == Toolchain::Apple {
        // Double measure with the `#[link(name = "c++")]` of
        // `src/tldl_llm_bin.rs` (`tldl-llm` binary); a
        // duplicate `-lc++` is harmless.
        println!("cargo:rustc-link-lib=dylib=c++");
        // Accelerate (vDSP/BLAS): kept as an inert double measure with
        // the `#[link(name = "Accelerate", kind = "framework")]` of
        // `src/tldl_llm_bin.rs`. `GGML_ACCELERATE` is pinned `OFF`
        // (pure-CPU build, see the F10 base pin), so the archives no
        // longer reference `_vDSP_*` — linking the framework is a no-op
        // until vDSP is revisited.
        println!("cargo:rustc-link-lib=framework=Accelerate");
    }

    // F10: the CUDA toolkit `lib` folder — the `#[link]` of the import
    // libs `cudart`/`cublas` (src/asr/mod.rs, src/tldl_llm_bin.rs)
    // resolve `cudart.lib`/`cublas.lib` (Windows) or
    // `-lcudart`/`-lcublas` (Linux) in this folder. Only when the
    // CUDA backend is in the set. (No `cuda` *driver* import:
    // `GGML_CUDA_NO_VMM` keeps `ggml-cuda` off the driver API — a hard
    // import of `nvcuda.dll`/`libcuda.so` would break load on GPU-less
    // machines, C3.)
    if gpu.cuda() {
        if let Some(dir) = cuda_lib_dir() {
            println!("cargo:rustc-link-search=native={}", dir.display());
        }
    }
    // F10: Metal (macOS): ggml-metal's objects reference the
    // Metal/MetalKit/Foundation frameworks (ObjC classes, e.g.
    // `MTLCreateSystemDefaultDevice`) AND the ObjC runtime (`_objc_retain`
    // & co. — the `.m` sources don't auto-link `libobjc.A.dylib` outside
    // Xcode). ggml-metal's CMake links them into its *static* archive —
    // that propagates to no one; the final link (both binaries) must
    // carry them, else undefined `MTL*` / `_objc_*` symbols.
    // `GGML_METAL_EMBED_LIBRARY` defaults to `GGML_METAL` (ON here) ->
    // the metallib is source-embedded: the frameworks + libobjc above
    // (macOS ships them) are the only runtime requirement.
    if gpu.metal() {
        println!("cargo:rustc-link-lib=framework=Foundation");
        println!("cargo:rustc-link-lib=framework=Metal");
        println!("cargo:rustc-link-lib=framework=MetalKit");
        println!("cargo:rustc-link-lib=dylib=objc");
    }
    // F10: the Vulkan *loader* (`libvulkan.so` / the `vulkan-1.lib`
    // import lib for `vulkan-1.dll`): the `ggml-vulkan` archives
    // reference the `vk*` API; their CMake links `Vulkan::Vulkan`
    // PRIVATE — that propagates to no one for a static archive, so
    // the final link carries it. The SDK `lib` folders (where
    // `libvulkan.so` / `vulkan-1.lib` live) are placed from
    // `VULKAN_SDK` — the same env the vendored ggml CMake reads for
    // configure. The link NAME is OS-dependent (double measure with
    // the in-source `#[link]`, cf. `src/asr/mod.rs`): the Windows
    // SDK ships the import lib as `vulkan-1.lib` (MSVC `dylib`
    // resolves `vulkan-1.lib`), GNU as `libvulkan.so` (`-lvulkan`).
    if gpu.vulkan() {
        if let Ok(sdk) = env::var("VULKAN_SDK") {
            // Linux: the loader is NESTED at `<SDK>/lib/VulkanLoader/lib/`
            // (probe of the 1.4.363.0 tarball); Windows: `vulkan-1.lib`
            // at the top `lib`. Probe the nested path first, then the
            // plain `lib`/`lib64`/`lib/x64` (other SDK layouts / the
            // Windows tree).
            for sub in ["lib/VulkanLoader/lib", "lib", "lib/x64", "lib64"] {
                let d = Path::new(&sdk).join(sub);
                if d.exists() {
                    println!("cargo:rustc-link-search=native={}", d.display());
                }
            }
        }
        let name = if cfg!(target_os = "windows") { "vulkan-1" } else { "vulkan" };
        println!("cargo:rustc-link-lib=dylib={name}");
    }

    // LLM chain: shim → llama → ggml (llama.cpp) — linked by `#[link]` in
    // `src/tldl_llm_bin.rs` (the `tldl_ggml*` archives renamed above
    // are placed *in situ*; the `#[link]` of the `tldl-llm` binary
    // resolves them, and the app's `#[link]` resolve whisper.cpp's
    // ggml — no ambiguous name between the two trees).
    let _ = llama_ggml_libs;
}

/// Configure + build of llama.cpp (b10884) as static libs, via a
/// CMake wrapper generated in `OUT_DIR` (add_subdirectory →
/// `LLAMA_STANDALONE=OFF`: no tools/tests/common/server). `gpu`: gate
/// F10 (`GGML_*` option of the GPU backend on llama.cpp's ggml).
/// Returns the link names of the renamed `ggml*` archives
/// (`tldl_ggml`, `tldl_ggml-base`, …).
fn build_llama(
    src: &Path,
    build_dir: &Path,
    tc: &Toolchain,
    gpu: &GpuSet,
) -> Result<Vec<String>, String> {
    let cmake = find_cmake()
        .ok_or("CMake introuvable. Installez-le (Windows : `winget install Kitware.CMake` ; macOS : `brew install cmake`).")?;
    let manifest_dir = env::var("CARGO_MANIFEST_DIR").unwrap();
    let out_dir = env::var("OUT_DIR").unwrap();
    let manifest = Path::new(&manifest_dir);
    let out = Path::new(&out_dir);

    // Wrapper: minimal parent project that adds llama.cpp as a subproject.
    let wrapper = out.join("llama-wrapper");
    std::fs::create_dir_all(&wrapper)
        .map_err(|e| format!("création du wrapper CMake impossible : {e}"))?;
    let f = |p: &Path| p.to_string_lossy().replace('\\', "/");
    // NO `CMAKE_C_STANDARD` here: the `xxhash.c` of vendor/hash (compiled
    // as C) would then switch to C11, and the guard in `xxhash.h`
    // includes `<stdalign.h>` — a C23 header missing from the Windows
    // SDK < 10.0.22000. Without the `-std` flag, MSVC stays C by
    // default and the guard switches to `__declspec(align(n))`. The
    // ggml of llama.cpp sets `CMAKE_C_STANDARD 11` itself in its own
    // scope (its ggml/CMakeLists.txt).
    let mut cml = String::from(
        "cmake_minimum_required(VERSION 3.14)\n\
         project(tldl_llama_wrapper C CXX)\n\
         set(CMAKE_CXX_STANDARD 17)\n\
         set(CMAKE_CXX_STANDARD_REQUIRED ON)\n\
         set(BUILD_SHARED_LIBS OFF)\n\
         if (MSVC)\n\
             set(CMAKE_MSVC_RUNTIME_LIBRARY_FLAGS \"/MT\")\n\
         endif()\n\
         ",
    );
    cml.push_str(&format!(
        "add_subdirectory(\"{}\" \"${{CMAKE_BINARY_DIR}}/llama-excl\")\n",
        f(src)
    ));
    // MSVC: pin standard C++ exception handling on the SHIM target only —
    // its `try/catch` only fires if C++ exceptions are enabled for its TU
    // (else a `std::bad_alloc`/OOM in llama.cpp/ggml unwinds across the FFI
    // -> a hard `0xC000001D` crash). `/EHsc` is the MSVC default for C++;
    // pinned explicitly (a silent `try/catch` is the failure we must not
    // ship). Scoped to THIS target: the `llama`/`ggml` archives already
    // throw under the MSVC default and need no flag (no needless rebuild).
    cml.push_str(&format!(
        "add_library(tldl_llama_shim STATIC \"{}\")\n\
         target_link_libraries(tldl_llama_shim PRIVATE llama)\n\
         if (MSVC)\n\
             target_compile_options(tldl_llama_shim PRIVATE /EHsc)\n\
         endif()\n",
        f(manifest.join("c/tldl_llama_shim.cpp").as_path())
    ));
    std::fs::write(wrapper.join("CMakeLists.txt"), cml)
        .map_err(|e| format!("écriture du wrapper CMake impossible : {e}"))?;

    let cfg = |name, val| format!("-D{}={}", name, val);
    let mut args: Vec<String> = vec![
        String::from("-S"),
        f(&wrapper),
        String::from("-B"),
        f(build_dir),
        cfg("CMAKE_BUILD_TYPE", "Release"),
        cfg("BUILD_SHARED_LIBS", "OFF"),
        // Non-standalone: these options are already OFF by default, but
        // we pin them explicitly (no tools/tests/server/UI, no OpenSSL).
        cfg("LLAMA_BUILD_COMMON", "OFF"),
        cfg("LLAMA_BUILD_TESTS", "OFF"),
        cfg("LLAMA_BUILD_TOOLS", "OFF"),
        cfg("LLAMA_BUILD_EXAMPLES", "OFF"),
        cfg("LLAMA_BUILD_SERVER", "OFF"),
        cfg("LLAMA_BUILD_APP", "OFF"),
        cfg("LLAMA_BUILD_UI", "OFF"),
        cfg("LLAMA_OPENSSL", "OFF"),
        cfg("LLAMA_SUBPROCESS", "OFF"),
        cfg("LLAMA_BUILD_IS_DEV", "OFF"),
        // ggml (llama.cpp) uses OpenMP by default; we cut the OpenMP
        // runtime to stay 100% standalone (ggml internal threadpool),
        // as for the whisper build.
        cfg("GGML_OPENMP", "OFF"),
        // ccache (WinLibs) is on the PATH: ggml sets it as
        // RULE_LAUNCH_COMPILE, which breaks MSVC's dependency scan (e.g.
        // xxhash) and the parsing of nvcc arguments. Cut for a
        // reproducible build, without cache.
        cfg("GGML_CCACHE", "OFF"),
        // F10: pin every backend we do NOT link OFF (single source of
        // truth); the `match gpu` below turns ON exactly the one
        // `TLDL_GPU` links. Without this the Apple ggml defaults
        // (METAL/BLAS/ACCELERATE ON) make the core `ggml-backend-reg.cpp`
        // reference `ggml_backend_*_reg` of archives we never link
        // (undefined symbols at the final link); the explicit OFF also
        // beats a sticky CMake cache from a prior GPU configure in the
        // same build dir. `GGML_ACCELERATE` is pinned OFF too: its
        // vDSP/BLAS path in `ggml-cpu` did not build on the arm64 runner,
        // and it would skew with `GGML_BLAS=OFF` — so we build a
        // pure-CPU `ggml` (no Accelerate, no vDSP), which is portable and
        // needs no framework link (the `#[link Accelerate]` /
        // `framework=Accelerate` directives are now inert, kept for a
        // future vDSP revisit).
        cfg("GGML_CUDA", "OFF"),
        cfg("GGML_METAL", "OFF"),
        cfg("GGML_BLAS", "OFF"),
        cfg("GGML_ACCELERATE", "OFF"),
        cfg("GGML_VULKAN", "OFF"),
    ];
    // F10: same gate as the whisper build (the `tldl-llm` binary embeds the
    // GPU backend of ITS ggml, renamed `tldl_ggml*`). Each backend in the
    // set is turned ON; the unlinked ones stay OFF from the base above
    // (a later `-D` wins, so `GGML_<X>=ON` overrides the earlier `OFF`).
    if gpu.cuda() {
        args.push(cfg("GGML_CUDA", "ON"));
        // No CUDA VMM: `ggml-cuda` then references no CUDA *driver* API
        // (`cu*`) — so no `libcuda.so`/`cuda.lib` import (absent from the
        // toolkit: `lib64/stubs/` only) and no hard load-time dep on the
        // driver (C3: the binary must load on a GPU-less machine). The
        // driver is dlopen'd by cublas/cudart at first use, failing
        // gracefully -> no CUDA device -> Vulkan/CPU fallback.
        args.push(cfg("GGML_CUDA_NO_VMM", "ON"));
        // `TLDL_CUDA_ARCHS` (CI, no GPU at build time): a lean modern-NVIDIA
        // set instead of ggml's default (which adds Blackwell 120a/121a +
        // `native` probing -> a long nvcc pass on a GPU-less runner).
        // Unset/empty locally -> ggml's `native`/default (a dev box with a
        // card compiles `native`). Built inline (NOT via `cfg`): the inferred
        // `cfg` closure would retain the `&str` borrow of `archs` (E0597);
        // `format!` yields an owned `String`, no borrow escapes into `args`.
        if let Ok(archs) = env::var("TLDL_CUDA_ARCHS") {
            if !archs.trim().is_empty() {
                args.push(format!("-DCMAKE_CUDA_ARCHITECTURES={}", archs));
            }
        }
        if let Some(a) = cuda_cudart_anchor()? {
            args.push(a);
        }
        if *tc == Toolchain::Gnu {
            let gpp = gnu_gpp().ok_or("TLDL_GPU=cuda : g++ du toolchain MinGW introuvable — requis comme compilateur hôte CUDA (CMAKE_CUDA_HOST_COMPILER).")?;
            let gpp_path = gpp.to_string_lossy().into_owned();
            // Built inline (not via `cfg`): the inferred `cfg` closure
            // would retain the `&gpp_path` borrow (E0597) — `format!`
            // yields an owned `String`, no borrow escapes into `args`.
            args.push(format!("-DCMAKE_CUDA_HOST_COMPILER={}", gpp_path));
        }
    }
    if gpu.metal() {
        args.push(cfg("GGML_METAL", "ON"));
    }
    if gpu.vulkan() {
        args.push(cfg("GGML_VULKAN", "ON"));
        // `ggml-vulkan`'s `find_package(Vulkan)` resolves the *loader*; in
        // CI it found the version (header) but not the library. Anchor it
        // explicitly if we can locate `libvulkan.so` (see `vulkan_loader_lib`).
        if let Some(lib) = vulkan_loader_lib() {
            args.push(format!("-DVulkan_LIBRARY={}", lib.display()));
        }
    }
    // CPU base (always on) needs nothing: the base above already pins
    // every unlinked backend OFF (sticky cache included).
    if *tc == Toolchain::Msvc {
        // Force the MSVC toolset end-to-end: the *full path* to MSVC
        // `cl.exe` via `TLDL_CL` (a bare `cl` on the runner can resolve to
        // a preinstalled non-MSVC compiler, which made CMake emit a GNU
        // `libllama.a` the MSVC linker cannot read — LNK1143 "no symbol
        // for COMDAT section"). The generator is **Ninja**, not NMake: the
        // NMake generator crashed on the runner (`U1077 … 0x2`) in the
        // `vulkan-shaders-gen` ExternalProject subbuild — the same MSVC/
        // nmake instability that pinned `windows-2022`; Ninja is stable +
        // parallel (and is what the GNU path below already uses). The
        // *compiler* is still `cl`, so the archives stay MSVC `*.lib` (not
        // `lib*.a`); only the driver changes. `ninja` ships on the
        // `windows-2022` image.
        let cl = env::var("TLDL_CL").unwrap_or_else(|_| String::from("cl"));
        args.push(String::from("-G"));
        args.push(String::from("Ninja"));
        args.push(format!("-DCMAKE_C_COMPILER={}", cl));
        args.push(format!("-DCMAKE_CXX_COMPILER={}", cl));
    }
    if *tc == Toolchain::Gnu {
        args.push(String::from("-G"));
        args.push(String::from("Ninja"));
    }
    if *tc == Toolchain::Apple {
        // The C++ engines use `std::filesystem` (ggml-backend-dl.cpp) —
        // needs macOS 10.15+. Tauri's CLI forces `MACOSX_DEPLOYMENT_TARGET=
        // 10.13` (it overrides the workflow env for its own `tauri build`,
        // and that value leaks into this build script's `env`), which breaks
        // `std::filesystem` ("introduced in macOS 10.15"); so pin the CMake
        // deployment target to 11.0 here (arm64 reality) — NOT from the env.
        // (The workflow env still drives *bare-cargo* rustc — inert in CI now
        // that the `tldl-llm` pre-stage is gone; it drives a local `cargo
        // build`.)
        args.push(String::from("-DCMAKE_OSX_DEPLOYMENT_TARGET=11.0"));
    }
    run_cmake(&cmake, &args, "configure llama.cpp", tc)?;

    let bargs: Vec<String> = vec![
        String::from("--build"),
        f(build_dir),
        String::from("--config"),
        String::from("Release"),
    ];
    run_cmake(&cmake, &bargs, "build llama.cpp", tc)?;

    // Diagnostic (LNK1143 "invalid or corrupt file: no symbol for COMDAT
    // section" on Windows): report exactly which `llama` archive the final
    // Rust link will read, and its size — a truncated or wrong-flavor
    // archive (e.g. a GNU `libllama.a` where the MSVC link expects
    // `llama.lib`) shows up here.
    if let Some(llama_lib) = find_archive_under(build_dir, "llama") {
        let size = std::fs::metadata(&llama_lib).map(|m| m.len()).unwrap_or(0);
        println!("cargo:warning=llama archive = {} ({} bytes)", llama_lib.display(), size);
    }

    // Renames the `ggml*` archives (prefixed `tldl_` copies) and exposes
    // all archive folders to the Rust link.
    let renamed = rename_ggml_archives(build_dir);
    for d in archive_dirs(build_dir) {
        println!("cargo:rustc-link-search=native={}", d.to_string_lossy());
    }
    Ok(renamed)
}

/// All folders (under `root`, including itself) containing an archive
/// `.a`/`.lib` — search path for `rustc-link-search`.
fn archive_dirs(root: &Path) -> Vec<std::path::PathBuf> {
    let mut dirs: Vec<std::path::PathBuf> = Vec::new();
    let mut entries = Vec::new();
    if let Ok(rd) = std::fs::read_dir(root) {
        for e in rd.flatten() {
            entries.push(e.path());
        }
    }
    for p in entries {
        if p.is_dir() {
            dirs.extend(archive_dirs(&p));
        } else if p.extension().is_some_and(|e| e == "a" || e == "lib") {
            if let Some(d) = p.parent() {
                let dp = d.to_path_buf();
                if !dirs.iter().any(|x| x == &dp) {
                    dirs.push(dp);
                }
            }
        }
    }
    dirs
}

/// Copies `src` to `dst` overwriting: the renamed archives are placed
/// *in situ* next to the originals; an incremental `cmake --build`
/// recompiles the originals without touching the copies — they must be
/// re-synced on every build, otherwise we link against a stale copy
/// (e.g. still compiled with OpenMP: orphan `GOMP_*` / `omp_get_*`
/// symbols at the final link).
fn overwrite_copy(src: &Path, dst: &Path) {
    let _ = std::fs::remove_file(dst);
    let _ = std::fs::copy(src, dst);
}

/// Under `dir`, copies each `ggml*.a`/`.lib` archive to a `tldl_`
/// prefixed variant (without overwriting the original) and returns the
/// link names, sorted (link order: `ggml` before `ggml-base`, before
/// `ggml-cpu`, …).
fn rename_ggml_archives(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    if !dir.exists() {
        return names;
    }
    let mut entries = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            entries.push(e.path());
        }
    }
    for p in entries {
        if p.is_dir() {
            names.extend(rename_ggml_archives(&p));
            continue;
        }
        let (Some(stem), Some(ext)) =
            (p.file_stem().and_then(|s| s.to_str()), p.extension().and_then(|e| e.to_str()))
        else {
            continue;
        };
        let canon = stem.strip_prefix("lib").unwrap_or(stem);
        if !(ext == "a" || ext == "lib") || !canon.starts_with("ggml") {
            continue;
        }
        let prefix = if ext == "a" { "lib" } else { "" };
        let copy = p.with_file_name(format!("{prefix}tldl_{canon}.{ext}"));
        overwrite_copy(&p, &copy);
        names.push(format!("tldl_{canon}"));
    }
    names.sort();
    names.dedup();
    names
}

/// First archive under `root` whose canonical stem is `stem`
/// (`lib<stem>.a` / `<stem>.lib`), breadth-first.
fn find_archive_under(root: &Path, stem: &str) -> Option<std::path::PathBuf> {
    let mut queue = vec![root.to_path_buf()];
    while let Some(d) = queue.pop() {
        let mut entries = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&d) {
            for e in rd.flatten() {
                entries.push(e.path());
            }
        }
        for p in entries {
            if p.is_dir() {
                queue.push(p);
                continue;
            }
            let (Some(s), Some(ext)) = (
                p.file_stem().and_then(|s| s.to_str()),
                p.extension().and_then(|e| e.to_str()),
            ) else {
                continue;
            };
            let canon = s.strip_prefix("lib").unwrap_or(s);
            if canon == stem && (ext == "a" || ext == "lib") {
                return Some(p);
            }
        }
    }
    None
}

/// Folder of the CUDA import libs (`cudart.lib`/`cublas.lib`/`cuda.lib`
/// under `lib/x64` on Windows, `libcudart.so`/`libcublas.so`/`libcuda.so`
/// under `lib64` on Linux, `lib` on macOS) — `rustc-link-search` for the
/// `cudart`/`cublas`/`cuda` `#[link]` of the `ggml-cuda`/`tldl_ggml-cuda`
/// backends.
fn cuda_lib_dir() -> Option<std::path::PathBuf> {
    let root = env::var_os("CUDA_PATH").or(env::var_os("CUDAToolkit_ROOT"))?;
    let dir = if cfg!(target_os = "windows") {
        Path::new(&root).join("lib/x64")
    } else if cfg!(target_os = "macos") {
        Path::new(&root).join("lib")
    } else {
        Path::new(&root).join("lib64")
    };
    if dir.exists() {
        Some(dir)
    } else {
        None
    }
}

/// The Vulkan *loader* (`libvulkan.so`) — an explicit `Vulkan_LIBRARY`
/// anchor for `ggml-vulkan`'s `find_package(Vulkan)`. In CI the version/
/// header resolved (from `VULKAN_SDK` on the include path) but the
/// library did not, because on Linux the loader is NESTED at
/// `<SDK>/lib/VulkanLoader/lib/libvulkan.so` — a path `find_library`
/// (driven by `CMAKE_PREFIX_PATH=VULKAN_SDK`, which searches `<prefix>/lib`)
/// never reaches. Pre-filling the `Vulkan_LIBRARY` cache var short-circuits
/// `find_library` (documented CMake behavior: no search if the var is set),
/// so `FindVulkan` then only verifies the file. `libvulkan.so` / `libvulkan.so.1`
/// (the soname symlink or its parent — both link). On Windows / macOS the
/// loader is not a `libvulkan.so` here, so this returns `None` (the loader
/// resolves on its own there — no anchoring needed).
fn vulkan_loader_lib() -> Option<std::path::PathBuf> {
    let sdk = env::var_os("VULKAN_SDK")?;
    for sub in ["lib/VulkanLoader/lib", "lib", "lib64"] {
        for name in ["libvulkan.so", "libvulkan.so.1"] {
            let p = Path::new(&sdk).join(sub).join(name);
            if p.exists() {
                return Some(p);
            }
        }
    }
    None
}

/// `CUDA_CUDART` anchoring for `TLDL_GPU=cuda` under Windows.
///
/// With the GNU toolchain (x86_64-pc-windows-gnu), `FindCUDAToolkit`
/// (CMake ≥ 4) does not search `lib/x64`: the target architecture
/// `X8664` is not in the set accepted by the module (`AMD64`/`x64`/
/// `ARM64EC`), so `cudart.lib` is "not found" and the toolkit declared
/// absent — even though the toolkit is right there. Pre-filling
/// `CUDA_CUDART` (cache variable `-D`) short-circuits the
/// `find_library` (documented behavior: no search if the variable is
/// already set), and the module derives everything else
/// (`CUDAToolkit_LIBRARY_DIR`, `CUDA::*` targets). Outside Windows, no
/// anchoring: the module resolves `lib64` on its own.
fn cuda_cudart_anchor() -> Result<Option<String>, String> {
    if !cfg!(target_os = "windows") {
        return Ok(None);
    }
    let root = env::var_os("CUDA_PATH")
        .or(env::var_os("CUDAToolkit_ROOT"))
        .ok_or("TLDL_GPU=cuda : CUDA_PATH (ou CUDAToolkit_ROOT) non défini — pointez-le sur le toolkit CUDA (ex. C:\\Program Files\\NVIDIA GPU Computing Toolkit\\CUDA\\v13.5).")?;
    let cudart = Path::new(&root).join("lib/x64/cudart.lib");
    if !cudart.exists() {
        return Err(format!("TLDL_GPU=cuda : {cudart:?} introuvable — installation CUDA incomplet ?"));
    }
    Ok(Some(format!("-DCUDA_CUDART={}", cudart.to_string_lossy().into_owned())))
}

/// Configure + build of whisper.cpp as static libs. `gpu`: gate F10
/// (`GGML_*` option of the GPU backend on whisper.cpp's ggml).
fn build_whisper(
    src: &Path,
    build_dir: &Path,
    tc: &Toolchain,
    gpu: &GpuSet,
) -> Result<(), String> {
    let cmake = find_cmake()
        .ok_or("CMake introuvable. Installez-le (Windows : `winget install Kitware.CMake` ; macOS : `brew install cmake`) — requis pour compiler whisper.cpp.")?;

    let cfg = |name, val| {
        let mut a = vec![String::from("-D")];
        a.push(format!("{}={}", name, val));
        a.join("")
    };

    // Configure.
    let mut args: Vec<String> = vec![
        String::from("-S"),
        src.to_string_lossy().into_owned(),
        String::from("-B"),
        build_dir.to_string_lossy().into_owned(),
        cfg("CMAKE_BUILD_TYPE", "Release"),
        cfg("BUILD_SHARED_LIBS", "OFF"),
        cfg("WHISPER_BUILD_EXAMPLES", "OFF"),
        cfg("WHISPER_BUILD_TESTS", "OFF"),
        cfg("WHISPER_BUILD_SERVER", "OFF"),
        // No OpenMP runtime to bundle (the CPU backend has its own threadpool).
        cfg("GGML_OPENMP", "OFF"),
        // ccache (WinLibs) is on the PATH: ggml sets it as
        // RULE_LAUNCH_COMPILE, which breaks MSVC's dependency scan (e.g.
        // xxhash) and the parsing of nvcc arguments. Cut for a
        // reproducible build, without cache.
        cfg("GGML_CCACHE", "OFF"),
        // F10: pin every backend we do NOT link OFF (single source of
        // truth); the `match gpu` below turns ON exactly the one
        // `TLDL_GPU` links. Without this the Apple ggml defaults
        // (METAL/BLAS/ACCELERATE ON) make the core `ggml-backend-reg.cpp`
        // reference `ggml_backend_*_reg` of archives we never link
        // (undefined symbols at the final link); the explicit OFF also
        // beats a sticky CMake cache from a prior GPU configure in the
        // same build dir. `GGML_ACCELERATE` is pinned OFF too: its
        // vDSP/BLAS path in `ggml-cpu` did not build on the arm64 runner,
        // and it would skew with `GGML_BLAS=OFF` — so we build a
        // pure-CPU `ggml` (no Accelerate, no vDSP), which is portable and
        // needs no framework link (the `#[link Accelerate]` /
        // `framework=Accelerate` directives are now inert, kept for a
        // future vDSP revisit).
        cfg("GGML_CUDA", "OFF"),
        cfg("GGML_METAL", "OFF"),
        cfg("GGML_BLAS", "OFF"),
        cfg("GGML_ACCELERATE", "OFF"),
        cfg("GGML_VULKAN", "OFF"),
    ];
    // F10: GPU backend enabled at build time (never by default — C3).
    // Each backend in the set is turned ON; the unlinked ones stay OFF
    // from the base above (a later `-D` wins, so `GGML_<X>=ON` overrides
    // the earlier `OFF`).
    if gpu.cuda() {
        args.push(cfg("GGML_CUDA", "ON"));
        // No CUDA VMM: `ggml-cuda` then references no CUDA *driver* API
        // (`cu*`) — so no `libcuda.so`/`cuda.lib` import (absent from the
        // toolkit: `lib64/stubs/` only) and no hard load-time dep on the
        // driver (C3: the binary must load on a GPU-less machine). The
        // driver is dlopen'd by cublas/cudart at first use, failing
        // gracefully -> no CUDA device -> Vulkan/CPU fallback.
        args.push(cfg("GGML_CUDA_NO_VMM", "ON"));
        // `TLDL_CUDA_ARCHS` (CI, no GPU at build time): a lean modern-NVIDIA
        // set instead of ggml's default (which adds Blackwell 120a/121a +
        // `native` probing -> a long nvcc pass on a GPU-less runner).
        // Unset/empty locally -> ggml's `native`/default (a dev box with a
        // card compiles `native`). Built inline (NOT via `cfg`): the inferred
        // `cfg` closure would retain the `&str` borrow of `archs` (E0597);
        // `format!` yields an owned `String`, no borrow escapes into `args`.
        if let Ok(archs) = env::var("TLDL_CUDA_ARCHS") {
            if !archs.trim().is_empty() {
                args.push(format!("-DCMAKE_CUDA_ARCHITECTURES={}", archs));
            }
        }
        if let Some(a) = cuda_cudart_anchor()? {
            args.push(a);
        }
        if *tc == Toolchain::Gnu {
            let gpp = gnu_gpp().ok_or("TLDL_GPU=cuda : g++ du toolchain MinGW introuvable — requis comme compilateur hôte CUDA (CMAKE_CUDA_HOST_COMPILER).")?;
            let gpp_path = gpp.to_string_lossy().into_owned();
            // Built inline (not via `cfg`): the inferred `cfg` closure
            // would retain the `&gpp_path` borrow (E0597) — `format!`
            // yields an owned `String`, no borrow escapes into `args`.
            args.push(format!("-DCMAKE_CUDA_HOST_COMPILER={}", gpp_path));
        }
    }
    if gpu.metal() {
        args.push(cfg("GGML_METAL", "ON"));
    }
    if gpu.vulkan() {
        args.push(cfg("GGML_VULKAN", "ON"));
        // `ggml-vulkan`'s `find_package(Vulkan)` resolves the *loader*; in
        // CI it found the version (header) but not the library. Anchor it
        // explicitly if we can locate `libvulkan.so` (see `vulkan_loader_lib`).
        if let Some(lib) = vulkan_loader_lib() {
            args.push(format!("-DVulkan_LIBRARY={}", lib.display()));
        }
    }
    // CPU base (always on) needs nothing: the base above already pins
    // every unlinked backend OFF (sticky cache included).
    if *tc == Toolchain::Msvc {
        // Force the MSVC toolset end-to-end (cf. `build_llama`): full
        // path to MSVC `cl.exe` via `TLDL_CL` + the **Ninja** generator
        // (NOT NMake — it crashed `U1077 … 0x2` in the `vulkan-shaders-
        // gen` subbuild on this runner; see `build_llama`), so the
        // archives come out as MSVC `*.lib` (a GNU `lib*.a` breaks the
        // MSVC link — LNK1143). `ninja` ships on the `windows-2022` image.
        let cl = env::var("TLDL_CL").unwrap_or_else(|_| String::from("cl"));
        args.push(String::from("-G"));
        args.push(String::from("Ninja"));
        args.push(format!("-DCMAKE_C_COMPILER={}", cl));
        args.push(format!("-DCMAKE_CXX_COMPILER={}", cl));
    }
    if *tc == Toolchain::Gnu {
        // `ninja` is provided by WinLibs; CMake finds it on the PATH
        // (prefixed below by `run_cmake`).
        args.push(String::from("-G"));
        args.push(String::from("Ninja"));
    }
    if *tc == Toolchain::Apple {
        // The C++ engines use `std::filesystem` (ggml-backend-dl.cpp) —
        // needs macOS 10.15+. Tauri's CLI forces `MACOSX_DEPLOYMENT_TARGET=
        // 10.13` (it overrides the workflow env for its own `tauri build`,
        // and that value leaks into this build script's `env`), which breaks
        // `std::filesystem` ("introduced in macOS 10.15"); so pin the CMake
        // deployment target to 11.0 here (arm64 reality) — NOT from the env.
        // (The workflow env still drives *bare-cargo* rustc — inert in CI now
        // that the `tldl-llm` pre-stage is gone; it drives a local `cargo
        // build`.)
        args.push(String::from("-DCMAKE_OSX_DEPLOYMENT_TARGET=11.0"));
    }
    run_cmake(&cmake, &args, "configure", tc)?;

    // Build (Release; `--config` ignored by single-config generators).
    let bargs: Vec<String> = vec![
        String::from("--build"),
        build_dir.to_string_lossy().into_owned(),
        String::from("--config"),
        String::from("Release"),
        String::from("--target"),
        String::from("whisper"),
    ];
    run_cmake(&cmake, &bargs, "build", tc)?;
    Ok(())
}

fn run_cmake(cmake: &Path, args: &[String], what: &str, tc: &Toolchain) -> Result<(), String> {
    let mut cmd = Command::new(cmake);
    for a in args {
        cmd.arg(a);
    }
    if *tc == Toolchain::Gnu {
        // The MinGW toolchain must be visible to CMake, ninja and gcc.
        if let Some(dir) = gnu_dir() {
            let mut p = dir.to_string_lossy().into_owned();
            p.push_str(&format!(";{}", env::var("PATH").unwrap_or_default()));
            cmd.env("PATH", p);
        }
    }
    let out = cmd
        .output()
        .map_err(|e| format!("lancement de cmake ({}) impossible : {}", what, e))?;
    if !out.status.success() {
        // stdout too: the configure log (compiler/generator identification)
        // is what a failure needs to be diagnosed.
        let mut log = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if !err.is_empty() {
            log.push_str("\n");
            log.push_str(&err);
        }
        return Err(format!("cmake ({}) a échoué :\n{}", what, log));
    }
    Ok(())
}

/// `PATH` separator: `;` (Windows), `:` (Linux/macOS).
fn path_sep() -> char {
    if env::consts::OS == "windows" {
        ';'
    } else {
        ':'
    }
}

/// CMake: `TLDL_CMAKE` variable, PATH, then the standard winget location.
fn find_cmake() -> Option<std::path::PathBuf> {
    if let Ok(p) = env::var("TLDL_CMAKE") {
        let pb = Path::new(&p).to_path_buf();
        if pb.exists() {
            return Some(pb);
        }
    }
    let exe = format!("cmake{}", std::env::consts::EXE_SUFFIX);
    if let Ok(path) = env::var("PATH") {
        for dir in path.split(path_sep()) {
            let c = Path::new(&dir).join(&exe);
            if c.exists() {
                return Some(c);
            }
        }
    }
    let guess = format!(
        "C:\\Program Files\\CMake\\bin\\{}",
        exe
    );
    let gp = Path::new(&guess);
    if gp.exists() {
        return Some(gp.to_path_buf());
    }
    None
}

/// Candidate `bin` folders for a MinGW/WinLibs toolchain.
fn gnu_candidates() -> Vec<std::path::PathBuf> {
    let mut v = Vec::new();
    if let Ok(d) = env::var("TLDL_MINGW_DIR") {
        v.push(Path::new(&d).to_path_buf());
    }
    let exe = format!("x86_64-w64-mingw32-g++{}", std::env::consts::EXE_SUFFIX);
    if let Ok(path) = env::var("PATH") {
        for dir in path.split(path_sep()) {
            let d = Path::new(&dir).to_path_buf();
            if d.join(&exe).exists() {
                v.push(d);
            }
        }
    }
    // Current location on this machine (junction to the WinLibs winget package).
    let guess = Path::new(r"C:\Users\jeanp\tools\mingw64");
    if guess.join(&exe).exists()
        || guess.join(format!("g++{}", std::env::consts::EXE_SUFFIX)).exists()
    {
        v.push(guess.to_path_buf());
    }
    v
}

fn gnu_dir() -> Option<std::path::PathBuf> {
    gnu_candidates().into_iter().find(|d| d.exists())
}

/// C compiler (gcc) of the MinGW toolchain, if it exists.
fn gnu_gcc() -> Option<std::path::PathBuf> {
    let d = gnu_dir()?;
    let gcc_exe = format!("gcc{}", std::env::consts::EXE_SUFFIX);
    let names = [
        "gcc",
        "x86_64-w64-mingw32-gcc",
        gcc_exe.as_str(),
    ];
    for n in names {
        let p = d.join(format!("{}{}", n, std::env::consts::EXE_SUFFIX));
        if p.exists() {
            return Some(p);
        }
    }
    None
}

/// C++ compiler (g++) of the MinGW toolchain, if it exists.
/// `nvcc` does not know the GNU toolchain: without
/// `CMAKE_CUDA_HOST_COMPILER`, it looks for `cl.exe` (MSVC) and the
/// CUDA identification fails.
fn gnu_gpp() -> Option<std::path::PathBuf> {
    let d = gnu_dir()?;
    let gpp_exe = format!("g++{}", std::env::consts::EXE_SUFFIX);
    let names = [
        "g++",
        "x86_64-w64-mingw32-g++",
        gpp_exe.as_str(),
    ];
    for n in names {
        let p = d.join(format!("{}{}", n, std::env::consts::EXE_SUFFIX));
        if p.exists() {
            return Some(p);
        }
    }
    None
}

/// Does a usable C++ toolchain exist (Apple, MSVC, MinGW or GCC/Linux)?
fn find_toolchain() -> Option<Toolchain> {
    // Apple (macOS): system compiler `/usr/bin/c++` (clang++) —
    // Xcode Command Line Tools. The build is done on the Mac (C2); no
    // Ninja (CMake's default generator, Unix Makefiles, is enough).
    if env::consts::OS == "macos" {
        if Path::new("/usr/bin/c++").exists() {
            return Some(Toolchain::Apple);
        }
        return None;
    }
    // GCC (Linux): `cc`/`gcc` (CMake's default compiler).
    if env::consts::OS == "linux" {
        if Path::new("/usr/bin/cc").exists() || Path::new("/usr/bin/gcc").exists() {
            return Some(Toolchain::Gcc);
        }
        return None;
    }
    // MSVC: cl.exe on the PATH (Developer Command Prompt) or an MSVC v14x in place.
    let cl = format!("cl{}", std::env::consts::EXE_SUFFIX);
    if let Ok(path) = env::var("PATH") {
        for dir in path.split(path_sep()) {
            if Path::new(&dir).join(&cl).exists() {
                return Some(Toolchain::Msvc);
            }
        }
    }
    let roots = [
        r"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Tools\MSVC",
        r"C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Tools\MSVC",
        r"C:\Program Files\Microsoft Visual Studio\2022\Professional\VC\Tools\MSVC",
        r"C:\Program Files\Microsoft Visual Studio\2022\Enterprise\VC\Tools\MSVC",
    ];
    for root in roots {
        if let Ok(rd) = std::fs::read_dir(root) {
            for _e in rd.flatten() {
                return Some(Toolchain::Msvc);
            }
        }
    }
    // MinGW / WinLibs.
    if gnu_dir().is_some() {
        return Some(Toolchain::Gnu);
    }
    None
}

/// Collects under `dir` the CMake archives (whisper, ggml, ggml-base,
/// ggml-cpu). Returns (canonical stem, path) — `lib` prefix removed.
fn collect_link_libs(dir: &Path) -> Vec<(String, std::path::PathBuf)> {
    let mut out = Vec::new();
    if !dir.exists() {
        return out;
    }
    walk_collect(dir, &mut out);
    out
}

fn walk_collect(dir: &Path, out: &mut Vec<(String, std::path::PathBuf)>) {
    let mut entries = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            entries.push(e.path());
        }
    }
    for p in entries {
        if p.is_dir() {
            walk_collect(&p, out);
        } else if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
            let canon = stem.strip_prefix("lib").unwrap_or(stem);
            // F10: the GPU stems are only found if `TLDL_GPU` made
            // the corresponding archive compile (otherwise absent from the build).
            if matches!(
                canon,
                "whisper" | "ggml" | "ggml-base" | "ggml-cpu"
                    | "ggml-cuda" | "ggml-metal" | "ggml-vulkan"
            )
            && p.extension().is_some_and(|e| e == "a" || e == "lib")
            {
                out.push((canon.to_string(), p));
            }
        }
    }
}
