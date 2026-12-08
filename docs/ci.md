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
still run on a Mac as before). `TLDL_GPU` is left at its `cpu` default for
every target (GPU builds stay a local/dev concern, §5.2 / F10).

## Versioning

The release tag is `v<version>` where `<version>` is the `version` field of
`src-tauri/tauri.conf.json` (read at the top of the workflow). It is a
**rolling** release: each push to `master` rebuilds and refreshes the
`v<current-version>` draft. To ship a new version, bump `version` in
`tauri.conf.json` and push — a new `vX.Y.Z` draft appears.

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

## `tldl-llm` is shipped via `externalBin`

`llm/mod.rs` spawns `tldl-llm` **next to the executable** (§5.2). To ship it
in a release bundle, it is bundled via `bundle.externalBin`. But `tauri_build`
**verifies and copies** `externalBin` on every cargo build — so it must be
staged *before* the app build, yet it is itself built by cargo. Two things
keep this from breaking local builds:

- **`externalBin` is CI-injected, not in the shared config.** It lives only in
  `src-tauri/tauri.ci.conf.json`, merged in by the Tauri CLI via
  `--config src-tauri/tauri.ci.conf.json` (the CLI sets `TAURI_CONFIG`, which
  `tauri_build` merges). A bare local `cargo build`/`test`/`tauri build` has no
  `externalBin` → no check → unaffected. Locally, `tldl-llm` is just a cargo
  sibling of the app (`target/<profile>/tldl-llm`), found "next to the
  executable" as usual.
- **The CI pre-stages it.** Order in the workflow:
  1. `cargo build --release --bin tldl-llm` — bare cargo (no `externalBin`),
     builds `tldl-llm` + the C engines → `target/release/tldl-llm[.exe]`.
  2. Stage: `cp target/release/tldl-llm[.exe]` →
     `src-tauri/binaries/tldl-llm-<target-triple>[.exe]`.
  3. `tauri build --config src-tauri/tauri.ci.conf.json` — the app's cargo
     build now has `externalBin` (via `TAURI_CONFIG`); `binaries/tldl-llm-<triple>`
     exists, so the check passes and the bundle ships it.

Tauri resolves `externalBin` (`["binaries/tldl-llm"]`) by **name-suffix**
convention: for target `T` it looks for `binaries/tldl-llm-T[.ext]` in one
shared `binaries/` dir — the triple goes in the *file name*, not the path
(`{{target_triple}}` is **not** a Tauri placeholder). `src-tauri/binaries/`
is gitignored (rebuilt each run). Without the pre-stage the app build dies at
the `externalBin` check (the file does not exist yet); without the shipped
binary the installers boot but every summary fails (missing LLM).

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
  `-find` returns nothing on bleeding-edge images), **validates both
  `cl.exe` and `nmake.exe` are present** (hard-fails with a clear
  message otherwise), and persists the **full `cl.exe` path** as
  `TLDL_CL` + **exactly two dirs on `PATH`** — the **x64 MSVC bin**
  (`cl`/`nmake`) and the **x64 Windows Kits/SDK bin** (`rc`/`mt`). CMake's
  NMake generator resolves `cl`/`nmake`/`rc`/`mt` *by name*, so all four
  must be on the build step's `PATH`: persisting the dev-shell's *whole*
  added PATH would also drag in the **X86 MSVC bin**, whose x86
  `cl`/`nmake` NMake would pick up → the C++ engines built as **x86**
  `.lib` → `LNK4272` ("library machine type 'x86' conflicts with target
  machine type 'x64'") against the x64 Rust target. (And persisting only
  the MSVC bin left the SDK `rc`/`mt` missing → the "working compiler"
  ABI test failed:
  `rc` "The system cannot find the file specified", `link.exe` return
  `0xffffff`). `build.rs` pins that full path
  (`-DCMAKE_C/CXX_COMPILER=$TLDL_CL`) **and** the **NMake** generator,
  so CMake uses the MSVC toolset end-to-end and emits MSVC `*.lib`
  archives. A bare `cl` can resolve to a preinstalled *non-MSVC*
  compiler (which made CMake emit a **GNU** `libllama.a` the MSVC
  linker cannot read — LNK1143 "no symbol for COMDAT section"); the
  full path + NMake removes that ambiguity. A diagnostic prints the
  resolved `llama` archive (path + size); a CMake failure logs the
  configure stdout. Mirrors the local `dev-gpu.ps1` / `cargo-env.ps1`
  setup.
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
  (upstream tauri-apps/tauri#14796). The **Bundle** step runs with
  `--verbose`: without it, Tauri *swallows* linuxdeploy's stderr (bundler
  log level == Error) → only the generic "failed to run linuxdeploy"
  surfaces; `--verbose` streams it → the real error (a missing
  dependency, a flaky linuxdeploy download, ...) is visible.
- **macOS** uses the preinstalled Xcode CLT (`clang`) + CMake; the
  Apple-Silicon (`aarch64-apple-darwin`) target is installed up front.
  ggml (both engines) is built **pure-CPU**: `GGML_CUDA`/`GGML_METAL`/
  `GGML_BLAS`/`GGML_VULKAN` **and** `GGML_ACCELERATE` are all pinned
  `OFF` — the Apple ggml defaults (`METAL`/`BLAS`/`ACCELERATE` ON)
  would otherwise make the core `ggml-backend-reg.cpp` reference
  `ggml_backend_*_reg` of archives we never link (undefined symbols),
  and the `GGML_ACCELERATE` (vDSP/BLAS) path in `ggml-cpu` did not
  build on the arm64 runner, so vDSP is off (the `#[link Accelerate]`
  / `framework=Accelerate` directives are now inert — kept for a
  future vDSP revisit). cf. architecture.md §10 “CPU build pinned”.
  The **deployment target** is pinned `11.0`: the C++ engines use
  `std::filesystem` (`ggml-backend-dl.cpp`), which needs **10.15+**,
  but Tauri's CLI forces `MACOSX_DEPLOYMENT_TARGET=10.13` (overriding
  the env for its own `tauri build`, leaking into the build script),
  so `build.rs` pins the **CMake** target to `11.0` *independently*
  (`-DCMAKE_OSX_DEPLOYMENT_TARGET=11.0`); the workflow env
  (`MACOSX_DEPLOYMENT_TARGET=11.0`) drives *bare-cargo* rustc (e.g. the
  tldl-llm pre-stage). The arm64 build runs on 11.0+ only.

## Publishing a draft

The release is created as a **draft** (`draft: true`). To publish:

- GitHub UI: **Releases → ⋯ → Edit → uncheck "Draft"**, or
- `gh release edit v<version> --draft=false`.

`permissions: contents: write` + the auto-injected `GITHUB_TOKEN` grant the
write; **no extra secret** is needed.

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
  keep it reproducible.
- **macOS** — BtbN publishes **no** macOS builds (verified: none in any
  release of the repo), so the job installs Homebrew's `ffmpeg@7`
  (pinned major, native arm64 bottle) and stages it self-contained:
  transitive dylib closure (`otool`) into `lib/`, then every non-system
  install name REWRITTEN to `@executable_path/lib/<soname>` via
  `install_name_tool -change` — Homebrew's install names are absolute
  (`/opt/homebrew/opt/...`) and would only resolve on a Homebrew host,
  so the rewrite is mandatory (an `@rpath` add alone would not suffice).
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
