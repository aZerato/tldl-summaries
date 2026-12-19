# Features

**MVP = F1 → F6 + F11** — done. Post-MVP: F7 → F20.

Statuses: ✅ done · 🔧 in progress · 📋 to do · ⏳ to validate · 💡 idea

## MVP

### F1 — Import of an audio or video file ✅

- Drag & drop + file picker.
- Audio: wav, mp3, m4a, flac, ogg, opus — Video: mp4, mov, mkv, webm,
  avi.
- **Validation at import**: the extension is checked at
  drop/picker time — unsupported format → clear message (quoted UI
  string: `Format non pris en charge (md). Formats acceptés : …`) +
  disabled `Lancer la synthèse` button ("Run synthesis"), no `ffprobe`
  on a non-media file.
- One file at a time (queue = 💡 post-MVP).
- **Drag & drop**: native Tauri 2 event `onDragDropEvent`
  (absolute paths, `dragDropEnabled: true`) — in the Tauri 2 webview,
  the `drop` DOM events don't fire (native interception) and
  `File.path` doesn't exist; the picker goes through the `dialog`
  plugin.
- **F1/F19 coexistence**: `dragDropEnabled: true` is required for that
  OS drop; as a consequence, the **internal** drag & drop (F19) cannot
  be HTML5 (the native target claims it) — it is driven by
  **pointer** (cf. F19).
- **Validated in the app**: drop/picker + 11 extensions in daily use,
  probe (duration + format) OK, **file ≥ 2 GB** OK, unknown format (`.md`)
  → clear message without a crash.

### F2 — Video → audio conversion (in-app) ✅

- Bundled FFmpeg → WAV PCM 16 kHz mono (native format of whisper.cpp).
- Temp file auto-deleted after processing.
- Progress shown (extracted position / total duration).
- **Criteria**: no external prerequisite; cancellable conversion; zero
  residue in the temp folders after a kill.

### F3 — Local transcription 🔧

- whisper.cpp (GGUF); auto language (FR bias) or forced.
- Segments + timestamps (word-level if available).
- Cancellable, remaining time estimated.
- **Criteria**: no byte leaves the machine; correct FR on 3
  speech-rate/noise profiles (to measure — F12).
- **Bench F12 (CPU + GPU, 21/11/2026)**: ASR medium ≈ **2.5× realtime**
  CPU (RTF 0.39), **≈ 55–70× realtime** GPU (RTF 0.01–0.02 — models.md
  §6); the **FR quality on 3 speech-rate/noise profiles** is still to
  validate (the bench audio is EN — JFK).

### F4 — Local summary (core of the app) ✅

- 3B–8B LLM quantized Q4_K_M; "meeting" prompt (architecture §5.1).
- Engine: llama.cpp b10884 in the dedicated `tldl-llm` binary (§5.2) —
  Markdown summary (FR-mode section headings: `Synthèse` /
  `Points clés` / `Décisions` / `Actions à
  venir`).
- Regenerable (button `recommencer` — "re-run"); adjustable temperature.
- **Dialog formatting** (fix carry LLM): the prompt is formatted as
  the `user` message in the model's training template, **before
  tokenization** (C++ shim — architecture §5.2): the model *responds*
  rather than completing — no meta-preamble, EOS comes out naturally,
  the `10 phrases maximum` constraint holds. Real E2E pass
  `tldl-e2e llm` (real model, CPU, **long** transcription ≈ 700
  tokens): natural EOS at 190/1024 tokens, 10 sentences, no
  meta-preamble.
- **Long prompts**: `n_batch` set to `n_ctx` (§5.2) — validated in
  the app (CPU summary of a 15-min file).
- **Criteria**: offline; < 60 s for 10 min of audio on profile
  `Équilibré` ("Balanced") (GPU if available).
- **Bench F12 (CPU + GPU, 21/11/2026 — models.md §6)**: 10 min of audio
  processed in **12.7 s on GPU** (RTX 4070 Ti SUPER — ASR 9.2 s + LLM
  3.5 s) and **246.5 s on CPU** (≈ 2.4× realtime) — the 60 s target
  (10× realtime) is **reached on GPU** (4.7× of headroom), not
  reached on CPU. Total CPU→GPU gain: 14.9× / 19.4× / 24.1×
  (5 / 10 / 30 min).

### F5 — Dual view: Transcription + Summary ✅

- Two tabs/panels, **both always accessible** (C6).
- Transcription: timestamped segments; click on a segment = jump
  (audio player = F13).
- Summary: Markdown rendering, copy button (export = F8).
- **Criteria**: reload after app restart (via F7).

### F6 — "Configuration" page ✅

- ASR: model, quantization, CPU/GPU device.
- LLM: model, quantization, temperature, context.
- Opt-in downloads (size shown before, progress,
  cancellable).
- Deletion of a local model (button `Supprimer` — "Delete" — the file leaves
  `models/`).
- RAM/VRAM estimate per configuration + load test.
- Profiles: `Léger` / `Équilibré` / `Puissant` (cf. models.md).
- **Criteria**: model change without restarting the app;
  estimate matches the measurement (±20 %).

### F11 — Model retrieval (opt-in) ✅

- LLM: built-in GGUF download (app's catalog) — or manual
  drop-in.
- ASR: GGUF whisper.cpp (Hugging Face), one time only.
- Mechanics: HF source per model (models.md §5); `.part` write +
  atomic rename (never a half-model); **size shown
  before**, received/total progress, **cancellable**, 1 download at
  a time.
- **Deletion**: button `Supprimer` on a local model — the
  file leaves `models/`, the model becomes "to download" again.
- **Offline**: manual drop of the file in `models/` (supported +
  documented).
- **Criteria**: after the 1st setup, the app is 100 % usable
  offline.
- **Status**: code in place (backend `reqwest` blocking + rustls, UI
  with bar + Cancel); **engine validated E2E** (`tldl-e2e download`:
  local HTTP + real HTTPS; `tldl-e2e delete`); **real HF download
  confirmed in the app** (Gemma 3 4B 2.5 GB, whisper-medium 1.5 GB).
## Post-MVP

### F7 — Local history (SQLite) ✅

List of processings (file, date, duration, models used), full-text
search, reopening a result, deletion of an entry.

- **Grouped by file** (UI): same transcription = one group per
  file, rows = summary variants (context + date — F15/F16).
- **History tab** (`Historique`): list **grouped by file** (rows =
  summary variants: context + date + LLM + device, excerpt from
  the summary, row-by-row deletion), full-text search (file /
  transcription / summary, debounce 300 ms, grouped), reopen in
  dual view (F5), **deletion of an entry** (button `Supprimer` +
  in-app confirmation box — the native `confirm` is not reliable
  in the Tauri 2 webview; command `delete_history` →
  `storage::delete_record`).
- Idempotent SQLite migration (`transcription_json`); E2E
  `tldl-e2e history` (fake round-trip in a temporary folder,
  never the real history).

### F8 — Export ✅

Transcription: txt / md / srt (timestamped). Summary: md / txt.
Complete JSON package (traceability: models, versions, date).

- **Access**: Result page — `Exporter` picker next to `Copier`
  (options per tab — transcription / summary — + `Package complet
  .json` in both). Destination = native save dialog
  (`save` from `tauri-plugin-dialog`); write = `save_export`
  command (Rust — `std::fs::write`): the **content is built on the
  frontend**, which holds the displayed result's data
  (`src/export.ts` — pure functions). Suggested name: stem of the
  source file + extension, same folder as the source
  (`<stem>.txt` / `.md` / `.srt` / `.tldl.json`).
- **Contents**:
  - **Transcription .txt** — full text (same content as `Copier` — "Copy").
  - **Transcription .md** — one line per segment:
    `**Intervenante 1** · 0:04 — text` (speaker label if diarization,
    `m:ss` clock); no segments (pre-migration row) → full
    text.
  - **Transcription .srt** — standard cues (index,
    `HH:MM:SS,mmm --> HH:MM:SS,mmm`, text) — CRLF between cues;
    the speaker (if diarization) is in the line
    (`Intervenante 1: …`); **unavailable** (explicit message)
    without segments — txt / md / json remain available.
  - **Summary .md** — the summary's Markdown as is.
  - **Summary .txt** — same content, Markdown markers removed
    (headings, bold, italics, strikethrough).
  - **Complete package .json** (`.tldl.json`) — the full
    record: file, duration, section, transcription (text +
    segments + speakers — same shape as `transcription_json`),
    summary, context, **models (ASR + LLM)**, device, **app
    version**, record date (`created`) + export date
    (`exportedAt`) — and, where applicable, `diarError`, `deviceNote`,
    `summaryError`.
- **Limits**: browser preview (no Tauri) → picker disabled;
  dialog cancelled → nothing is written.

### F9 — Speaker separation (diarization) ✅

One speaker per segment of the transcription (`Intervenante 1`,
`Intervenante 2`…) — who spoke when. The summary (LLM) receives the
transcription **with the speakers**: decisions and upcoming
actions attributed.

- **Engine (ADR-008)**: ONNX Runtime **loaded at runtime** (feature
  `load-dynamic` of `ort` — dlopen of the bundled prebuild
  `assets/onnxruntime/<target>/`, FFmpeg pattern of `media.rs` — no
  static link nor per-platform build, C2) + speaker
  embeddings model (ONNX, **F11 opt-in**) + **clustering in
  Rust** (cosine k-means; auto detection by the **dip +
  collapse** of the merge curve — `cargo test`:
  `diar::tests`, JFK 1-voice golden). Rejected: pyannote —
  Python + PyTorch runtime (same reason as faster-whisper, architecture.md §9)
  ; **3D-Speaker** — the ONNX export is viable (dynamic axes,
  `feats`/`embs` contract identical, drop-in) but **rejected at the F12 bench** (does
  not separate the bakery either — cf. models.md §7).
- **Model**: **Wespeaker ECAPA-TDNN 512** decided at the F12 bench (
  ONNX export `voxceleb_ECAPA512.onnx`, 192-d embedding, 24 MB) —
  **CAM++ and 3D-Speaker rejected** (CAM++: near-
  orthogonal real-voice embeddings — cos 0.198 on JFK; 3D-Speaker: does
  not separate the bakery either — cf. models.md §7).
- **Pipeline**: after transcription, **before** the section offset
  (the WAV carries the section: 0-based bounds), on the same 16 kHz WAV —
  bit-exact Wespeaker fBank frontend (`diar/fbank.rs`) → **one
  embedding per segment** (the entire utterance; the whole-utterance
  embedding is much more discriminative than 1.6-s windows — segments < 1 s unlabeled,
  graceful degradation) → clustering.
- **Settings**: on/off `Séparation des intervenants` — config field
  `diarize` (read by `run_pipeline`, like the GPU — not a
  command argument); the number of speakers (auto / N) is asked
  **at transcription time** (command argument
  `diar_speakers`, 0 = auto, N = **exactly N** — not persisted; the
  user's explicit choice is authoritative).
- **Graceful degradation**: model missing, ONNX Runtime unavailable or
  inference failing → no speaker, no impact on transcription or
  summary (same pattern as missing LLM — F4); the reason surfaces in
  a banner (result's `diarError`).
- **Recording**: `speaker` field in the segments JSON
  (`transcription_json` — free-form JSON, no migration: `Option`,
  absent from the JSON if `None`); preserved on re-summary (F16) and on
  sectioning (F14); displayed in the history (F7).
- **UI**: transcription — `Intervenants` option (auto / N) +
  speaker per segment (tint by order of appearance +
  `Intervenante N`); Settings —
  `Intervenants — séparation (F9)` card
  (on/off + ONNX model download); progress bar — `Séparation des
  intervenants…` step; result — badge per segment.
- **C3**: CPU viable — **7 ms/segment** ORT (bench F12, bakery),
  no GPU in v1 (optional later: ONNX
  Runtime CUDA provider).
- **Criteria (decided at the F12 bench)**: correct labeling on a
  **2-speaker** audio — bakery auto/N=2 → **2** (E2E **CPU**;
  the E2E `TLDL_E2E_GPU=1` reproduces the app — auto → **6**, cf.
  below), JFK 1-voice auto → **1** (no splitting — golden
  `diar::tests`), measured cost (7 ms/segment), dip + collapse
  decided (`MIN_GAP` = 0.05, `COLLAPSE_RATIO` = 0.55 — models.md §7),
  forced N = **exactly N**, model missing → graceful degradation.
- **E2E / app parity (diagnostic "6 speakers")**: the **GPU**
  ASR (the app's `useGpu: true` config) shifts the segment bounds by
  ~0.3 s relative to CPU (bakery: 0/4/6/8/16/… vs
  0/4.3/6.3/8.3/16.3/…) — the per-segment embeddings change and the
  dip of the merge curve moves from **k=2 (CPU) to k=6 (GPU)**:
  the app in **auto** returns 6 (measured — bit-exact reproducible via
  `tldl-e2e` `TLDL_E2E_GPU=1 TLDL_E2E_LANG=fr`, same partition
  [1,5,1,5,1,1] as the app's history). The "6" is neither a UI bug
  (the badges follow the pipeline's labels) nor a stale binary
  : it is the app's auto output under GPU, where the two voices of
  the dialogue do not separate (models.md §7 — no clustering can
  do it). **Forced N = exactly N** in both cases (N=2 →
  [2,12] GPU, [1,13] CPU).
- **Status (final decision)**: F9 **kept, off by default**
  (`diarize: false` by default in `config.rs`) — no
  re-tuning of `auto_k` for GPU: the "6" in auto under GPU is a
  **known, documented** behavior (cf. above), not a bug to
  fix.

### F10 — GPU acceleration ✅

CUDA / Metal / Vulkan (whisper.cpp + LLM), auto detection, CPU
fallback if absent (C3 "GPU optional, CPU viable").

- **Build**: the `TLDL_GPU` variable (`cpu` default | `cuda` | `metal` |
  `vulkan`) drives in `build.rs` the CMake options `GGML_CUDA` /
  `GGML_METAL` / `GGML_VULKAN` of the **two** ggmls (whisper.cpp and
  llama.cpp) and the `tldl_gpu_*` cfgs that gate the `#[link]`
  of the GPU archives (app/E2E: `ggml-cuda`…; `tldl-llm`:
  `tldl_ggml-cuda`…). On Windows, `cuda` additionally requires the
  **MSVC** target and `CUDA_PATH` (nvcc: MSVC host only — cf.
  architecture.md §10.1).
- **Detection**: `src/gpu.rs` queries the device registry of
  whisper.cpp's ggml (linked in the app) — the CPU device is always
  present, a GPU/iGPU only shows up if the build enabled the backend
  and the machine has one. Displayed/recorded name:
  `ggml_backend_dev_description` (the **real name** — processor for
  the CPU, e.g. `Intel(R) Core(TM) i9-14900K`; GPU for a CUDA, e.g.
  `NVIDIA GeForce RTX 4070 Ti SUPER`), fallback to
  `ggml_backend_dev_name` (the slug `CPU` / `CUDA0`) if empty.
- **Fallback**: `gpu::resolve(use_gpu)` → first detected GPU/iGPU if
  requested, else CPU + note (`DeviceResolution { name, kind, use_gpu,
  n_gpu_layers, fallback }`); `n_gpu_layers` (-1 = GPU all
  layers, 0 = CPU) passed to the `tldl-llm` binary (5th argument,
  default 0).
- **UI**: `Accélération` section of the Settings page (GPU toggle +
  detected devices + warning if GPU requested but absent); the
  device used is displayed on the result and recorded in the
  history (`records.device`, idempotent migration).
- **Status**: code in place (build.rs + `gpu.rs` + LLM `n_gpu_layers` +
  UI + E2E `tldl-e2e devices`); runtime validated on the machine (RTX 4070
  Ti SUPER, compute 8.9, 16 GB — CUDA build): `tldl-e2e devices` → GPU
  detected, `resolve(true)` → GPU without fallback, `tldl-llm`
  `n_gpu_layers = -1` → 29/29 layers offloaded; **validated in
  the app**: Settings → `Accélération` — the 4070 listed under its
  **real name**, the CPU under its real processor, toggle ON → pipeline
  on the GPU, device displayed and recorded (confirmed by the user).

### F12 — Benchmark & performance targets ✅

Model × device × duration matrix (5 / 10 / 30 min); the measured
results feed models.md (replacing the estimates).

- **E2E mode** `tldl-e2e bench`: JFK audios looped 300 / 600 / 1800 s
  (bundled FFmpeg, generated if missing); ASR only (pipeline, LLM
  absent) timed on the `asr` step (RTF); LLM = `re_summary` on
  the **real transcription** (LLM step only, loading included) —
  "loading+prompt" up to the 1st token, tok/s on the generation.
- **Measured (CPU + GPU, 21/11/2026 — models.md §6)**: ASR medium + LLM
  qwen25-7b-q4 (`Équilibré` defaults) × {5, 10, 30 min} — **CPU**
  (i5-14600KF) + **GPU** (RTX 4070 Ti SUPER, CUDA build `TLDL_GPU=cuda`)
  ; clean run (Qwen stopped) re-run by user script — CPU then
  GPU, one report per device.
- **Not measured**: the other models (missing — no
  surprise downloads, F11 opt-in).

### F13 — Built-in audio player ✅

Audio player built into the Result page, synced to the segments.

- **Source reading**: the player reads the *source* file
  (the intermediate WAV being deleted after the pipeline) via the
  Tauri **asset protocol** — `convertFileSrc` → `asset://`,
  `app.security.assetProtocol {enable:true, scope:["**"]}` in
  `tauri.conf.json`, feature `protocol-asset` (Cargo.toml).
- **`file` field**: `PipelineOutput.file: String` (serde camelCase)
  carries the source file's path, set by `pipeline.rs`.
- **Segment sync**: `ResultPage.tsx` — `<audio controls>` +
  `onTimeUpdate` → `activeIndex`; click on a segment = `seekTo` +
  play.
- **SegmentList**: clickable segments + highlighting of the active segment.
- **Status**: code in place (Rust `file` + asset-protocol +
  player/sync frontend); frontend `tsc`+`vite` green; validated in
  the app (source player synced to the segments — confirmed by
  the user).

### F14 — Work by section ✅

At import, work either on the complete file or on a
section (pre-listen + trim of the beginning and the end by sliders) — the
trim is **optional** (default = complete file).

- **UI at import**: after the probe, a `Pré-écoute` card — player of
  the source media (asset protocol, cf. F13 — `convertFileSrc`) +
  **2 sliders** (Start / End, step 0.1 s, bounded to each other:
  start ≤ end), display of the section (`mm:ss → mm:ss` + duration
  processed) + button `Tout le fichier` (default fallback).
- **Processing (not just display)**: FFmpeg only converts
  `[start, end]` (`-ss start` + `-t end-start`) to WAV 16 kHz mono —
  ASR and LLM only see the section.
- **Timestamps**: the segments, emitted relative to the section (0-based),
  are **offset by `start`** by the pipeline to stay aligned on the
  source file — the player (F13) jumps to the right spot without
  modification.
- **Recording**: `records.section_start` / `section_end` (SQLite,
  idempotent migration; pre-migration rows = `0` / `duration_secs`
  = complete file), `PipelineOutput.sectionStart` / `sectionEnd`
  (camelCase); the re-summary (F16) **preserves** the original section;
  Result page footer: `section mm:ss → mm:ss` or `fichier complet`
  ("full file").
- **Backend**: `run_pipeline` takes `section_start` / `section_end`
  (`Option<f64>`), bounded to the probed duration (`effective_section`) —
  sentinel `end = 0` = "up to the end", empty section (end ≤
  start) = clear error.
- **Status**: code in place (Rust + frontend + E2E `tldl-e2e section`
  green: section [20 %, 80 %] on `jfk.wav` — bounds reported,
  segments in the section, text shorter than the complete);
  **validated in the app**: pre-listen + sliders → trim — the
  transcription only covers the section (the ASR — and thus the LLM —
  only sees what was converted in `[start, end]`).

### F15 — Prompt contexts ✅

The user picks or creates a summary context before requesting
a transcription; favorites for quick reuse; dedicated page
for creation / management.

- **Choice at import**: `Contexte de résumé` picker (default value
  = the "meeting" prompt of architecture §5.1) + quick
  creation (name + instructions) without leaving the page.
- **`Contextes` page**: create, edit, delete
  (confirmed), favorites ★ pinned at the top of the list.
- **Injection**: the context **replaces the default format**
  (`Synthèse` / `Points clés` / `Décisions` / `Actions à venir`) in the LLM
  prompt — cf. architecture.md §5.1; the `tldl-llm` binary is not modified
  (it reads the full prompt from its file).
- **Scope**: the context only acts on the **summary** (LLM step) —
  the transcription stays faithful to the audio; restated in the code
  (comments in `commands` / `pipeline` / `llm::build_prompt`).
- **Traceability**: the context name is recorded in the history
  (`records.context_name`), displayed on the history row, in the
  `Résumés de ce fichier` list of the Result page and its footer.
- **Storage**: SQLite `contexts` table (same DB as the history —
  F7).
- **Status**: code in place (storage + prompt + UI + E2E
  `tldl-e2e contexts`); validated in the app (picker at import +
  Contextes page — confirmed by the user).

### F16 — Re-summarize without re-transcribing ✅

If a file has already been analyzed, the user is warned at the path
choice: they can **re-summarize without re-transcribing**, force a new
analysis, or be redirected to the existing result (multiple summaries
can coexist for the same file — unique transcription,
summaries per context).

- **Command**: `history_for_file` (Rust) → `storage::find_by_file`
  (`WHERE file=?1 ORDER BY id DESC`, most recent first).
- **ImportPage flow**: at the path choice → `historyForFile`; if
  found → card `Résumer à nouveau sans re-transcrire` /
  `Ouvrir le résultat existant` (redirect `toOutput`) / `Forcer
  une nouvelle analyse` (complete pipeline, re-transcription included);
  button `Lancer la synthèse` disabled until the user has
  decided.
- **Re-summary without re-transcription**: this option re-runs **only
  the LLM step** on the stored transcription — command
  `re_summarize` (Rust): re-reads `records.transcription_json` of
  the most recent record (text-only fallback for pre-migration
  rows), `pipeline::re_summary` (no probe, no
  conversion, no ASR) with the **selected context**, and records
  a **new** record (same transcription, new summary);
  on LLM error, no record is created (the old one stays
  intact). Model/device: current config (F10). Progress
  reused (`pipeline-progress`, steps `llm` → `done`).
- **Re-summary from the result**: same action on the Result page —
  context picker + button `Relancer le résumé` (LLM only);
  the opened record is identified by its id (tracked in
  `App`); the displayed result is replaced by the new
  record (transcription and player preserved).
- **Summaries per context (Result page)**: all the summaries of the same
  file are kept — each re-summary records a **new**
  record; the page lists them (`Résumés de ce fichier`:
  context, date, LLM, device — the displayed result is flagged
  `current`, click = open it without recomputation via `get_history`), button
  `Supprimer` per row (in-app confirmation, `delete_history`);
  the footer shows the context + date of the displayed summary.
- **Shared `toOutput`**: `toOutput(r: HistoryRecord): PipelineOutput`
  in `src/api/tauri.ts` (reused by the F7 history + the
  F16 redirect), includes `file: r.file`.
- **Status**: code in place (command + `find_by_file` test + UI;
  re-summary: `re_summarize` + `pipeline::re_summary` +
  `transcription_json` re-read test + E2E `tldl-e2e resummarize` — real
  LLM, GPU); validated in the app (confirmed by the user).

### F17 — Advanced mode: connect models via URL/IP ⏳

**Decided scope**: the **summary** step points at a **remote LLM
provider (OpenAI-compatible)** instead of the local `tldl-llm` binary (llama.cpp) —
e.g. a local Ollama / llama-server (`http://localhost:11434/v1`),
vLLM, LM Studio or a web API. ASR stays local (whisper.cpp).

- **Opt-in "at your own risk"**: `Config.llm_provider`
  (`Option<LlmProvider>` — `base_url`, `model`, optional `api_key`) —
  `None` = local LLM by default: 100 % local remains the default. This is the
  **only case** where the app leaves the machine: the prompt
  **and** the summary transit over the network (warning shown in the
  UI).
- **Wiring**: `llm::summarize` — if `LlmConfig.provider` =
  `Some`, `summarize_remote` posts to `{base_url}/chat/completions`
  (reqwest blocking, `role: user`, `stream: false`) instead of spawning
  `tldl-llm` (the binary is **not** looked up nor launched); **same
  prompt** as the local LLM (`build_prompt` — "meeting" format,
  context F15, speakers F9). No streaming in v1: the
  progress jumps 0 → `max_tokens`.
- **Graceful degradation**: same pattern as the missing LLM (F4) — a
  error (network, HTTP, empty response) goes to a banner
  (`summary_error`), the transcription stays usable.
- **Traceability**: the reported model (`PipelineOutput.llm_model`)
  is the provider's if active, else the local id.
- **UI (`Mode avancé`)**: checkbox `Résumer via un provider LLM
  distant` — the provider is a **form**: the Base URL /
  Model (provider side) / API key (optional) fields are a draft,
  persisted on clicking `Enregistrer` (`Annuler` restores the
  persisted config) — no save on typing (a half-filled
  provider must not be active); the network warning is only shown
  when the mode is **actually** active (provider persisted).
- **Status**: code in place (wiring + E2E `tldl-e2e llm-remote` —
  in-process local server, compliant request, content received
  verbatim); to validate in the app (the `Mode avancé` checkbox).

### F18 — Download an out-of-catalog model via a URL ⏳

In advanced mode: the user provides the URL of a model
**other than the recommended ones** — it is registered and selectable.

- **Command** `download_custom_model(kind, id, name, size_mb, url)`:
  the file is placed in `models/` (same contract as F11 — `.part` +
  atomic rename, cancellation handled) then **registered** in
  `Config.custom_models` (`id`, `kind`, `name`, `size_mb`).
- **Picker**: `list_models` merges the static catalog +
  `custom_models` — the model shows up in the picker and is
  selectable like any other (ASR / LLM /
  speakers); availability = file existence.
- **Guards**: empty id / empty name / id already in the catalog /
  id already registered refused; a cancellation records nothing
  (registration only if the file is there).
- **Hugging Face URL** (`hf_raw_url`): a link copied from a browser is
  often `/blob/…` — this URL serves the *page* of the file (HTML), not
  the file. The engine rewrites it to `/resolve/…` (case-insensitive,
  repo case preserved) before the download.
- **Size guard** (`MIN_MODEL_BYTES` = 10 MB): a file of
  a few Ko is a web page (e.g. a `/blob/` that got through), not
  a model — refused, removed from `models/`, **not** registered (the
  smallest legitimate model in the catalog is ~24 MB).
- **`custom_models` is backend-owned**: only
  `download_custom_model` adds to it, only `delete_model` removes from it.
  `set_config` (UI) does not touch it — the frontend sends a config that
  can be stale (e.g. a model choice made after a
  download); the field is reported from the current state
  (`merge_owned_custom_models`, unit test). Deleting an
  out-of-catalog model also removes its registration (otherwise it would
  stay "to download" without ever having been).
- **UI (`Mode avancé`)**: type (LLM GGUF / ASR .bin / Speakers
  ONNX) + id + name + size (MB, shown) + URL;
  cancellation during the download (same event `model-download-progress`
  as F11); unknown size (0) shown as `taille n.c.` ("size n/a"), RAM omitted
  for an out-of-catalog model (no "0 GB · 0 RAM").
- **Status**: code in place (command + UI + `list_models` merge +
  URL/size guards); to validate in the app (real download
  of an out-of-catalog model).

### F19 — Filing results into folders ✅

Folders creatable by the user to sort the results;
**drag & drop** of a result (history row) into a folder, and
of a folder into another.

- **Storage (SQLite)**: `folders` table (name, timestamp) + `records.folder_id` column —
  **at most one** folder per record,
  `NULL` = `Sans dossier` (default state); idempotent migration on
  open; **deleting a folder deletes no result**
  (its records go back to `Sans dossier`); the re-summary
  (F16) files the new summary into the original folder.
- **Commands**: `create_folder`, `list_folders` (+
  record count per folder), `delete_folder`, `move_record`
  (record → folder, or `Sans dossier` — error if
  the record or the folder is not found),
  `move_file_to_folder` (**group** filing: all the
  records of the same file — same transcription — in a single
  `UPDATE`, **atomic**: the group is never split between two
  folders; error if the file or the folder is not found),
  `list_history_folder` (view of a folder, most recent first).
- **UI (history)**: `Dossiers` side panel — `Sans
  dossier` + one item per folder (row count, `Suppr.` with
  in-app confirmation — its results go back to `Sans dossier`),
  quick creation (the new folder opens); the list shows the
  content of the opened folder (default: `Sans dossier`); the rows
  are **draggable** (drag & drop by **pointer** —
  `pointerdown/pointermove/pointerup` + hit-test `elementFromPoint` +
  ghost; **no** HTML5 drag & drop, claimed by the native target of
  wry as soon as `dragDropEnabled: true`, cf. F1 — the two UX
  coexist) into a folder or `Sans dossier` (target highlighted on
  hover); `ranger dans un dossier` picker per row
  (alternative to drag & drop); the header of a group (all the
  summaries of the same transcription) is draggable itself — the
  group moves as a whole, never half — + `ranger le
  groupe` picker (if the group is shared between folders, the `Groupe
  partagé…` state shows until the next filing); the full-text
  search (F7) stays **global** (all folders).
- **UI (result)**: `Rangement` picker of the displayed result (same
  command `move_record`; the record is identified by its id
  tracked in `App`).
- **Status**: code in place (storage + `roundtrip_folders` test +
  commands + UI + E2E `tldl-e2e folders`); frontend green; validated
  in the app (confirmed by the user).

### F20 — Multilingual (FR/EN): interface + processing language ⏳

**A single notion of language**: `config.language` (auto / fr / en)
drives everything — the **ASR bias** (F3), the **summary prompt** (F4) and the
**language of the interface**. No second field added.

- **Interface (frontend)**: FR/EN string tables **without an i18n lib**
  (`src/i18n.ts`) — a `t(key, vars?)` function (interpolation
  tokens `{nom}`) + minimal React context (`I18nContext`); `App`
  derives the interface language from `config.language` (**`auto` → FR** — FR
  by default; `en` → EN) and injects it, pages/components consume via
  `useT()`; the `<html lang>` attribute follows the current language.
- **First launch**: the default language is **the system's** —
  the webview reads `navigator.language` (`fr-FR`, `en-US`…) → `fr` /
  `en`, else `auto` unchanged (FR interface); persisted in the config.
  One-shot: marker in the webview's localStorage + only if
  `language` is still `auto` (the user has not changed it).
- **Empty recorded default context** (F15/F16): when no context
  is selected, `records.context_name` is **empty** — the
  default-context label is translated by the UI, not
  frozen in FR in the data; prior records (FR label
  frozen in `context_name` — the stored value `Contexte par défaut`)
  are **normalized at display**
  (`isDefaultContext`) — rendered as the default context (same
  for the JSON export: empty context for the default).
- **Summary prompt (backend)**: `llm::build_prompt` takes
  `language: &str` (architecture §5.1) — the prompt is written **in the
  target language** (no FR/EN mixing):
  - `fr`: FR prompt + `produis le résumé en français` (quoted
    prompt example);
  - `en`: fully EN prompt (sections Summary / Key points /
    Decisions / Upcoming actions) + `produce the summary in English`;
  - `auto` (and unknown codes): FR prompt + `reste dans la langue de la
    transcription` — pre-F20 behavior, unchanged.
  Implementation: `FR_PROMPTS` / `EN_PROMPTS` (`&'static Prompts`) +
  `rules(language)` for the output language.
- **Re-summary (F16)**: `re_summarize` **reads `language` from the config**
  (previously omitted) → `pipeline::re_summary` → `llm::summarize` — a
  re-summary follows the language selected at re-summary time.
- **ASR unchanged**: same original semantics — `config.language` →
  `AsrConfig.language` → C++ shim (`tldl_whisper_transcribe_s16`), empty
  string = auto; already validated E2E (`TLDL_E2E_LANG`).
- **Status**: code in place (backend `llm`/`pipeline`/`commands` + 4
  unit tests of the prompt per language; frontend `src/i18n.ts` + all
  the pages); `cargo test --lib` 38/38; frontend `tsc` + `vite` green;
  to validate in the app (EN interface + summary in English).