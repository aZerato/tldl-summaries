// Types shared frontend ↔ Rust core (cf. src-tauri).
//
// Wire convention: the Rust types carry `#[serde(rename_all =
// "camelCase")]` and Tauri 2 only converts the ARGUMENTS of the
// commands (JS → Rust), never the return values — which therefore
// arrive with their serde keys (camelCase). The interfaces below
// reflect the real JSON.

export interface MediaInfo {
  path: string;
  durationSecs: number;
  hasVideo: boolean;
  hasAudio: boolean;
  format: string;
}

export interface Segment {
  start: number;
  end: number;
  text: string;
  /** F9: speaker of the segment (« Intervenante 1 »…) ; `undefined` if
   *  no diarization (disabled or model absent). */
  speaker?: string;
}

export interface Transcription {
  text: string;
  segments: Segment[];
  language: string;
}

export interface PipelineOutput {
  transcription: Transcription;
  summaryMarkdown: string;
  /** Summary unavailable (LLM model absent) — explanatory message. */
  summaryError: string | null;
  asrModel: string;
  llmModel: string;
  /** Device used (F10): e.g. « CPU », « NVIDIA … ». */
  device: string;
  /** Fallback note (F10): GPU requested but not detected (CPU execution). */
  deviceNote: string | null;
  /** Path of the source file (F13) — audio player of the result page. */
  file: string;
  durationSecs: number;
  /** F14: start of the processed section, in the source file (s);
   *  `0` if the full file was processed. */
  sectionStart: number;
  /** F14: end of the processed section, in the source file (s);
   *  `= durationSecs` if the full file was processed. */
  sectionEnd: number;
  /** F9: diarization degradation note — `null` if the
   *  speakers are present or the separation is disabled. */
  diarError: string | null;
}

/** ggml compute device (F10). */
export interface DeviceInfo {
  name: string;
  /** "cpu" | "gpu" | "igpu" | "accel". */
  kind: string;
}

export interface Progress {
  step: string;
  position: number;
  total: number;
}

export interface ModelInfo {
  id: string;
  kind: "asr" | "llm" | "diar";
  name: string;
  sizeMb: number;
  quant: string;
  ramGb: number;
  isDefault: boolean;
  available: boolean;
}

/// Progress of a model download (F11) — `model-download-progress`
/// event.
export interface DownloadProgress {
  id: string;
  received: number;
  total: number;
}

export interface HistoryRecord {
  id: number;
  file: string;
  /** Unix timestamp (seconds) — to format on the UI side. */
  created: number;
  durationSecs: number;
  asrModel: string;
  llmModel: string;
  /** Compute device used (F10); empty before the migration. */
  device: string;
  /** Name of the prompt context (F15); empty before the migration. */
  contextName: string;
  transcription: string;
  /** Full JSON of the `Transcription` (text + segments + language);
   *  `null` on rows written before the migration. */
  transcriptionJson: string | null;
  summaryMarkdown: string;
  /** Storage folder (F19); `null` = « Sans dossier ». */
  folderId: number | null;
  /** F14: start of the processed section, in the source file (s);
   *  `0` if the full file was processed. */
  sectionStart: number;
  /** F14: end of the processed section, in the source file (s). */
  sectionEnd: number;
}

/** Storage folder (F19): results are filed into at most one
 *  folder; « Sans dossier » is the default state (never removed by
 *  deleting a folder). */
export interface Folder {
  id: number;
  name: string;
  /** Unix timestamp (seconds) — to format on the UI side. */
  created: number;
  /** Number of recordings filed in this folder. */
  count: number;
}

/** Prompt context (F15) — reusable **summary** instructions:
 *  only acts on the LLM step, never on the transcription. */
/** Frontend view: metadata of the displayed recording (Result page) —
 *  the Rust return `PipelineOutput` does not carry it. */
export interface ResultMeta {
  /** Name of the prompt context (F15); empty = pre-migration rows. */
  contextName: string;
  /** Unix timestamp (seconds). */
  created: number;
}

export interface PromptContext {
  id: number;
  name: string;
  instructions: string;
  isFavorite: boolean;
  /** Unix timestamp (seconds) — to format on the UI side. */
  created: number;
}

export interface AppConfig {
  profile: "leger" | "equilibre" | "puissant";
  asrModel: string;
  llmModel: string;
  language: string;
  temperature: number;
  useGpu: boolean;
  /** F9: speaker separation (diarization) enabled. The number
   *  of speakers (auto / N) is not persisted: it is asked at
   *  transcription time (argument of `run_pipeline`). */
  diarize: boolean;
  /** F17: remote LLM provider (OpenAI-compatible) — `null` = local LLM
   *  (llama.cpp) by default. Opt-in "at your own risk" (the summary
   *  goes over the network). */
  llmProvider: LlmProvider | null;
  /** F18: models downloaded out of catalog via URL (advanced mode). */
  customModels: CustomModel[];
}

/** F17: remote LLM provider — the prompt is sent to
 *  `{baseUrl}/chat/completions` (OpenAI-compatible). */
export interface LlmProvider {
  /** Base URL — e.g. `http://localhost:11434/v1` (Ollama). */
  baseUrl: string;
  /** Model ID on the provider side (e.g. `llama3.1`, `qwen2.5:7b`). */
  model: string;
  /** API key (many local providers do not ask for one). */
  apiKey: string;
}

/** F18: model downloaded out of catalog via a URL (advanced mode). */
export interface CustomModel {
  id: string;
  /** "asr" | "llm" | "diar" */
  kind: string;
  name: string;
  sizeMb: number;
}
