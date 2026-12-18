import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import type {
  AppConfig,
  DeviceInfo,
  Folder,
  HistoryRecord,
  MediaInfo,
  ModelInfo,
  PipelineOutput,
  PromptContext,
  Transcription,
} from "../types";

// F13: converts a system path into an `asset://` URL served by the
// asset protocol (tauri.conf.json: `app.security.assetProtocol`) —
// reading the source media in the player of the result page.
export { convertFileSrc };

// Tauri 2 converts the arguments of the commands (camelCase JS →
// snake_case Rust); the RETURN VALUES are not converted: they follow
// the serde attributes of the Rust structs (`rename_all = "camelCase"`,
// cf. types.ts).
export const probeMedia = (path: string) =>
  invoke<MediaInfo>("probe_media", { path });

export const runPipeline = (
  input: string,
  asrModel: string,
  llmModel: string,
  language: string,
  /** ID of the prompt context (F15); `null` = default context. */
  contextId: number | null,
  /** F14: processed section (s, absolute bounds of the source file);
   *  `null` = full file. */
  sectionStart: number | null,
  /** F14: end of section; `null` or `0` = up to the end of the file. */
  sectionEnd: number | null,
  /** F9: number of speakers requested at transcription time;
   *  `0` = auto (detected by the clustering). */
  diarSpeakers: number,
) =>
  invoke<PipelineOutput>("run_pipeline", {
    input,
    asrModel,
    llmModel,
    language,
    contextId: contextId === null ? null : contextId,
    sectionStart: sectionStart === null ? null : sectionStart,
    sectionEnd: sectionEnd === null ? null : sectionEnd,
    diarSpeakers,
  });

export const listModels = () => invoke<ModelInfo[]>("list_models");

export const downloadModel = (id: string) =>
  invoke<null>("download_model", { id });

export const cancelModelDownload = (id: string) =>
  invoke<boolean>("cancel_model_download", { id });

export const deleteModel = (id: string) => invoke<null>("delete_model", { id });

/** F18: download a model **out of catalog** via a URL (advanced
 *  mode). The file is placed in `models/` and the model is registered
 *  to appear in the selector and be selectable. `kind` =
 *  "asr" | "llm" | "diar". */
export const downloadCustomModel = (
  kind: string,
  id: string,
  name: string,
  sizeMb: number,
  url: string,
) => invoke<null>("download_custom_model", { kind, id, name, sizeMb, url });

export const listHistory = (limit = 50) =>
  invoke<HistoryRecord[]>("list_history", { limit });

export const getHistory = (id: number) =>
  invoke<HistoryRecord>("get_history", { id });

export const searchHistory = (query: string) =>
  invoke<HistoryRecord[]>("search_history", { query });

/** Results already produced for a file (F16) — most recent first. */
export const historyForFile = (file: string) =>
  invoke<HistoryRecord[]>("history_for_file", { file });

/** Re-summary of a recording **without re-transcribing** (F15/F16):
 *  only the LLM step is relaunched (chosen context), the stored
 *  transcription is reused. Returns the newly recorded recording. */
export const reSummarize = (id: number, contextId: number | null) =>
  invoke<HistoryRecord>("re_summarize", {
    id,
    contextId: contextId === null ? null : contextId,
  });

/** Deletes a recording from the history (F7). */
export const deleteHistory = (id: number) =>
  invoke<null>("delete_history", { id });

/** Creates a storage folder (F19); returns the id. */
export const createFolder = (name: string) =>
  invoke<number>("create_folder", { name });

/** Storage folders (F19) + count of each's recordings. */
export const listFolders = () => invoke<Folder[]>("list_folders");

/** Deletes a folder (F19); its results go back to « Sans dossier ». */
export const deleteFolder = (id: number) => invoke<null>("delete_folder", { id });

/** Filing (F19): `folderId = null` = « Sans dossier ». */
export const moveRecord = (id: number, folderId: number | null) =>
  invoke<null>("move_record", {
    id,
    folderId: folderId === null ? null : folderId,
  });

/** Group filing (F19): all the summaries of one transcription
 *  (one file) into a folder, or « Sans dossier » — atomic on the
 *  Rust side. */
export const moveFileToFolder = (file: string, folderId: number | null) =>
  invoke<number>("move_file_to_folder", {
    file,
    folder: folderId === null ? null : folderId,
  });

/** Recordings filed in a folder (F19) — `null` = « Sans dossier ». */
export const listHistoryFolder = (folderId: number | null, limit = 50) =>
  invoke<HistoryRecord[]>("list_history_folder", {
    folder: folderId === null ? null : folderId,
    limit,
  });

/** Available compute devices (F10) — CPU + detected GPU/iGPU. */
export const listDevices = () => invoke<DeviceInfo[]>("list_devices");

export const getConfig = () => invoke<AppConfig>("get_config");

export const setConfig = (config: AppConfig) =>
  invoke<null>("set_config", { config });

export const listContexts = () =>
  invoke<PromptContext[]>("list_contexts");

/** Rebuilds the displayed result from a recording (F7).
 *  Used by the history (F7) and the F16 redirect. */
export function toOutput(r: HistoryRecord): PipelineOutput {
  let transcription: Transcription;
  if (r.transcriptionJson) {
    try {
      transcription = JSON.parse(r.transcriptionJson) as Transcription;
    } catch {
      // Unreadable JSON: fallback on the text only, no segments.
      transcription = { text: r.transcription, segments: [], language: "" };
    }
  } else {
    // Row written before the migration: text only, no segments.
    transcription = { text: r.transcription, segments: [], language: "" };
  }
  return {
    transcription,
    summaryMarkdown: r.summaryMarkdown,
    summaryError: null,
    asrModel: r.asrModel,
    llmModel: r.llmModel,
    device: r.device,
    deviceNote: null,
    file: r.file,
    durationSecs: r.durationSecs,
    sectionStart: r.sectionStart,
    sectionEnd: r.sectionEnd,
    diarError: null,
  };
}

export const saveContext = (
  id: number | null,
  name: string,
  instructions: string,
) =>
  invoke<number>("save_context", {
    id: id === null ? null : id,
    name,
    instructions,
  });

export const deleteContext = (id: number) =>
  invoke<null>("delete_context", { id });

export const setContextFavorite = (id: number, favorite: boolean) =>
  invoke<null>("set_context_favorite", { id, favorite });

/** F8: writes an export to a chosen path (native save dialog)
 *  — the content (txt / md / srt / json) is built on the frontend,
 *  which holds the data of the result displayed. */
export const saveExport = (path: string, content: string) =>
  invoke<null>("save_export", { path, content });
