# Architecture

## 1. Objective

Turn a recording (meeting, interview, team sync, podcast…) into:

1. a faithful **transcription** (segments + timestamps);
2. a **structured summary** (synthesis, key points, decisions, upcoming
   actions).

Both remain accessible in the interface (C6). Everything runs
locally: no Internet, no cloud.

## 2. Constraints

| # | Constraint |
|---|---|
| C1 | **100 % local** at usage time: no data leaves the machine (zero telemetry) |
| C2 | **Cross-platform**: Windows, macOS, Linux |
| C3 | **Lean but performant**: quantized models, GPU optional, CPU viable |
| C4 | **Offline**: no network required (except model download, opt-in) |
| C5 | **Video handled natively**: video → audio conversion inside the application (FFmpeg) |
| C6 | **Interface**: file import, dual view (transcription / summary), "Configuration" page |

## 3. Stack

| Piece | Choice | Role |
|---|---|---|
| Shell / UI | **Tauri 2** (Rust) + **React / TypeScript** (Vite) | lightweight native app (~10 MB overhead) |
| Core | **Rust** | media / ASR / LLM pipeline, config, storage |
| ASR | **whisper.cpp** (GGUF models) | multilingual transcription, timestamps |
| LLM | **llama.cpp** (dedicated `tldl-llm` binary, §5.2) | summary — 3B → 8B Q4_K_M models |
| Media | **FFmpeg** (bundled) | probe + WAV 16 kHz mono conversion |
| Storage | **SQLite** (rusqlite) | local history |
| Packaging | Tauri: NSIS/MSI · DMG/ZIP · AppImage/deb | one installer per platform |

> Why not Electron: ~150 MB + 2× Chromium in RAM, in tension with C3
> when a 7B LLM runs alongside. Why not Flutter: the C engine
> integration goes through more painful FFI. (ADR-001/003 decided.)

## 4. Repository structure

```
tldl-summaries/
├─ src-tauri/                 # noyau Rust
│  ├─ build.rs                # CMake (whisper.cpp + llama.cpp) + shims C++
│  ├─ c/                      # shims C++ (API plate)
│  └─ src/
│     ├─ tldl_llm_bin.rs     # binaire tldl-llm (moteur LLM, §5.2)
│     ├─ engine.rs           # moteur llama.cpp (FFI) — compilé par tldl-llm seul
│     ├─ tldl_e2e.rs         # binaire E2E hors app (§10.2)
│     ├─ manifest_tool.rs    # binaire tldl-manifest (diagnostic PE)
│     ├─ commands.rs         # API frontend (Tauri commands)
│     ├─ pipeline.rs         # orchestration : probe → WAV → ASR → LLM
│     ├─ media.rs            # ffprobe + conversion WAV
│     ├─ asr/                # whisper.cpp (bindings)
│     ├─ llm/                # spawn de tldl-llm + prompt (+ provider distant F17)
│     ├─ config.rs           # config (profil, modèles, langue, T)
│     ├─ models.rs           # catalogue, téléchargement, statuts
│     └─ storage.rs          # SQLite : historique, contextes, dossiers
├─ src/                       # frontend (React + TS, Vite)
│  ├─ pages/                  # Import / Result / History / Contexts / Settings
│  ├─ components/             # SegmentList, Progress…
│  ├─ i18n.ts                 # F20 : tables de chaînes FR/EN (pas de lib i18n)
│  ├─ export.ts               # F8 : contenus d'export (txt / md / srt / json)
│  └─ api/tauri.ts           # appels aux commands
├─ models/                    # modèles GGUF (hors git)
├─ assets/ffmpeg/             # binaires FFmpeg par OS
├─ vendor/whisper.cpp/        # v1.9.5 (vendue)
├─ .github/workflows/         # release.yml — release pipeline (see ci.md)
└─ docs/
```

> **Frontend ↔ Rust convention**: the *return values* of commands
> follow the serde attributes (`rename_all = "camelCase"`, cf.
> `src/types.ts`) — Tauri 2 only converts the *arguments* of commands.
> Guard: test `pipeline_output_keys_are_camel_case`.

## 5. Pipeline

```
fichier audio/vidéo
   │  import + sonde (ffprobe : format, durée)
   │  F14 : section [début, fin] optionnelle — défaut = fichier complet
   ▼
WAV PCM 16 kHz mono          ← FFmpeg : section seule (-ss début -t fin-début)
   ▼
Transcription                ← whisper.cpp (GGUF) ; langue auto/forcée
   │  F14 : segments décalés de `début` (restés alignés sur le fichier source)
   │  F9 : diarisation (ONNX Runtime dans l'app — ADR-008) :
   │       « Intervenante N » par segment (un embedding par segment)
   ▼
Résumé structuré             ← tldl-llm (llama.cpp) : prompt « rencontre »
   │                            ou provider distant (F17, opt-in, OpenAI-compatible)
    │                            contexte F15 (remplace le format par défaut)
    │                            transcription avec intervenants (F9)
    │                            F20 : langue (auto / fr / en) — prompt +
                                      langue de sortie (même champ que l'ASR)
   ▼
UI : double-vue (Transcription | Résumé) + historique (SQLite)
   │  F14 : section consignée (records.section_start / section_end)
```

- ASR and LLM are never concurrent → RAM is sized to the
  **maximum** of the two, not their sum (cf. [models.md](models.md)).
- **Re-summary without re-transcription (F16)**: if the file has already
  been analyzed, only the LLM step is re-run on the stored transcription
  (command `re_summarize` → `pipeline::re_summary`); a new
  record is logged (same transcription, new summary).
- **Work by section (F14)**: FFmpeg only converts `[start, end]`;
  segments, emitted 0-based over the section, are offset by `start` to
  stay aligned on the source file; the section is recorded and
  preserved on re-summary. Bounding: `effective_section` (bound = probed
  duration; `end = 0` = "up to the end"; end ≤ start = error).

### 5.1 LLM Prompt

- Role: meeting synthesis assistant.
- **User context (F15)**: if selected, it replaces the default
  format; it only acts on the summary (never on the transcription).
- Input: timestamped transcription.
- Markdown output: `Synthèse` (1 paragraph) / `Points clés` /
  `Décisions` /
  `Actions à venir` (who · what · deadline) — quoted FR-mode section
  headings.
- **Language (F20)**: `config.language` (auto / fr / en — the **same field**
  as the ASR bias) drives the prompt via `build_prompt(language)`:
  - `fr`: FR prompt + `produis le résumé en français` (quoted
    prompt example);
  - `en`: **fully** EN prompt (sections Summary / Key points /
    Decisions / Upcoming actions) + `produce the summary in English`;
  - `auto` (and unknown codes): FR prompt + `reste dans la langue de la
    transcription` — the original behavior, unchanged.
  The prompt is written **in the target language** (`FR_PROMPTS` /
  `EN_PROMPTS` — no FR/EN mixing); the re-summary (F16) reads the language
  from the config (`re_summarize`); **first launch**: the default value is
  the system language (webview `navigator.language` —
  `fr` / `en`, else `auto`) — one-shot, persisted to the config.
- Rules: nothing invented; uncertainty stated explicitly;
  "nothing to report" accepted.

### 5.2 LLM: dedicated `tldl-llm` binary

The LLM runs in a **separate process**, not in the app: the ggml of
whisper.cpp and llama.cpp export the same C symbols (`ggml_*`) —
linking them in the same binary causes an interposition and a SIGSEGV at
the first `ggml_compute` (reproduced, GNU target). The process separation
is the only clean option, and it fits the fact that ASR and LLM are
never concurrent (§5).

- **Linking**: the app (`tldl.exe`) and `tldl-e2e` link the whisper.cpp
  ggml only (pure C); `tldl-llm` links the llama.cpp ggml only (+ `stdc++` +
  `advapi32`, pinned by `#[link]` in `tldl_llm_bin.rs` — the emission
  of the build script does not reach the link line of that binary, GNU
  target).
- **Protocol**: `llm/mod.rs` spawns `tldl-llm` — prompt in a
  temporary file, progress on stderr (`tldl-progress <produced> <max>`),
  output on stdout. The binary looks for `tldl-llm.exe` next to
  the executable (or `TLDL_LLM_BIN`).
- **Release packaging**: `tldl-llm` is a **`[[bin]]`** of the `tldl` package,
  so releases auto-bundle it: the app build's `cargo build --bins` compiles it
  into `target/`, and the bundler ships it next to the main exe (the app finds
  it "next to the executable"). It is **not** a `bundle.externalBin` — listing
  it there *as well* would register it a second time → WiX **ICE30** ("two
  components own `tldl-llm.exe`", breaks component reference counting) at
  `light.exe`. The dev tools (`tldl-manifest`, `tldl-e2e`) are
  `required-features=["dev-tools"]`, so a release build skips them — the
  installer ships only `tldl` + `tldl-llm` (§10.2 / §10.3; cf. ci.md).
- **Degradation**: any LLM error (startup, loading, context,
  crash) does not lose the transcription → banner
  (`PipelineOutput.summary_error`).
- **Sampling** (C++ shim): temperature 0.3, top_p 0.95, fixed seed
  0, **repetition penalty 1.2** (window 64 tokens; freq/present at
  0). Without it, the model re-recites the same block up to `max_tokens`
  without EOS; the *paraphrased* loop is cut afterwards by
  `truncate_repetition` (paragraph similarity, `llm/mod.rs`).
- **Chat template** (C++ shim): the prompt is the `user` message of a
  one-message dialogue, formatted **before tokenization** by
  `llama_chat_apply_template` in the model's training format —
  the model *responds* rather than *completes*, EOS comes out naturally.
  Template choice: that of the GGUF (`tokenizer.chat_template`) if there
  is one; otherwise, if the vocabulary knows ` im_start` as a single token
  (ChatML type, Qwen2.5 case), the predefined template `"chatml"` (list
  of b10884, no Jinja); else the prompt as is (legacy path). Buffer
  2× the message; overflow → reallocation + re-apply.
- **`n_batch` = `n_ctx`** (C++ shim): the whole prompt must fit in a
  single `llama_decode`; the default 512 used to crash `tldl-llm` on a
  long transcription (≈ 3–4k tokens,
  `GGML_ASSERT(n_tokens_all <= n_batch)`). Validated in the app: CPU
  summary of a 15-min file.
- **F17: remote provider (opt-in)**: if `Config.llm_provider` is
  active, `llm::summarize` does **not** call the binary —
  `summarize_remote` posts to `{base_url}/chat/completions` (reqwest
  blocking, OpenAI-compatible: Ollama `/v1`, llama-server, vLLM,
  LM Studio) with the **same prompt** (`build_prompt`); `content` read
  via `as_str` (no parasitic quotes). No streaming in v1
  (progress 0 → `max_tokens`). The `tldl-llm` binary is not
  looked up nor launched; an error (network, HTTP, empty response) goes
  to a banner like the missing LLM (F4).

### 5.3 Diarization (F9) — ONNX Runtime in the app

Speaker separation runs **inside the app** (no dedicated binary):
ONNX Runtime has no `ggml_*` symbol collision with
whisper.cpp (§5.2) — the C API links like any other native library.
The speaker model (ONNX, F11 opt-in) produces **one embedding per
segment** (the whole utterance, fbank frames of `[start, end)` — much
more discriminative than 1.6-s windows; segments < 1 s unlabeled) ; the
**clustering in Rust** (cosine k-means — testable with
`cargo test`, `diar::tests`) groups the embeddings into speakers;
the auto count = **dip + collapse** of the merge curve
(`diar::auto_k`: jump ≥ `MIN_GAP` = 0.05 **and** last merge ≤
`COLLAPSE_RATIO` = 0.55 × the first — 8/8 regimes of bench F12 classified,
cf. models.md §7); forced N = **exactly N**;
each segment carries the label of its own cluster (`Intervenante
1`, `Intervenante 2`…).

- **Placement**: after transcription (same 16 kHz WAV), before the
  summary — ASR, diarization and LLM are never concurrent → RAM
  sized to the maximum.
- **Count**: on/off in the config (`diarize`, like the GPU — not a
  command argument); the speaker count (auto / N) is
  asked **at transcription time** — command argument
  `diar_speakers` (0 = auto, N = **exactly N**, not persisted).
- **Summary**: the LLM receives the transcription **with the
  speakers**, segment by segment
  (`[start–end] Intervenante 1: text`) — who said what (decisions,
  upcoming actions attributed); the F15 context is not modified.
- **Graceful degradation**: model missing (F11 opt-in) → no
  speaker, no impact on transcription or summary (banner, same
  pattern as the LLM).
- **Recording**: `speaker` field in the segments JSON
  (`transcription_json` — free-form JSON, no migration); preserved on
  re-summary (F16) and sectioning (F14).
- **ONNX Runtime**: per-OS prebuilds under `assets/onnxruntime/<os>/`
  (`.dll` / `.dylib` / `.so`), same pattern as FFmpeg
  (`assets/ffmpeg/`) — no per-platform build; resolution like
  `media.rs` (`TLDL_ORT_DIR` → next to the bundle's executable →
  repo assets).
- **GPU**: no GPU in v1 (CPU viable — C3); optional later
  (ONNX Runtime CUDA provider).

## 6. "Configuration" page

Spec: features.md F6. Contents: ASR (model, quantization,
device), LLM (model, quantization, temperature, context),
**language** (auto / fr / en — F20: also drives the interface and the
summary prompt), opt-in downloads, RAM/VRAM estimate, profiles
(`Léger` / `Équilibré` / `Puissant`, cf. [models.md](models.md)).

## 7. Storage & privacy

- **History**: local SQLite — transcription (+ segments in JSON),
  summary, models, device, context, section; automatic
  logging after each successful pipeline and each re-summary; full-text
  search; reopening (F7).
- **Contexts (F15)**: `contexts` table (same DB); the name of the context
  used is recorded in `records` (`context_name`) — the default
  context (none) is recorded **empty** (F20); prior records carry the
  FR label frozen at the time (the stored value `Contexte par défaut`),
  **normalized at display** by the UI (`isDefaultContext`) — no FR label
  visible in an EN interface.
- **Folders (F19)**: `folders` table + `records.folder_id` — at most one
  folder per record; deleting a folder deletes no result
  (its records go back to `Sans dossier`).
- Idempotent migrations at database open.
- **Zero telemetry**, zero crash reports.
- **Source files not copied**: the app works on the extracted audio
  track; the original media stays with the user. The player
  (F13) therefore reads the source file via the Tauri
  **asset protocol** (`asset://`).
- The intermediate WAV is systematically deleted.
- **Network exceptions** (all opt-in): model download
  (F11) — and the remote LLM provider (F17) **when enabled**: this is the
  only case where the prompt + the summary leave the machine.

## 8. Decisions (ADR)

| ID | Decision | Status |
|----|----------|--------|
| ADR-001 | Shell: **Tauri 2 + Rust** (alt. Electron, Flutter) | ✅ decided |
| ADR-002 | ASR: **whisper.cpp** (alt. faster-whisper/Python, WhisperKit) | ✅ decided (v1.9.5 vendored) |
| ADR-003 | LLM: **llama.cpp integrated** (alt. Ollama) — single process, portable | ✅ decided |
| ADR-004 | Media: **FFmpeg bundled**, video → audio in-app | ✅ decided (C5) |
| ADR-005 | Frontend: **React + TypeScript** (Vite) | ✅ decided |
| ADR-006 | History: **SQLite** local (rusqlite `bundled`) | ✅ decided |
| ADR-007 | Zero telemetry, zero cloud | ✅ decided (C1) |
| ADR-008 | Diarization (F9): **ONNX Runtime loaded at runtime** (`load-dynamic`, dlopen of bundled prebuild) + clustering in Rust (alt. pyannote — Python; 3D-Speaker — ONNX, rejected at bench F12) | ✅ decided |
| ADR-009 | Remote LLM (F17): **OpenAI-compatible API** (alt. dedicated binary per provider) — opt-in "at your own risk", 100 % local remains the default; only the summary leaves the machine | ✅ decided |

## 9. Rejected alternatives (for reference)

| Alternative | Why not |
|---|---|
| Electron | 2× Chromium + ~150 MB — in tension with C3 |
| faster-whisper (Python/CTranslate2) | carries a Python runtime, heavier packaging than pure C |
| WhisperKit | macOS/iOS only |
| Ollama | a separate daemon — rejected in favor of a single process (ADR-003) |
| pyannote 3.1 (Python/PyTorch) | diarization (F9): carries a Python runtime — same reason as faster-whisper (ADR-008) |
| 3D-Speaker ECAPA-TDNN | diarization (F9): ONNX export is viable (dynamic axes, drop-in) but **rejected at bench F12** — does not separate the bakery either (cf. models.md §7) |
| LLM ≥ 13B | out of C3, except `Puissant` profile |

## 10. Build prerequisites (developer)

The app only loads **models** (opt-in, F11); the *build* requires a
C/C++ toolchain (the engines are vendored and compiled locally).

| Tool | Role |
|---|---|
| **CMake** ≥ 3.16 | build of `vendor/whisper.cpp` (static libraries, `BUILD_SHARED_LIBS=OFF`, without examples/tests) |
| **C++ compiler** | MSVC (Build Tools "C++", v143) on Windows · `clang++`/`gcc` on macOS · `g++` on Linux |
| **Rust** | stable; target `x86_64-pc-windows-msvc` on Windows |

- `build.rs`: runs CMake (static libraries). **MSVC** builds them under a
  SHORT `target/<profile>/cbuild/{whisper,llama}` — **not** `OUT_DIR`,
  whose `build/<pkg>/<16-hex>/out` prefix pushed the MSVC object paths
  past the 250-char `CMAKE_OBJECT_PATH_MAX` and broke the
  `vulkan-shaders-gen` ExternalProject "working compiler" test
  (`C1083: Cannot open compiler generated file`); the other toolchains
  (GNU/GCC/Apple) have no such limit and keep the original `OUT_DIR` dirs.
  Compiles the two C++ shims (`src-tauri/c/`), emits the link directives.
  Without
  CMake/compiler, `cargo check` passes but the final binary will miss
  symbols (explicit link failure).
- **Per-binary linking** (§5.2): each binary links its ggml via its
  `#[link]` — the two ggmls never share an address
  space. The GPU archives (`ggml-cuda`…; `tldl_ggml-cuda`…) are
  linked under `#[cfg(tldl_gpu_*)]`, emitted only when `TLDL_GPU`
  made them compile (F10).
- The C++ shim fills `whisper_context_params` / `whisper_full_params`
  on the C side (internal structs not stable) and only exposes to Rust a
  flat API: init / transcribe (PCM s16 16 kHz mono) / progress 0..100 /
  segments (text + t0/t1 in centiseconds) / detected language
  (`whisper_full()` only takes f32 → s16→f32 conversion in the
  shim, freed after the call).
- **C++ (not C) — exception guard**: both shims are C++ so they can
  `try/catch` the C++ exceptions of whisper.cpp/ggml (ASR) and
  llama.cpp/ggml (LLM) at the FFI boundary. An *uncaught* C++ exception
  (e.g. `std::bad_alloc` on a corrupt model, a GPU device init, an OOM in
  `whisper_full` / `llama_decode`) unwinding across the C→Rust FFI is UB:
  on Windows the SEH finds no valid disposition →
  `STATUS_INVALID_DISPOSITION` (`0xC000001D`) → a hard crash with *no*
  message. The guard converts it to a *handled* error: the shim returns
  NULL / -1 and stores the message in a per-engine `tldl_*_last_error`
  (cleared at the start of each guarded call), which the Rust side
  surfaces to the UI (the *message*, not a silent crash). Exported fns
  keep **C** linkage (`extern "C"`) — as plain C++ they would be
  name-mangled and the link would fail. `/EHsc` (MSVC) pins standard C++
  exception handling on each shim so the `try/catch` cannot silently fail
  to fire.
- **GPU optional (F10)**: `TLDL_GPU` is a comma-separated **set** of
  backends (`cpu` | `cuda` | `metal` | `vulkan`); the CPU base is
  *always* compiled and each set member adds its backend on top
  (empty / unset = CPU only — the lean, viable default). It drives,
  per backend, the CMake options `GGML_CUDA` / `GGML_METAL` /
  `GGML_VULKAN` of the two ggmls + the `tldl_gpu_*` cfgs. At runtime,
  `gpu.rs` detects the ggml devices and falls back to CPU if the
  requested GPU is absent. On Windows, `cuda` requires the **MSVC** target and `CUDA_PATH`
  (nvcc only accepts `cl.exe` as host); `build.rs` sets
  `CUDA_CUDART` (CMake ≥ 4 does not look for `lib/x64` for the GNU
  target `X8664`) and `CMAKE_CUDA_HOST_COMPILER` (the toolchain's g++,
  otherwise nvcc looks for `cl.exe`); `TLDL_CUDA_ARCHS` pins a lean
  architecture set (CI: no `native`/Blackwell probing on a GPU-less
  runner). `build.rs` pins `GGML_CUDA_NO_VMM=ON`: `ggml-cuda` then
  references **no** CUDA *driver* API (`cu*`) → no hard load-time
  import of `nvcuda.dll`/`libcuda.so` (C3 — the binary must load on a
  GPU-less machine); the driver is dlopen'd by cublas/cudart at
  first use. The *remaining* hard imports (`cublas`/`cublasLt`/
   `cudart` + the `vulkan` loader), resolved at image load before any
   Rust runs, are shipped by the installers **next to the exes**: NSIS
   `.nsh` hook + WiX fragment under `src-tauri/bundle/` (CI overwrites
   them with the staged dir baked in, sourced from the CI's own
   CUDA 12.8.0 / Vulkan SDK installs) and linuxdeploy auto-bundling in
   the AppImage - ci.md "GPU backends (F10)". The `cudart`/`cublas` `#[link]`s are OS-`kind`-dependent — `static` on Windows (the import libs `cudart.lib`/`cublas.lib` in `lib/x64`), `dylib` on GNU (`-lcudart`/`-lcublas` → the shared `libcudart.so`/`libcublas.so` in `lib64`; a `static` link would look for the absent `libcudart.a`/`libcublas.a`); `cublasLt` is not linked (no `cublasLt` symbols in `ggml-cuda` — `libcublas` carries the load-time dep, which the installers bundle). `vulkan` links the Vulkan
   **loader** — name OS-dependent (cf. the CUDA `#[link]`s above):
   the Windows SDK ships the *import* lib as `vulkan-1.lib` (the
   loader's DLL is `vulkan-1.dll`), so MSVC links `vulkan-1`; GNU
   links `vulkan` (`-lvulkan` → `libvulkan.so`) — and
  `metal` (macOS only) links the `Foundation`/`Metal`/`MetalKit`
  frameworks **and** the ObjC runtime (`libobjc`) — carried
  **in-source** (`#[link]` in `src/asr/mod.rs` +
  `src/tldl_llm_bin.rs`, both binaries), because a *static*
  ggml archive propagates none of it (undefined `MTL*` /
  `_objc_*`) and the build script's link directives do not
  reach the `tldl-llm` binary's link line (only in-source
  `#[link]` does). `vulkan`'s `VULKAN_SDK` env is read by
  `build.rs` for the `rustc-link-search` of the loader — NESTED
  at `<SDK>/lib/VulkanLoader/lib/` on Linux (a path
  `find_library` never reaches, so `find_package(Vulkan)` is
  anchored with an explicit `-DVulkan_LIBRARY`) — same env the
  vendored ggml CMake reads.
- **Running GPU dev (Windows)**: `npm run dev:gpu` → wrapper
  `src-tauri/scripts/dev-gpu.ps1`: re-loads the captured VS env
  (`vscmd_env.txt`, to be regenerated if the Build Tools move), sets
  `TLDL_GPU=cuda` + `CUDA_PATH`, puts `bin\x64` (cublas64/cudart64) on
  the runtime PATH (DLLs loaded at boot), then `npm run tauri dev`. A
  `tauri dev` in a bare shell fails (build script without VS env;
  `STATUS_DLL_NOT_FOUND` without the CUDA runtime).
- **Unlinked backends pinned `OFF`** (single source of truth):
  `build.rs` pins every backend *not* in the `TLDL_GPU` set `OFF`
  up front (`GGML_CUDA`/`GGML_METAL`/`GGML_BLAS`/`GGML_VULKAN`
  **and** `GGML_ACCELERATE`), then turns ON exactly the set members
  it links — a CPU-only build (empty set) is thus **pure-CPU**.
  The Apple ggml defaults (`GGML_METAL`/`GGML_BLAS`/
  `GGML_ACCELERATE` ON) would otherwise make the core
  `ggml-backend-reg.cpp` reference `ggml_backend_*_reg` of archives
  we never link (undefined symbols at the final link), and the
  explicit `OFF` also beats a sticky CMake cache from a prior GPU
  configure in the same build dir. `GGML_ACCELERATE` (vDSP/BLAS) is
  pinned `OFF` too: its path in `ggml-cpu` did not build on the
  arm64 runner and would skew with `GGML_BLAS=OFF` — no vDSP, no
  Accelerate framework link. The `#[link Accelerate]` /
  `framework=Accelerate` directives are now inert (kept for a
  future vDSP revisit). cf. ci.md “macOS”.
- `rusqlite` pinned to **0.38** (last with the `bundled` feature):
  SQLite compiled into the app, no system dependency (C1/C2).
- **Only network dependency** (C4): `reqwest` blocking + rustls (pure
  Rust TLS, `aws-lc-rs` provider) — used only by F11.

### 10.1 Windows target: MSVC or MinGW (GNU)

- **MSVC** (`x86_64-pc-windows-msvc`): the Common-Controls v6 manifest
  is emitted automatically — `cargo build` **and** `cargo test` pass
  without precaution. It is the only usable target for
  `TLDL_GPU=cuda`.
- **MinGW/WinLibs** (`x86_64-pc-windows-gnu`): `build.rs` detects the
  GNU target — CMake via **Ninja**, ggml **without OpenMP**
  (`GGML_OPENMP=OFF`), copies of the archives with the `lib` prefix
  (`libggml.a`, required by GNU `ld`). The GNU linker does not merge the
  Common-Controls v6 manifest required by `rfd`/`TaskDialogIndirect`:
  the app loads (v6 is in it, verified) but the **test binary**
  `cargo test` dies at loading with **0xC0000139** — hence the
  `tldl-e2e` binary (§10.2).

### 10.2 Out-of-app E2E — `tldl-e2e` binary

The test binary being unusable on the GNU target (0xC0000139),
E2E validation goes through a dedicated `tldl-e2e` binary (`src/tldl_e2e.rs`):
it only links `tldl_lib::pipeline` (neither the Tauri shell nor `rfd`) and
loads without the v6 manifest. It is a `[[bin]]` gated behind
`required-features = ["dev-tools"]` (a release build never bundles it — §5.2);
build/run it locally with `cargo run --features dev-tools --bin tldl-e2e <…>`.

```
tldl-e2e <fichier_média> [dossier_ffmpeg]     # pipeline complet (F3)
TLDL_E2E_LLM=<id>                            # modèle LLM (sinon qwen25-7b-q4)
TLDL_E2E_DIAR=<N>                           # F9 : vide = off, 0 = auto, N = exactement N
TLDL_E2E_LANG=<code>                         # langue ASR du mode pipeline (sinon auto — l'app lit sa config)
TLDL_E2E_GPU=1                               # GPU du mode pipeline (sinon CPU ; résolu par `gpu::resolve` comme l'app)
tldl-e2e download <id> <url>                 # F11 : moteur models::download
tldl-e2e delete <id>                         # F11 : moteur models::delete
tldl-e2e history                             # F7 : storage save/list/get/search
tldl-e2e devices                             # F10 : devices ggml + gpu::resolve
tldl-e2e section [fichier_média]             # F14 : coupe [20 %, 80 %]
TLDL_E2E_ASR=<id>                           # modèle ASR du mode section (sinon small)
tldl-e2e llm                                 # carry LLM : passe réelle « 10 phrases »
tldl-e2e llm-remote                          # F17 : passe LLM distante (serveur local)
tldl-e2e resummarize                         # F16 : re-résumé (LLM seul)
tldl-e2e folders                             # F19 : storage dossiers
tldl-e2e contexts                            # F15 : storage contextes
```

The `[dossier_ffmpeg]` argument is optional: `media.rs` self-locates
(`TLDL_FFMPEG_DIR` → bundle `<exe>/_up_/assets/ffmpeg/` → back up the
repo `assets/ffmpeg/` → PATH). `TLDL_E2E_LLM` is the GGUF's id
(`models/llm-<id>.gguf`).

Modes:

- **pipeline**: probe → WAV 16 kHz → transcription → diarization (F9,
  if `TLDL_E2E_DIAR`) → summary (real LLM if GGUF dropped; else
  graceful degradation — transcription preserved + banner
  `modèle LLM absent` (quoted banner text)).
- **download**: real engine `models::download` (local
  `HttpListener` HTTP or real HTTPS); assertion `disk size =
  progress = Content-Length`, no `.part` residue on failure.
- **delete**: real engine `models::delete` on a fake file
  (no real model touched).
- **history**: fake `storage` round-trip in a
  temporary folder (never the real history).
- **section**: two passes over `jfk.wav` (complete file + section
  [20 %, 80 %]) — bounds reported, segments in the section, text
  shorter than the complete one.
- **llm**: real pass of the LLM — real generation on the real model
  (default `qwen25-7b-q4`) with the context `Résume en 10 phrases
  maximum.` (quoted context example), **long** transcription
  (≈ 700 tokens, beyond the old `n_batch` 512) → checks:
  **natural EOS** (stop before
  `max_tokens`), **no meta-preamble** (`voici le résumé…` (quoted
  example)), **at most 10 sentences** (heuristic on terminal
  punctuation). Model missing → ignored (exit 0), like the other modes.
- **llm-remote**: pass of **F17** — local HTTP server **in-process**
  (`127.0.0.1`, ephemeral port, no network required) answering
  `POST /v1/chat/completions`; checks the request shape
  (path, Bearer auth, body: model / temperature / `max_tokens` /
  `stream:false` + the `build_prompt` prompt **as is**), the content
  received **verbatim** (no parasitic quotes — regression
  `as_str`) and the progress 0 → `max_tokens` (no streaming in
  v1).
- **resummarize / folders / contexts**: engines `re_summary` / folders
  / contexts on fake data.

> Side tool `tldl-manifest` (`src/manifest_tool.rs`):
> diagnostic/patch of the PE manifest of a Windows binary (checks v6,
> `dump` of the `.rsrc` tree). Out of the critical path — do not
> invoke it on a functional binary (the `patch` mode has demonstrated its
> limits on the GNU target). Like `tldl-e2e`, it is
> `required-features = ["dev-tools"]`: build/run it with
> `cargo run --features dev-tools --bin tldl-manifest <…>`.

### 10.3 macOS — Apple Silicon (`aarch64-apple-darwin`)

The macOS build is done **on** a Mac (C2 — no cross-compilation from
Windows; the DMG/ZIP is assembled on the build machine). Prerequisites:
Xcode Command Line Tools (`xcode-select --install`) and CMake
(`brew install cmake`).

Mechanics (`build.rs` + `tldl_llm_bin.rs`, cf. §5.2):

- `Toolchain::Apple`: `env::consts::OS == "macos"` + `/usr/bin/c++`
  present; the `PATH` separator is `:` (fn `path_sep`, used by
  `find_cmake` / `gnu_candidates` / `find_toolchain`).
- No Ninja (default generator: Unix Makefiles), no
  `lib` prefix to forge (Apple CMake archives already
  emit `lib*.a`), no CUDA anchoring (no-op outside Windows).
- **C++ runtime libc++**: double measure — the build script emits
  `cargo:rustc-link-lib=dylib=c++` (the app) and `tldl_llm_bin.rs`
  pins `#[cfg(target_os = "macos")] #[link(name = "c++")]`
  (the `tldl-llm` binary — the emission of the build script does not reach its
  link line); a duplicate `-lc++` is harmless.
- **GPU (F10)**: `TLDL_GPU=metal` refuses a non-macOS host (gate in
  `build.rs`); on the Mac, `GGML_METAL=ON` of the two ggmls + cfg
  `tldl_gpu_metal` → `#[link]` `ggml-metal` (app, `asr/mod.rs`) and
  `tldl_ggml-metal` (`tldl-llm`); `gpu.rs` detects Metal at
  runtime and falls back to CPU if absent.

### 10.4 Release pipeline (GitHub Actions)

Releases are built by GitHub Actions on every **push to `master`**
(`.github/workflows/release.yml`): a matrix over the three target triples
(Windows MSVC, Linux, macOS arm64 / Apple Silicon) builds the installers
(NSIS `.exe` + MSI / `.AppImage` / `.dmg`) and creates / updates a **draft**
release `v<version>` (version from `tauri.conf.json`), uploaded via
`softprops/action-gh-release`. Nothing is auto-published — publish the draft
manually (see ci.md).

The build is self-contained in CI: `vendor/` (whisper.cpp + llama.cpp) is
cloned at the pinned SHAs (workflow `env`), the per-target **FFmpeg** is
downloaded (best-effort; the app falls back to a system FFmpeg on `PATH`),
and `tldl-llm` is **auto-bundled** as a `[[bin]]` (the app build's
`cargo build --bins` compiles it; the bundler ships it next to the main
exe — §5.2; the two dev tools are `required-features=["dev-tools"]`, so a
release build does not bundle them). Windows enters the
VS dev shell **`-Arch amd64`** (a bare entry is **x86** by default → the C++
engines build as x86 → `LNK4272`) to expose
`cl.exe` / `INCLUDE` / `LIB` and persists the dirs the build needs on
`PATH` — the **x64 MSVC bin**, the **x64 Windows Kits/SDK bin**, and the
**Ninja** dir (not the whole dev-shell PATH — its **X86 MSVC bin**'s x86
`cl` would build the C++ engines as x86 → `LNK4272` against the x64 Rust
target). CMake + the **Ninja** generator (NOT NMake — the NMake generator
crashed `U1077 … 0x2` in the `vulkan-shaders-gen` subbuild; the GNU target
also uses Ninja), mirroring the local `dev-gpu.ps1`. See **ci.md** for the
full rationale and how to change the pipeline.
