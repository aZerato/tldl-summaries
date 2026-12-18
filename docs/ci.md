# Release pipeline (CI)

TL;DL is released through **GitHub Actions**: every **push to `master`**
builds the Tauri app for the four target triples and creates / updates a
**draft** GitHub Release (`v<version>`) with the installers. Nothing is
auto-published — the release stays a *draft* until you publish it (below).

Workflow: `.github/workflows/release.yml`.

## Targets

| OS | Runner | Target | Bundle |
|---|---|---|---|
| Windows | `windows-latest` | `x86_64-pc-windows-msvc` (native) | NSIS `.exe` + WiX `.msi` |
| Linux | `ubuntu-22.04` | `x86_64-unknown-linux-gnu` (native) | `.AppImage` |
| macOS — Apple Silicon | `macos-latest` | `aarch64-apple-darwin` | `.dmg` |

macOS is built **on** the Apple-Silicon GitHub runners, for the **host**
arch (`aarch64-apple-darwin`) only: `build.rs` compiles the C++ engines for
the host and does not cross-compile them, so the Rust target must match the
host — no Intel (x86_64) macOS build is produced. This lifts the *local-only*
part of C2 (no local Mac is needed for a release; the local C2 build can
still run on a Mac as before). Each OS binary is built **with its GPU
backends** (`TLDL_GPU`, a per-OS set — see **GPU backends (F10)** below);
the CPU base is always compiled in, so every binary is viable on a
GPU-less machine.

## Versioning

The release tag is `v<version>` where `<version>` is the `version` field of
`src-tauri/tauri.conf.json` (read at the top of the workflow). It is a
**rolling** release: each push to `master` rebuilds and refreshes the
`v<current-version>` draft. To ship a new version, bump `version` in
`tauri.conf.json` and push — a new `vX.Y.Z` draft appears.

## Installer output paths (`matrix.files`)

Tauri 2 writes the installers under
`src-tauri/target/[<triple>/]release/bundle/` — with the `<triple>/`
segment **only** when the build is cross-targeted via `--target <triple>`
(macOS: `aarch64-apple-darwin`). Windows / Linux build for the **native**
target (`target: ''`) → `target/release/bundle/…`; macOS →
`target/aarch64-apple-darwin/release/bundle/…`. `matrix.files` MUST mirror
that. Installers are grouped into per-format subfolders — NSIS →
`bundle/nsis/`, WiX/MSI → `bundle/msi/` (Tauri's `WIX_OUTPUT_FOLDER_NAME`;
**not** `bundle/wix/`, which is only light.exe's *working* dir — the final
`.msi` is renamed out of it), AppImage → `bundle/appimage/`, dmg →
`bundle/dmg/` — and `matrix.files` must glob the real `<format>/` dir. The
old `target/bundle/…` (no `release/`) matched **nothing** → the jobs went
green but the draft came out with **zero assets** (silent empty draft). The
upload step now runs with `fail_on_unmatched_files: true`, so a path mismatch
fails the job loudly instead of shipping an empty draft.

## Dependencies fetched in CI (not committed)

The repo deliberately does **not** commit the heavy / binary inputs; CI
fetches them so the public repo stays lean and the build stays
reproducible:

- **`vendor/` — the C engines** (whisper.cpp + llama.cpp). Cloned at the
  **pinned SHAs** in the workflow `env:` (`WHISPER_SHA` / `LLAMA_SHA`).
  These MUST match your local `vendor/` clones — when you upgrade an engine
  locally, bump the SHAs here *and* in your local clone, together.
- **Bundled FFmpeg** (C5). A self-contained `ffmpeg` + `ffprobe` per target
  is staged into `assets/ffmpeg/<target>/` before bundling: Windows / Linux
  download a prebuilt release (BtbN); macOS installs Homebrew's `ffmpeg@7`
  (pinned major) and stages it with its dylib closure (BtbN publishes no
  macOS builds). These steps are **best-effort** (`continue-on-error`): if
  they fail, the release still builds and the app falls back to a system
  FFmpeg on `PATH` (`media.rs`). See **FFmpeg source**.
- **ONNX Runtime** is committed under `assets/onnxruntime/<target>/`; the
  app **models** are not part of the bundle (opt-in at runtime, F11).

## `tldl-llm` is auto-bundled (a `[[bin]]`)

`llm/mod.rs` spawns `tldl-llm` **next to the executable** (§5.2). To ship it
in a release bundle, `tldl-llm` is a **`[[bin]]` target** of the `tldl`
package (`src/tldl_llm_bin.rs`): the app build's `cargo build --bins`
compiles it into `target/`, and the Tauri bundler ships it next to the main
exe (the app finds it "next to the executable" as usual). No staging, no
`bundle.externalBin`.

It is **not** a `bundle.externalBin` on purpose. `externalBin` and the
auto-detected `[[bin]]` both install the same `tldl-llm.exe`; listing it in
*both* registers it a **second** time → WiX **ICE30** ("The target file
`tldl-llm.exe` is installed … by two different components … `tldl_llm.exe`
and `tldl_llm`. This breaks component reference counting") at `light.exe`.
Keeping it a plain `[[bin]]` (bundled **once**, by auto-detection) is the fix
(Tauri #14681 / the `wix_identifier` fix only makes each `@Id` legal, it does
not de-duplicate).

The two **dev** tools (`tldl-manifest`, `tldl-e2e`) are also `[[bin]]`
targets, so by default the bundler would ship them too. They are
`required-features = ["dev-tools"]`, so a release `tauri build` (feature
**off**) **neither builds nor bundles** them — every installer ships only
`tldl` + `tldl-llm`. Locally, build/run them with
`cargo build/run --features dev-tools --bin tldl-<tool>`
(architecture.md §10.2).

## Per-target toolchain notes

- **Windows** — the runner is **pinned `windows-2022`** (VS 2022 /
  stable MSVC 14.4x): `windows-latest` aliases to a bleeding-edge image
  (VS 2026 / 18.0 / MSVC 14.52) whose `link.exe` crashes on CMake's
  trivial "working compiler" test (U1077, return 0x2). The
  **MSVC toolchain** step is gated on `matrix.os == 'windows-2022'`
  (so it actually *runs* — a stale `windows-latest` gate skipped it and
  left `nmake`/`cl` off PATH → "nmake no such file"). It enters the VS
  dev shell with **`-Arch amd64`** (a bare `Enter-VsDevShell` entered the
  **x86** environment by default → `LIB=...\lib\x86` + x86 `cl` → the
  C++ engines built as x86 `.lib` → `LNK4272`), exposing `cl.exe` +
  `INCLUDE`/`LIB`,
  resolves the **MSVC bin dir** (`vswhere -find '…MSVC\*\bin\
  HostX64\x64'`, falling back to the dev-shell's `cl` on PATH — that
  `-find` returns nothing on bleeding-edge images), **validates
  `cl.exe` is present** (hard-fails with a clear message otherwise), and
  persists the **full `cl.exe` path** as `TLDL_CL` + **the dirs the
  build needs on `PATH`** — the **x64 MSVC bin** (`cl`), the **x64
  Windows Kits/SDK bin** (`rc`/`mt`), and the **Ninja** dir (the C++
  generator — located explicitly, since the image ships it via Chocolatey
  and a default-`PATH` drift must not break `-G Ninja`). CMake resolves
  `cl`/`rc`/`mt` *by name* (Ninja via `PATH`), so all must be on the
  build step's `PATH`: persisting the dev-shell's *whole* added PATH
  would also drag in the **X86 MSVC bin**, whose x86 `cl` would be
  picked up → the C++ engines built as **x86** `.lib` → `LNK4272`
  ("library machine type 'x86' conflicts with target machine type
  'x64'") against the x64 Rust target. (And persisting only the MSVC bin
  left the SDK `rc`/`mt` missing → the "working compiler" ABI test
  failed: `rc` "The system cannot find the file specified", `link.exe`
  return `0xffffff`). `build.rs` pins that full path
  (`-DCMAKE_C/CXX_COMPILER=$TLDL_CL`) **and the Ninja generator** (NOT
  NMake — the NMake generator crashed `U1077 … 0x2` in the
  `vulkan-shaders-gen` ExternalProject subbuild, the same MSVC/nmake
  instability that pinned `windows-2022`; Ninja is stable + parallel,
  and is what the GNU path already uses), so CMake uses the MSVC
  toolset end-to-end and emits MSVC `*.lib` archives. A bare `cl` can
  resolve to a preinstalled *non-MSVC* compiler (which made CMake emit a
  **GNU** `libllama.a` the MSVC linker cannot read — LNK1143 "no symbol
  for COMDAT section"); the full path + Ninja removes that ambiguity. A
  diagnostic prints the resolved `llama` archive (path + size); a CMake
  failure logs the configure stdout. Mirrors the local `dev-gpu.ps1` /
  `cargo-env.ps1` setup.
- **Linux** installs the webview deps (`libwebkit2gtk-4.1-dev`,
  `libappindicator3-dev`, `librsvg2-dev`, `patchelf`, `xdg-utils`)
  needed by the Tauri Linux webview, plus `build-essential` (gcc/cc) +
  `cmake` **explicitly** — `build.rs` compiles the C++ engines and must
  not rely on the image's preinstalled toolchain. Then builds with
  `cc`/`gcc` (`Toolchain::Gcc` in `build.rs`, CMake's default
  `Unix Makefiles`). The **AppImage bundle** runs with
  `APPIMAGE_EXTRACT_AND_RUN=1` + `NO_STRIP=true`: Tauri invokes
  `linuxdeploy` (itself an
  **AppImage**) to produce the `.AppImage`, and AppImages normally
  *FUSE-mount* to run — GitHub runners have **no `/dev/fuse`** (even
  with `libfuse2`). The var makes it *extract* and run instead of
  mounting. **`NO_STRIP=true`** is the real fix: linuxdeploy's
  *bundled* `strip` (binutils 2.35) crashes on the `.relr.dyn` sections
  of modern system libs (glibc ≥ 2.35, RELR) → "failed to run
  linuxdeploy" with no detail; `NO_STRIP` skips the strip pass
  (upstream tauri-apps/tauri#14796). If the AppImage step ever fails again,
  run that step with `--verbose`: without it, Tauri *swallows*
  linuxdeploy's stderr (bundler log level == Error) → only the generic
  "failed to run linuxdeploy" surfaces; `--verbose` streams it → the real
  error (a missing dependency, a flaky linuxdeploy download, ...) is
  visible.
- **macOS** uses the preinstalled Xcode CLT (`clang`) + CMake; the
  Apple-Silicon (`aarch64-apple-darwin`) target is installed up front.
  ggml (both engines) is built with **Metal ON** (`TLDL_GPU=metal`):
  `GGML_METAL` is turned ON by `build.rs` and `GGML_CUDA`/`GGML_BLAS`/
  `GGML_VULKAN` **and** `GGML_ACCELERATE` are pinned `OFF` — the Apple
  ggml defaults (`METAL`/`BLAS`/`ACCELERATE` ON) would otherwise make
  the core `ggml-backend-reg.cpp` reference `ggml_backend_*_reg` of
  archives we never link (undefined symbols), and the
  `GGML_ACCELERATE` (vDSP/BLAS) path in `ggml-cpu` did not build on
  the arm64 runner, so vDSP is off (the `#[link Accelerate]` /
  `framework=Accelerate` directives are now inert — kept for a future
  vDSP revisit). The `Foundation`/`Metal`/`MetalKit` frameworks and the
  ObjC runtime (`libobjc`) are carried **in-source** (as `#[link]` in
  `src/asr/mod.rs` + `src/tldl_llm_bin.rs`, in **both** binaries): the
  ggml-metal *static* archive references `MTL*` + `_objc_retain`/
  `_objc_release`/… that it does not propagate (clang does not
  auto-link `libobjc` outside Xcode), and the build script'
  `framework=`/`dylib=objc` do **not** reach the `tldl-llm` binary's
  link line (empirically that link carries the in-source `Accelerate`
  but not the build-script `Metal`) — only the in-source `#[link]`
  does. The metallib is **source-embedded** (`GGML_METAL_EMBED_LIBRARY`
  defaults to `GGML_METAL`), so the frameworks + `libobjc`
  (macOS-shipped) are the only
  runtime requirement. cf. architecture.md §10 “GPU optional (F10)”.
  The **deployment target** is pinned `11.0`: the C++ engines use
  `std::filesystem` (`ggml-backend-dl.cpp`), which needs **10.15+**,
  but Tauri's CLI forces `MACOSX_DEPLOYMENT_TARGET=10.13` (overriding
  the env for its own `tauri build`, leaking into the build script),
  so `build.rs` pins the **CMake** target to `11.0` *independently*
  (`-DCMAKE_OSX_DEPLOYMENT_TARGET=11.0`); the workflow env
  (`MACOSX_DEPLOYMENT_TARGET=11.0`) drives *bare-cargo* rustc — inert in CI
  now that the `tldl-llm` pre-stage is gone (it still drives a local
  `cargo build`). The arm64 build runs on 11.0+ only.

## Build caching (`target/`)

The build is heavy (the ~500 Rust dep crates **and** the two CMake C++
engines — whisper.cpp + llama.cpp ggml, incl. the nvcc CUDA objects and
the Vulkan shader-gen). A cold full build is ~3–4 h, which is
unacceptable for a "push each round" gate. So the job caches
`src-tauri/target` with `actions/cache` **immediately before** the
`Bundle (tauri build)` step. `target/` holds *both* the Rust dep
artifacts *and* build.rs' CMake build trees + engine archives (under
`out/` for GNU/GCC/Apple; under `<profile>/cbuild/` for MSVC — see
architecture.md). On a repeat push with **no Rust change**, the ~500
dep crates are a no-op (the dominant cost). The C++ is a no-op only
when the `vendor/` sources are byte-identical *and* untouched: `vendor/`
is re-cloned each run, so a **fresh** re-clone (new file mtimes) makes
Ninja rebuild the engines — to make the C++ fully incremental, cache
`vendor/` too (keyed by the SHAs) so it restores byte-identical.

- **Key** — `target-v1-<triple>-<gpu>-<TLDL_CUDA_ARCHS>-<hash
  (`Cargo.lock` + `build.rs`)>-<WHISPER_SHA>-<LLAMA_SHA>`: a fresh key
  on any change to the dep set, `build.rs`, the vendor SHAs, the GPU
  set, or the CUDA archs (so a vendor bump / arch change / build.rs
  edit forces a correct rebuild).
- **`restore-keys`** — falls back to the same `triple+gpu` prefix, so the
  Rust deps are reused even when the C++ must rebuild.
- **`continue-on-error`** — a `target/` over the ~10 GB cache cap
  degrades gracefully to *no* cache rather than breaking the build.

## GPU backends (F10)

Each OS binary is built **with its GPU backends** on top of the
always-compiled CPU base. The matrix `gpu` field is the
comma-separated **set** `build.rs` compiles in (`TLDL_GPU: ${{
matrix.gpu }}` on the `Bundle (tauri build)` step):

| OS | `gpu` | backends |
|---|---|---|
| Windows | `cuda,vulkan` | CPU + CUDA + Vulkan |
| Linux | `cuda,vulkan` | CPU + CUDA + Vulkan |
| macOS | `metal` | CPU + Metal |

Vulkan is the **cross-vendor** path (NVIDIA + AMD + Intel in one
binary); CUDA is the NVIDIA perf path; Metal is Apple-only (no
Vulkan/CUDA on macOS). `gpu.rs` picks the device at **runtime** and
falls back to CPU, so one binary serves GPU and GPU-less machines.

**Build-time toolchains** (a step per OS, gated on
`matrix.gpu != ''`, pinned + SHA256-verified like the actions):

- **Vulkan SDK 1.4.363.0** — `glslc` + the `vulkan` *loader*. Linux:
  the `vulkan_sdk.tar.xz` (SHA256-verified) extracted to
  `/opt/1.4.363.0/x86_64`; Windows: the `vulkansdk-windows-X64-
  1.4.363.0.exe` silent install (`--root`, invoked as `& ".\<exe>"` —
  a *bare* name is resolved against the PATH only, not the CWD). On
  Linux the *loader* (`libvulkan.so`) is NESTED at
  `<SDK>/lib/VulkanLoader/lib/` — a path `find_library` (driven by
  `CMAKE_PREFIX_PATH=VULKAN_SDK`) never reaches, so `build.rs` anchors
  `find_package(Vulkan)` with an explicit `-DVulkan_LIBRARY` and adds
  that nested folder to the final-link search path.
- **SPIRV-Headers** — `ggml-vulkan` needs `find_package(SPIRV-Headers
  CONFIG REQUIRED)`; the vendored ggml CMake appends `$ENV{VULKAN_SDK}`
  to `CMAKE_PREFIX_PATH`, so it is installed *into* the SDK prefix
  (header-only, tag `vulkan-sdk-1.4.363.0` = the SDK's commit).
- **CUDA toolkit 12.8.0** — `nvcc` + the import libs. `cuda` is a
  **hard** build dep (CMake `FATAL_ERROR` without it). Linux:
  the self-contained **`deb (local)`** repo (SHA256-verified) —
  `dpkg -i` + a pinned `apt-get install cuda-toolkit-12-8` into
  `/usr/local/cuda-12.8` (a `/usr/local/cuda` symlink is ensured);
  Windows: the `Jimver/cuda-toolkit` action (pinned by commit SHA),
  `method: local` — it downloads the FULL `.exe` (the same official
  URL) and runs it SILENT with ONLY the toolkit `sub-packages`
  (`nvcc`, `cudart`, `cublas`, `cublas_dev`, `thrust` — the action
  appends `_12.8` to each; no `thrust_dev`: the 12.8 table has
  `thrust_12.8` only — CUB ships under `thrust/cub`), SKIPPING the
  NVIDIA driver (no `Display.Driver`) — headless-safe: the runner is
  GPU-less and the default (no-subpackage) install would try the
  *driver*, which fails and ABORTS the whole install, leaving zero
  DLLs in the tree), into `C:\Program Files\NVIDIA GPU Computing
  Toolkit\CUDA\v12.8`; the action exports `CUDA_PATH` + `CUDA_PATH/bin`
  itself; a post-install `nvcc` check fails loud if the tree is
  empty. The runtime DLLs' exact folder is install-dependent — the
  staging step locates them by recursive search, not a fixed path). `CUDA_PATH` + `VULKAN_SDK`
  are persisted for the Bundle
  step; `glslc`/`nvcc` are put on that step's `PATH`.
- **`TLDL_CUDA_ARCHS=75;86;89`** — SASS native on the common consumer +
  datacenter cards (Turing 75, Ampere 86, Ada 89); the *rest*
  (Hopper 90, Blackwell 120/121) is covered by PTX forward-compat (JIT
  on first run, then cached) — zero functional loss. The nvcc pass
  (2 ggml-cuda backends, per arch) is cut ~40% vs the former
  `75;80;86;89;90`. Plain archs (no `-real`/`-virtual` suffix:
  SASS+PTX each, CMake-3.22-compatible), no `native`/Blackwell probing
  on a GPU-less runner.
- **macOS `metal`** needs no extra toolchain (system `clang++`).

These are **build-time** toolchains — but they are also the **source**
of the *runtime* GPU libs, which the installers bundle (below): the
"Stage GPU runtime libs" step (Windows) copies `cublas`/`cublasLt`/
`cudart` + the `vulkan` loader **out of these exact installs** into a
staged dir — zero drift between what the binary links and what it
loads. The Windows loader (`vulkan-1.dll`) is NOT part of the SDK
dev install (`lib\` holds the `vulkan-1.lib` *import* lib — a
different file): the SDK install also runs the Vulkan *runtime*,
which drops `vulkan-1.dll` into `C:\Windows\System32` — the step
looks there FIRST, else RECURSIVE-searches under `VULKAN_SDK` (a
layout may nest it), else a `VulkanRT` tree; a miss dumps both
`System32\vulkan-*.dll` and the SDK tree `*.dll` so a layout change
is a one-line fix.

**Runtime GPU libs — bundled in the installers.** The GPU binaries
*hard-import* `cublas64_12`/`cublasLt64_12`/`cudart64_12` (+ `vulkan-1`)
(Linux: the `libcublas.so.12`/`libcublasLt.so.12`/`libcudart.so.12`
trio + `libvulkan.so.1`): the dynamic loader resolves them at image
load, **before any Rust code runs**, so the installers must place them
where the loader looks — the *exe's own directory* (search n°1 on
Windows), not the resources tree (`<exe>\_up_`, never searched).
`build.rs` pins `GGML_CUDA_NO_VMM=ON`, so the only hard imports are
these 4 (+ system) — **no** CUDA *driver* import (`nvcuda.dll`/
`libcuda.so`); the driver is dlopen'd by cublas/cudart at first use,
which is what lets the binary *load* on a GPU-less machine (C3).
Per-OS mechanism (all wired in `tauri.conf.json` + the two files under
`src-tauri/bundle/`):

- **NSIS** — `bundle/nsh/gpu-runtime.nsh`, via
  `bundle > windows > nsis > installerHooks`.
  `NSIS_HOOK_PREINSTALL` fires in `Section Install` right after
  `SetOutPath $INSTDIR` → the 4 DLLs land **next to the exe**;
  `NSIS_HOOK_PREUNINSTALL` (start of `Section Uninstall`) `Delete`s
  them, so uninstall leaves no orphans.
- **MSI** — `bundle/wix/gpu-runtime.wxs`, via
  `bundle > windows > wix > fragmentPaths`. A WiX **fragment**:
  `DirectoryRef INSTALLDIR` (defined in the bundler's `main.wxs` =
  `ProgramFiles\<product>`) + `Component` `TldlGpuRuntimeLibs` (the 4
  `File`s). The fragment's contents are pulled into the product only
  when a `*Ref` links them in: `tauri.conf.json`'s STATIC
  `bundle > windows > wix > componentRefs` (`["TldlGpuRuntimeLibs"]`)
  renders a `<ComponentRef>` into the bundler's `External` Feature.
  A self-contained Feature inside the fragment would NOT work — light
  excludes an unreferenced fragment (silently, byte-identical MSI).
- **AppImage** — no custom step: the Bundle step exports
  `LD_LIBRARY_PATH=$VULKAN_SDK/{lib64,lib}:/usr/local/cuda/lib64`
  (both Vulkan-SDK subdirs, since the loader lands in either) so
  **linuxdeploy** (run by the Tauri bundler) resolves the hard
  DT_NEEDED libs and bundles them into the image's `lib/` (+ RUNPATH
  patch) — exactly the libs from the CI installs. A post-Bundle
  "Verify AppImage" step extracts the image (from a CLEAN TEMP CWD)
  and requires the 4 `.so`s to be present (catches a silent
  "linuxdeploy did not bundle"). The embedded runtime (AppImage/
  type2-runtime, embedded by appimagetool) HARDCODES the extraction
  target to `squashfs-root/` in the process CWD — no env/flag pins it
  (`APPIMAGE_EXTRACT_DIR` is ignored by the runtime; the 2nd
  positional arg is a file PATTERN, not a dir).
- **macOS DMG** — nothing to bundle: Metal is system frameworks.

**Why the two Windows files are CI-written (no env, no guard).** There is
no runtime guard — and none is possible:
- NSIS `File` is a **compile-time** directive; a runtime `${If}` cannot
  guard it (makensis would try to embed a file that doesn't exist), and
  the preprocessor `!if` is illegal inside a `!macro` body. So the
  empty-vs-full decision is made by the bundling process itself.
- The Tauri bundler runs **candle with a CLEARED environment** (only
  `SYSTEMROOT`/`TMP`/`TEMP`/`TAURI*` pass through), so a
  `<?if $(env.…)>` guard can never resolve either.

Hence the "Stage GPU runtime libs (Windows)" step **overwrites both
files** — but on **GPU jobs only** — baking the staged dir in:
- GPU job (`matrix.gpu != ''`): the `.nsh` gets the 4 `File`/`Delete`
  directives; the `.wxs`' component gets its 4 `File` entries;
- CPU-only job (the `TLDL_GPU=""` lever): it writes **nothing** — the
  checked-in defaults ARE the empty forms (empty NSIS macros / empty
  WiX component), so both installers build plain.

The static `componentRefs` reference must resolve on EVERY build,
which is why the checked-in WiX default keeps an EMPTY component of
the same Id rather than an empty fragment.

**Revert lever**: the toolchain steps and the backends are driven by
one value — set the matrix `gpu` to `''` for a pure-CPU binary (viable,
lean) without touching the steps (they gate on `matrix.gpu != ''`).
The staging step then does nothing, so the checked-in empty forms
build plain-CPU NSIS/MSI installers (and the binary has no hard
imports → the AppImage bundles nothing). macOS `metal` is unaffected
either way.

## Publishing a draft

The release is created as a **draft** (`draft: true`). To publish:

- GitHub UI: **Releases → ⋯ → Edit → uncheck "Draft"**, or
- `gh release edit v<version> --draft=false`.

`permissions: contents: write` + the auto-injected `GITHUB_TOKEN` grant the
write; **no extra secret** is needed.

## Hardening

- **Third-party actions pinned by SHA** (supply-chain): `softprops/
  action-gh-release` (v2.6.2), `actions/checkout` (v4), `actions/
  setup-node` (v4), `dtolnay/rust-toolchain` (stable branch HEAD). A pin
  bump requires re-resolving the ref SHA (the `v2`/`v4`/`stable` refs move).
- **`concurrency: release`** — a push to `master` **queues** behind an
  in-progress run (no `cancel-in-progress`: a 15-minute build must not be
  cancelled), so two runs never create/edit the same `v<version>` draft
  concurrently.
- **Upload gated on `if: success()`** — a failed build never creates or
  refreshes the draft (the old `!cancelled()` let a red job through).
- **`fail_on_unmatched_files: true`** on the upload — a `matrix.files` glob
  matching nothing fails the job instead of shipping an empty draft (see
  **Installer output paths** above).

The per-OS upload stays in each matrix job (the softprops pattern: each job
appends *its* installers to the shared draft — the action reuses the
existing release for the tag, deduplicates stray drafts, and **deletes +
re-uploads** any asset whose name it is about to upload, so a re-run
refreshes the draft in place instead of accumulating duplicates). A single
`needs: [build]` release job would force an artifact upload/download dance
per OS for no extra safety, so it is deliberately not used.

## FFmpeg source

- **Windows / Linux** — prebuilt from **BtbN/FFmpeg-Builds** (*latest*
  release, **STATIC** builds — the asset WITHOUT `-shared`), matched per
  architecture token (`win64` / `linux64`). Static = self-contained
  executables, **no** shared libs (verified on the current release:
  win64 `bin/` has only `*.exe`, 0 `.dll`; linux64 has `bin/{ffmpeg,
  ffprobe}` and **no** `lib/` at all). `media.rs` resolves the binaries
  at `assets/ffmpeg/<triple>/` (one level deep), so they are staged
  **flat** there (just `ffmpeg`/`ffprobe`[`.exe`], no `lib/`, no
  `patchelf`), then smoke-tested (`ffmpeg -version`). **Static over
  shared** because linuxdeploy could not resolve the shared build's
  *nested* `lib/*.so*` (the `Could not find dependency: libX.so.NN`
  that blocked the AppImage); static has nothing to resolve beyond
  system libs (linuxdeploy blacklists them; Windows ships them with the
  OS). Cost: the executables are large (~170 MB each → ~350 MB staged).
  Dynamic on purpose (no dead links); to pin an exact build, replace the
  step's *latest* lookup with a fixed asset URL (or tag) per target, and
  keep it reproducible. Extraction is `unzip` when present, else
  `python3 -m zipfile` — `unzip` is not guaranteed on the runner's bash
  (its absence is an exit 127 on the step).
- **macOS** — BtbN publishes **no** macOS builds (verified: none in any
  release of the repo), so the job installs Homebrew's `ffmpeg@7`
  (pinned major, native arm64 bottle) and stages it self-contained:
  transitive dylib closure (`otool`) into `lib/` — Homebrew's versioned
  sonames (`libavcodec.61.dylib`, …) are **symlinks** to the fully-
  versioned file, so the closure matches them **by name** and copies the
  **dereferenced** bytes (`cp -L`; a `-type f` find or a plain `cp` would
  miss / copy a dangling symlink the rewrite pass skips → the
  self-containment check below fails) — then every non-system
  install name REWRITTEN to `@executable_path/lib/<soname>` via
  `install_name_tool -change` — Homebrew's install names are absolute
  (`/opt/homebrew/opt/...`) and would only resolve on a Homebrew host,
  so the rewrite is mandatory (an `@rpath` add alone would not suffice) —
  and each dylib's **own** install name (LC_ID_DYLIB) is likewise
  rewritten with `install_name_tool -id`: `-change` only rewrites
  references *inside other files*, while `otool -L` prints a file's own
  install name as its first line, which the self-containment grep below
  would otherwise flag on **every** staged dylib.
  `lib/` is a sibling of `ffmpeg`/`ffprobe`, so `@executable_path` =
  their dir; no rpath and no `DYLD_LIBRARY_PATH` (`media.rs`). A
  self-containment check then fails the step if any `/opt/homebrew`
  reference survives (guards against a false-positive smoke test — the
  runner *has* Homebrew, so a plain `-version` run would pass there even
  if the staging were not self-contained). Ad-hoc signed (arm64 code
  must be signed to run), then smoke-tested (`ffmpeg -version`). To bump
  the major, change `ffmpeg@7` in the "Stage FFmpeg" step. The staged
  `lib/` closure adds roughly 100 MB to the `.dmg`.

## Changing the pipeline

- **Bump a version** → edit `version` in `src-tauri/tauri.conf.json`.
- **Upgrade an engine** → bump `WHISPER_SHA` / `LLAMA_SHA` (workflow `env`)
  *and* your local `vendor/` clones.
- **Pin the FFmpeg build** → see **FFmpeg source** above.
- **Add / remove a target** → edit the `matrix.include` list (`os`,
  `target`, `triple`, `ffmpeg_arch`, `files`).
