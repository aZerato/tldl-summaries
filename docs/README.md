# TL;DL — Project documentation

**TL;DL** (Too Long; Didn't Listen) — **cross-platform** application
(Windows / macOS / Linux): you feed it an **audio or video file**
(meeting, interview, team sync, podcast…) and it produces the
**summarized version** — **transcription** + **structured summary** —
using **100 % local AI models**: no Internet, no cloud, guaranteed
confidentiality.

> These files are the **living reference** of the project: every time a
> decision or a feature is finalized, the documents are updated. The key
> choices are tracked as ADRs with a status.

_Last updated: 2026-12-04_

## Index

| Document | Contents |
|---|---|
| [architecture.md](architecture.md) | Constraints, tech stack, repo layout, pipeline, decisions (ADR) |
| [features.md](features.md) | Features: MVP + roadmap, acceptance criteria, statuses |
| [models.md](models.md) | AI models: sizes, quantizations, hardware profiles, default values |
| [ci.md](ci.md) | Release pipeline: GitHub Actions (multi-OS build, draft release, dependency strategy) |

## Statuses

| Badge | Meaning |
|---|---|
| ✅ | Done / decided |
| 🔧 | In progress |
| 📋 | To do |
| ⏳ | To validate (recommendation put forward, not yet finalized) |
| 💡 | Idea (backlog) |

## Project status

- **Phase**: post-MVP — MVP (F1→F6 + F11) done; **F1/F2/F5/F6/F7/F10/
  F13/F14/F15/F16/F19 validated in the app**
- **In progress (🔧)**: F3 (correct FR on 3 speech-rate/noise profiles — to
  validate, the bench audio is EN)
- **Done (✅) this iteration**: **F12** (CPU + GPU bench — 5 / 10 / 30 min
  matrix, models.md §6), **F4** (< 60 s / 10 min **reached on
  GPU**: 12.7 s on RTX 4070 Ti SUPER; 246.5 s on CPU — viable but
  slow), **F9** (diarization — **kept, off by default**: F12 bench,
  the 3 models all fail on the 2 voices of the bakery dialogue —
  model/data limit, models.md §7), **F8** (export)
- **In code (to validate in the app)**: **F17** (remote LLM —
  OpenAI-compatible provider, opt-in "at your own risk") + **F18**
  (model outside the catalog via URL) — `Mode avancé` on the
  Configuration page, **F20** (multilingual FR/EN — `config.language`
  drives the interface, the ASR bias and the summary prompt; auto →
  FR interface by default)
- **To do**: F12 — other ASR models (F11 opt-in)
- **Finalized choices**: Tauri 2 + Rust · whisper.cpp · **llama.cpp integrated**
  (single process, 100 % portable) · bundled FFmpeg · `Équilibré` 16 GB
  machine target
- **MVP**: media import → video→audio conversion → transcription → summary,
  dual view (transcription + summary), "Configuration" page,
  model retrieval
  (opt-in)
- **UI**: visual redesign of 2026-11-19 — dark background nearly unchanged,
  single orange accent (`src/index.css`)
- **Next step**: in-app validation of F17/F18 (advanced mode)
  and F20 (multilingual); macOS Apple Silicon build (C2) **on hold** — the
  code is ready, the build has to run on a Mac (no Mac available
  for now); optional: other ASR models (F11) to complete
  models.md
