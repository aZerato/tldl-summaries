# TL;DL — tldl-summaries

Local audio/video summarization: file import → **transcription**
(whisper.cpp) + **structured summary** (llama.cpp), 100 % offline.

## Overview

![tldl](./docs/img/tldl-start.png)

Result of a transcription

![tldl](./docs/img/tldl-transcription.png)

Result of a summary for the expected context

![tldl](./docs/img/tldl-summary.png)

![tldl](./docs/img/tldl-summary-2.png)

History of your transcriptions

![tldl](./docs/img/tldl-history.png)

Creating custom contexts for your summaries

![tldl](./docs/img/tldl-context.png)

Configuration

![tldl](./docs/img/tldl-config-1.png)

![tldl](./docs/img/tldl-config-2.png)

![tldl](./docs/img/tldl-config-3.png)

👉 Project reference: [docs/](docs/) — architecture, features, models.

## Stack

- Shell: **Tauri 2** (Rust) + **React / TypeScript** (Vite)
- ASR: whisper.cpp v1.9.5 (vendored, CMake build + C shim)
- LLM: llama.cpp b10884 — dedicated `tldl-llm` binary (GGUF, Q4_K_M)
- Media: FFmpeg (probe + WAV 16 kHz mono conversion), **bundled**
- Diarization (F9): **ONNX Runtime** (loaded at runtime, `load-dynamic`)
  + Wespeaker fBank frontend + **clustering in Rust** — 100 % local
  speaker separation (ADR-008)
- Storage: SQLite (rusqlite, bundled)

## Dev prerequisites

- **Rust** (MSVC build tools on Windows) — to install: `winget install Rust`
- **Node 20+**
- Windows: **WebView2** (preinstalled on Win 11)
- **No FFmpeg to install**: the binaries are bundled in the repo
  (`assets/ffmpeg/<target>/`) and located automatically (bundle + dev) —
  `TLDL_FFMPEG_DIR` is only an override for E2E/tests

## Run (dev)

```
npm install
npm run tauri dev
```

The first `tauri dev` compiles the Rust crate (long the 1st time).

GPU build (CUDA on Windows): `npm run dev:gpu` — wrapper that sets
`TLDL_GPU=cuda` + `CUDA_PATH` and puts the CUDA `bin\x64` on the runtime
PATH (MSVC target required; see docs/architecture.md §10.1).

## Build (prod)

```
npm run tauri build
```

## Status

Post-MVP: MVP (F1 → F6 + F11) done, then F1/F10/F13/F14/F15/F16/F19
**validated in the app** (see [docs/README.md](docs/README.md)).

- **ASR**: whisper.cpp v1.9.5 integrated (CMake build + C shim, GPU via
  `TLDL_GPU`)
- **LLM**: llama.cpp b10884 integrated — dedicated `tldl-llm` binary,
  Markdown summary
- **FFmpeg**: bundled (`assets/ffmpeg/<target>/`), located
  automatically — no PATH or environment variable required
- **Diarization** (F9): ONNX Runtime at runtime (prebuilds
  `assets/onnxruntime/<target>/`, FFmpeg pattern), Wespeaker
  ECAPA-TDNN model (F11 opt-in), clustering in Rust — speaker
  separation, graceful degradation if model/ORT missing
- **Models**: local catalog + opt-in Hugging Face download (F11)
- **GPU** (F10): CUDA/Metal/Vulkan build via `TLDL_GPU` (default CPU),
  device detection, CPU fallback if GPU absent
- **Multilingual** (F20): FR/EN interface + summary language — a single
  `config.language` field (auto / fr / en) drives the interface, the ASR
  bias and the summary prompt (auto → FR interface by default)

See [docs/features.md](docs/features.md) for per-feature status.
