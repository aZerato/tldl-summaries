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
- **Bundled FFmpeg** (C5). A prebuilt `ffmpeg` + `ffprobe` per target is
  downloaded into `assets/ffmpeg/<target>/` before bundling. This step is
  **best-effort** (`continue-on-error`): if it fails, the release still
  builds and the app falls back to a system FFmpeg on `PATH` (`media.rs`).
  See **FFmpeg source** to pin a specific build.
- **ONNX Runtime** is committed under `assets/onnxruntime/<target>/`; the
  app **models** are not part of the bundle (opt-in at runtime, F11).

## `tldl-llm` is shipped via `externalBin`

`llm/mod.rs` spawns `tldl-llm` **next to the executable** (§5.2). It is a
separate cargo binary, so the CI stages it where `bundle.externalBin`
(`tauri.conf.json`) expects it:

```
cargo build --release            # builds `tldl` AND `tldl-llm`
target/release/tldl-llm[.exe]  ──►  src-tauri/binaries/<target_triple>/tldl-llm[.exe]
tauri build                      # the bundle picks it up via externalBin
```

`src-tauri/binaries/` is gitignored (rebuilt on every run). Without this,
the installers would boot but every summary would fail (missing LLM).

## Per-target toolchain notes

- **Windows** enters the VS dev shell (`Enter-VsDevShell`) to expose
  `cl.exe` + `INCLUDE` / `LIB` to `build.rs` (CMake + **Ninja**, MSVC),
  then persists them to the job env. This mirrors the local `dev-gpu.ps1` /
  `cargo-env.ps1` setup.
- **Linux** installs `ninja-build` + the webview deps
  (`libwebkit2gtk-4.1-dev`, `libappindicator3-dev`, `librsvg2-dev`,
  `patchelf`, `xdg-utils`) needed by the Tauri Linux webview.
- **macOS** uses the preinstalled Xcode CLT (`clang`) + CMake; both Apple
  targets are installed up front.

## Publishing a draft

The release is created as a **draft** (`draft: true`). To publish:

- GitHub UI: **Releases → ⋯ → Edit → uncheck "Draft"**, or
- `gh release edit v<version> --draft=false`.

`permissions: contents: write` + the auto-injected `GITHUB_TOKEN` grant the
write; **no extra secret** is needed.

## FFmpeg source

Prebuilt builds come from **BtbN/FFmpeg-Builds** (*latest* release), matched
per architecture token (`win64` / `linux64` / `macos64` / `macosarm64`).
This is dynamic on purpose (no dead links). To pin an exact build, replace
the "Fetch FFmpeg" step's *latest* lookup with a fixed asset URL (or tag)
per target, and keep it reproducible.

## Changing the pipeline

- **Bump a version** → edit `version` in `src-tauri/tauri.conf.json`.
- **Upgrade an engine** → bump `WHISPER_SHA` / `LLAMA_SHA` (workflow `env`)
  *and* your local `vendor/` clones.
- **Pin the FFmpeg build** → see **FFmpeg source** above.
- **Add / remove a target** → edit the `matrix.include` list (`os`,
  `target`, `triple`, `ffmpeg_arch`, `files`).
