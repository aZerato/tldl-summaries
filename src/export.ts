// F8 — Export: the contents of the export files (txt / md / srt / json)
// are built here, on the frontend — which holds the data of the result
// displayed (transcription, segments, speakers, summary, models).
// The write is delegated to the `save_export` command (Rust), after
// picking the destination in the native save dialog (tauri-plugin-dialog).
import type { Segment, Transcription } from "./types";

/** `m:ss` clock — same display as the rest of the app. */
export function fmtClock(secs: number): string {
  const m = Math.floor(secs / 60);
  const s = Math.floor(secs % 60);
  return `${m}:${s.toString().padStart(2, "0")}`;
}

/** SRT timestamp `HH:MM:SS,mmm`. */
function srtTime(secs: number): string {
  const ms = Math.round(Math.max(0, secs) * 1000);
  const h = Math.floor(ms / 3_600_000);
  const m = Math.floor((ms % 3_600_000) / 60_000);
  const s = Math.floor((ms % 60_000) / 1000);
  const mm = ms % 1000;
  const p = (n: number, w: number) => n.toString().padStart(w, "0");
  return `${p(h, 2)}:${p(m, 2)}:${p(s, 2)},${p(mm, 3)}`;
}

/** Transcription — **txt**: the full text (same content as the
 *  "Copy" button of the result page). */
export function transcriptionTxt(text: string): string {
  return text;
}

/** Transcription — **md**: one line per segment — speaker (if
 *  diarization) + clock + text. No segments (row prior to the
 *  migration): fallback on the full text. */
export function transcriptionMd(segments: Segment[], text: string): string {
  if (segments.length === 0) return text;
  return segments
    .map((s) => {
      const who = s.speaker ? `**${s.speaker}** · ` : "";
      return `${who}${fmtClock(s.start)} — ${s.text}`;
    })
    .join("\n");
}

/** Transcription — **srt**: index, `HH:MM:SS,mmm --> …`, text —
 *  the speaker (if diarization) is in the line
 *  (« Intervenante 1: … »); CRLF between cues (SRT convention). */
export function transcriptionSrt(segments: Segment[]): string {
  return (
    segments
      .map((s, i) => {
        const who = s.speaker ? `${s.speaker}: ` : "";
        return `${i + 1}\n${srtTime(s.start)} --> ${srtTime(s.end)}\n${who}${s.text}`;
      })
      .join("\r\n\r\n") + "\r\n\r\n"
  );
}

/** Summary — **txt**: the summary's Markdown without its markers
 *  (headings, bold, italic, strikethrough) — same content, no markup. */
export function summaryTxt(markdown: string): string {
  return markdown
    .split("\n")
    .map((line) =>
      line
        .replace(/^\s*#{1,6}\s+/, "")
        .replace(/\*\*([^*]+)\*\*/g, "$1")
        .replace(/(^|[^*])\*([^*]+)\*/g, "$1$2")
        .replace(/__([^_]+)__/g, "$1")
        .replace(/(^|[^_])_([^_]+)_/g, "$1$2")
        .replace(/~~([^~]+)~~/g, "$1"),
    )
    .join("\n");
}

/** Inputs of the **full JSON package** — traceability: models,
 *  app version, dates (recording + export). */
export interface PackageInput {
  file: string;
  durationSecs: number;
  sectionStart: number;
  sectionEnd: number;
  /** Full transcription (text + segments + language) — same shape as
   *  the recorded `transcription_json`. */
  transcription: Transcription;
  /** Markdown of the summary ("" if unavailable). */
  summary: string;
  summaryError: string | null;
  /** Name of the prompt context ("" = default context). */
  context: string;
  asrModel: string;
  llmModel: string;
  device: string;
  deviceNote: string | null;
  diarError: string | null;
  appVersion: string;
  /** Unix timestamp (seconds) of the recording; `null` if there is
   *  no underlying recording (in-memory result). */
  created: number | null;
}

/** The full package (object) — `JSON.stringify` by the caller. */
export function buildPackage(input: PackageInput): Record<string, unknown> {
  const pkg: Record<string, unknown> = {
    format: "tldl-export",
    version: 1,
    file: input.file,
    durationSecs: input.durationSecs,
    sectionStart: input.sectionStart,
    sectionEnd: input.sectionEnd,
    transcription: input.transcription,
    summary: input.summary,
    context: input.context,
    models: { asr: input.asrModel, llm: input.llmModel },
    device: input.device,
    app: { version: input.appVersion },
    created: input.created,
    exportedAt: new Date().toISOString(),
  };
  if (input.summaryError) pkg.summaryError = input.summaryError;
  if (input.deviceNote) pkg.deviceNote = input.deviceNote;
  if (input.diarError) pkg.diarError = input.diarError;
  return pkg;
}

/** The full package, serialized (indentation 2 + final newline). */
export function packageJson(input: PackageInput): string {
  return JSON.stringify(buildPackage(input), null, 2) + "\n";
}
