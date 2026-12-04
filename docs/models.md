# AI models & hardware profiles

Principle (C3): **small but good, quantized, GPU optional**.
MVP baseline: **ASR `small` + LLM 7B–8B Q4_K_M**.
The two engines never overlap in the pipeline
(ASR first, then LLM) → RAM is sized to the **maximum**,
not to the sum.

## 1. ASR — whisper.cpp (GGUF files, f16)

| Model | File | RAM (est.) | Speed on recent CPU* | Use |
|---|---|---|---|---|
| tiny | ~75 MB | ~0.5 GB | ~5× realtime | test / ultra-light |
| base | ~150 MB | ~1 GB | ~3–4× realtime | low-end, FR correct |
| **small** ⭐ | ~480 MB | ~1.5 GB | ~1.5–2× realtime | **recommended default** |
| medium | ~1.55 GB | ~3 GB | **2.5× realtime** (measured — F12) | finer FR, strong CPU |
| large-v3-turbo | ~1.6 GB | ~3.5 GB | GPU recommended | top quality / speed |

\* Estimated, except **medium** (measured — F12). Q5_K_M / Q8_0 quantizations possible
(−10 to −20 % RAM, negligible loss).
Language: auto-detection with FR bias; "force FR" option.

## 2. LLM summary — llama.cpp (GGUF, Q4_K_M by default)

| Family | File | RAM/VRAM (est.) | Remark |
|---|---|---|---|
| Qwen2.5 1.5B | ~1 GB | ~2 GB | ultra-light / tests (simple summaries) |
| Qwen2.5 3B | ~2.1 GB | ~3.5 GB | `Léger` profile, good FR |
| Gemma 3 4B | ~2.7 GB | ~4 GB | excellent value/quality |
| **Qwen2.5 7B / Llama 3.1 8B** ⭐ | ~4.7 GB | ~6–7 GB | **`Équilibré` default** |
| Gemma 3 12B | ~7.5 GB | ~9–10 GB | `Puissant` profile |

- Temperature: **0.3** (summary = deterministic) — adjustable (F6)
- Context: **8 k tokens** (10 min of audio ≈ 1.5–2 k words → amply covered)
- If the transcription exceeds the context: summary in chunks then
  merge (mechanics to be defined)
- Models handled **directly by the app** (GGUF catalog, F6/F11):
  no external daemon (ADR-003)

## 3. Profiles (presets of the "Configuration" page — F6)

| Profile | Target machine | ASR | LLM | Device | Min RAM |
|---|---|---|---|---|---|
| **`Léger`** | 8 GB, CPU only | base | Qwen2.5 3B Q4 | CPU | 8 GB |
| **`Équilibré`** ⭐ | 16 GB, GPU 6–8 GB or recent CPU | small | 7B–8B Q4_K_M | auto (GPU if available) | 16 GB |
| **`Puissant`** | GPU 12–16 GB, 32 GB | medium / large-v3-turbo | 12B Q4_K_M | GPU | 32 GB |

## 4. Management rules

- Download **opt-in** (F11); offline = manual drop-in to `models/`
- **Deletion** of a local model (F11): `Supprimer` ("Delete") button on an
  installed model — the file is removed from `models/`, the model
  becomes "to be downloaded" again
- Estimate displayed **before** each download (F6)
- Only one LLM loaded at a time (load/unload managed by the app — F6)
- Benchmarks (F12): measured values replace the estimates here

## 5. Download sources (F11)

Hugging Face, one URL per model (catalog: `src-tauri/src/models.rs`):

| Model (id) | Hugging Face repo | File |
|---|---|---|
| tiny / base / small / medium / large-v3-turbo (ASR) | `ggerganov/whisper.cpp` | `ggml-{id}.bin` (f16) |
| qwen25-1.5b-q4 | `bartowski/Qwen2.5-1.5B-Instruct-GGUF` | `Qwen2.5-1.5B-Instruct-Q4_K_M.gguf` |
| qwen25-3b-q4 | `bartowski/Qwen2.5-3B-Instruct-GGUF` | `Qwen2.5-3B-Instruct-Q4_K_M.gguf` |
| gemma3-4b-q4 | `ggml-org/gemma-3-4b-it-GGUF` | `gemma-3-4b-it-Q4_K_M.gguf` |
| qwen25-7b-q4 ⭐ | `bartowski/Qwen2.5-7B-Instruct-GGUF` | `Qwen2.5-7B-Instruct-Q4_K_M.gguf` |
| llama31-8b-q4 ⭐ | `bartowski/Meta-Llama-3.1-8B-Instruct-GGUF` | `Meta-Llama-3.1-8B-Instruct-Q4_K_M.gguf` |
| gemma3-12b-q4 | `ggml-org/gemma-3-12b-it-GGUF` | `gemma-3-12b-it-Q4_K_M.gguf` |

Catalog rules:

- **Quantization in UPPERCASE in file names** (`-Q4_K_M.gguf`) — the
  official `Qwen/Qwen2.5-7B-Instruct-GGUF` repo is **sharded**
  (`…-00001-of-00002.gguf`) → not referenced; `bartowski` /
  `ggml-org` provide the single file.
- The `ggml-org/Qwen2.5-*-GGUF` and
  `ggml-org/Meta-Llama-3.1-8B-Instruct-GGUF` repos **do not exist** (HF
  returns 401 for a nonexistent repo) → Qwen/Llama served by
  `bartowski/*`; only the Gemmas are on `ggml-org`.
- Repo is resolved case-insensitively (HF redirect); the **file** is
  case-sensitive — hence this table as the source of truth. Each URL is
  verified via the HF API (`/api/models/{repo}/tree/main`) before being
  put in the catalog.
- Write: `.part` + **atomic rename** into `models/` — never a
  half-model; cancellable at any time, size known in advance (already
  documented §4).
- Engine validated E2E (`tldl-e2e download <id> <url>` — local HTTP + real HTTPS)
  and **real HF download confirmed in the app** (Gemma 3 4B, 2 489 757 856
  bytes, size matching the repo).
- **Out of catalog (F18)**: the `Mode avancé` (Configuration page)
  accepts a **URL of any kind** (ASR / LLM / speaker type) — the
  file goes through the **same engine** (`.part` + atomic rename,
  cancellation), then the model is **registered** (`Config.custom_models`)
  : it shows up in the picker and is selectable like the others.
  Hugging Face normalization: `/blob/…` (HTML page) → `/resolve/…`
  (raw file); a download < 10 MB is refused and removed
  (web page, not a model).

## 6. Measurements — F12 bench (21/11/2026)

Audio: JFK (EN) looped 5 / 10 / 30 min (~120 words/min). Models:
**whisper-medium** (ASR) + **qwen25-7b-q4** (LLM) — the `Équilibré`
defaults. Two devices measured: **CPU** (Intel Core i5-14600KF,
20 threads) and **GPU** (NVIDIA GeForce RTX 4070 Ti SUPER, 16 GB, compute
8.9 — CUDA build `TLDL_GPU=cuda`). Clean run (Qwen stopped — no
contention), re-run by script: CPU then GPU, one report per device.

**Per-device view (ASR + LLM, total):**

| Duration | CPU — ASR | CPU — total | GPU — ASR | GPU — total | Total gain |
|---|---|---|---|---|---|
| 5 min | 122.1 s | 135.8 s | 5.4 s | 9.1 s | 14.9× |
| 10 min | 232.7 s | 246.5 s | 9.2 s | 12.7 s | 19.4× |
| 30 min | 695.0 s | 719.2 s | 25.3 s | 29.8 s | 24.1× |

**CPU** (i5-14600KF):

| Duration | ASR medium | RTF | LLM 7B Q4 | load+prompt | gen. | t/s |
|---|---|---|---|---|---|---|
| 5 min | 122.1 s | 0.41 | 13.6 s | 10.4 s | 3.3 s | 30.0 |
| 10 min | 232.7 s | 0.39 | 13.8 s | 10.5 s | 3.3 s | 28.4 |
| 30 min | 695.0 s | 0.39 | 24.2 s | 18.5 s | 5.7 s | 23.4 |

**GPU** (RTX 4070 Ti SUPER):

| Duration | ASR medium | RTF | LLM 7B Q4 | load+prompt | gen. | t/s |
|---|---|---|---|---|---|---|
| 5 min | 5.4 s | 0.02 | 3.7 s | 1.7 s | 2.1 s | 53.1 |
| 10 min | 9.2 s | 0.02 | 3.5 s | 1.4 s | 2.1 s | 40.7 |
| 30 min | 25.3 s | 0.01 | 4.5 s | 2.0 s | 2.5 s | 52.7 |

- **ASR medium**: CPU ≈ **2.5× realtime** (RTF 0.39) — corrects the
  "~1×" estimate from §1; **GPU ≈ 55–70× realtime** (RTF
  0.01–0.02).
- **LLM 7B Q4**: the "load+prompt" follows the size of the
  transcription (10.4 → 10.5 → 18.5 s on CPU; ~1.5–2 s on GPU —
  VRAM load near zero); the generation holds at **~23–30 t/s on
  CPU** (slight pullback when the prompt grows — KV cache) and
  **~41–53 t/s on GPU** (flash attention).
- **F4 criterion (< 60 s / 10 min)**: **reached on GPU** — 10 min
  processed in **12.7 s** (ASR 9.2 s + LLM 3.5 s, 4.7× headroom);
  **not reached on CPU** (246.5 s, ≈ 2.4× realtime). The target is
  a GPU target — the 4070 Ti meets it.
- **Not measured**: tiny / base / small / large-v3-turbo (ASR) and the
  other LLMs — models absent (no surprise downloads — F11
  opt-in).

## 7. Speakers — diarization (F9) ✅ model decided

Format **ONNX** (no GGUF): run by ONNX Runtime **loaded at
runtime** (feature `load-dynamic` of `ort` — dlopen of the bundled prebuild
`assets/onnxruntime/<target>/`, FFmpeg pattern of `media.rs`), ADR-008.
**F11 opt-in** — download or manual drop-in to `models/`
(same `.part` + atomic rename rule as §5). The model is the only
`diar` "kind" in the catalog (`diar-<id>.onnx`).

| Model | Remark |
|---|---|
| **Wespeaker ECAPA-TDNN 512** ✅ | ONNX export `voxceleb_ECAPA512.onnx` (192-d embedding) — the format read by the pipeline |
| CAM++ (Wespeaker) | `voxceleb_CAM++.onnx` — **rejected at the F12 bench** (below) |
| 3D-Speaker ECAPA-TDNN | `ecapa-3dspeaker.onnx` (ONNX export **dynamic axes**, `feats`/`embs` contract identical — drop-in) — **rejected at the F12 bench** (below) |
| ~~pyannote~~ | excluded (Python runtime — ADR-008) |

- **Decided choice (F12 bench done) — ECAPA-TDNN 512, CAM++ and
  3D-Speaker rejected**:
  the bench compared the **three** per transcription segment (no
  arbitrary windowing) on the bakery dialogue (2 FR voices), JFK (1 EN voice)
  and synthetic (2/3 voices). Control: Python↔Rust cos = 1.00000
  (same embeddings in both languages) **and** torch↔ORT = 1.00000
  on the 3D-Speaker export. Results:

  | Regime | ECAPA | CAM++ | 3D-Speaker |
  |---|---|---|---|
  | bakery (2 FR voices) | auto_k=2, 1/13, intra med. 0.56/0.51, inter med. 0.550 | auto_k=2, 1/13, intra 0.63/0.55, inter med. 0.567 | auto_k=2, 10/4, intraA 0.495 / intraB 0.397, inter med. 0.466 |
  | JFK 1-voice (1.6-s windows) | cos med. 0.645 | cos med. **0.198** | cos 0.700 |
  | synthetic 2 voices | intra 0.82/0.99, inter **0.449** (separated) | intra **0.19/0.11**, inter 0.619 (degenerate) | intra 0.99/0.99, inter 0.762 (separated, auto_k=2) |

  - **CAM++ rejected**: its **real-voice** embeddings are almost
    orthogonal to each other (JFK cos 0.198; synth. intra 0.19/0.11) —
    the model does not produce stable similarity for the same
    voice: no clustering can extract structure from it. On
    the bakery dialogue it is *worse* than ECAPA (inter 0.567 vs 0.550 — the
    cloud is even more confused there).
  - **3D-Speaker rejected**: trained on conversations (3D-Speaker data),
    it is *functional* (JFK cos 0.700, synth. intra
    0.99/0.99 separated) but it **does not separate either** the two
    voices of the bakery dialogue (intraA 0.495 / intraB 0.397 ≈ inter 0.466 —
    inter-correlated cloud, no structure, 10/4 partition mixed)
    : no gain over ECAPA. The old exclusion (Axera NPU /
    Python runtime) no longer applies — the official export
    script produces an ONNX with **dynamic axes**
    (`feats` [B,T,80] → `embs`
    [B,192], drop-in, zero Rust code) — it is the **bench** that
    rejects it, not ADR-008.
  - **ECAPA kept** — but a **model limit, not clustering**:
    the 14 embeddings of the bakery dialogue form an **inter-correlated
    cloud**
    (intra 0.56/0.51 ≈ inter 0.550): the two voices of the dialogue
    are not separated by this model (no partition can).
    **Three models** (ECAPA, CAM++, 3D-Speaker) fail on the same
    sample → this is a **model/data** limit (VoxCeleb / conversation training)
    vs. a continuous FR conversation,
    not a bug — the 1st segment (intro) is the only one identified as
    apart. This is the best behavior available within the scope of
    ADR-008 (ONNX CPU, no pyannote).
- **ASR CPU/GPU parity — app's "6 speakers" diagnostic**:
  the **GPU** ASR (app config `useGpu: true`) shifts the
  segment bounds by ~0.3 s relative to CPU (bakery dialogue: 0/4/6/8/16/18/
  21/24/… vs. 0/4.3/6.3/8.3/16.3/…) — the per-segment
  embeddings change, and the **dip of the merge curve moves from
  k=2 (CPU) to k=6 (GPU)**: auto → **6** clusters (sizes [1,5,1,5,1,1]; curve
  0.80…0.18, biggest jump g=0.14→k=6 vs. g=0.10→k=2) where
  CPU gives 2 (1/13). Reproduction **bit-exact**: `tldl-e2e` with
  `TLDL_E2E_GPU=1 TLDL_E2E_LANG=fr` (segment bounds identical to
  the app's — run #33 of the history, partition [1,5,1,5,1,1]). The "6"
  is the app's auto output under GPU — not a UI bug (badges
  follow the pipeline's labels) nor a stale binary.
  **Forced N = exactly N** in both cases: N=2 → 2 clusters
  (partition CPU [1,13], GPU [2,12] — dialogue non-alternated, cf.
  above: the two voices do not separate on any device).
- **Speaker count detection (F12 — rule decided)**:
  `diar::auto_k` — the **dip** of the merge curve (biggest
  jump ≥ `MIN_GAP` = **0.05**) **and** the **collapse condition**:
  the cut is only accepted if the **last** merge is ≤
  `COLLAPSE_RATIO` = **0.55** × the **first** (the curve *collapses*
  when there are multiple voices — ratio ≤ 0.50: bakery dialogue 0.254,
  synth. 2/3 voices 0.50 — and drifts gently on 1 voice — ratio ≥ 0.57:
  JFK 1.6 s×6 0.574, 2.4 s×4 0.610, 3.2 s×3 0.829, 4.8 s×2 1.0).
  **8/8 regimes of the bench classified** (margin to the threshold 0.024–0.296).
  Without a collapse or without a jump ≥ `MIN_GAP` → single voice. The jump
  **alone** overestimated the 1-voice files (JFK 2.4 s×4 → 3, 1.6 s×6 →
  5, 3.2 s×3 → 2) — the drift of a single voice produces intra jumps
  that overlap the inter-voice jumps: no jump threshold can
  discriminate, only the final/initial ratio does.
  **`Count { n }` = exactly N** (`kmeans(n)`) — the explicit choice
  by the user is authoritative (they know their file), no more
  `min(auto_k, N)`.
- **Size / RAM**: 24 MB (f32), RAM negligible vs. ASR/LLM.
- **CPU cost (measured, F12)**: **7 ms/segment** ORT alone (bakery dialogue,
  14 segments of 2–10 s, i5-14600KF) — fbank on top, ≪ realtime
  (C3 target met): **one embedding per segment** (fbank frames
  of the whole utterance — ONNX input `feats` `[B,T,80]`, `T` free:
  the TDNN is conv + global pooling, verified on T = 150…800 frames).
- **Source**: `Wespeaker/wespeaker-voxceleb-ecapa-tdnn512` (HF) —
  `voxceleb_ECAPA512.onnx` (24 861 931 bytes), URL verified via the HF API
  (`/api/models/{repo}/tree/main`) before being put in the catalog (rule §5).
  Only the `.onnx` files are in the catalog (not the repo's `.pt` PyTorch —
  ADR-008).
