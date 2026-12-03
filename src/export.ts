// F8 — Export : les contenus des fichiers d'export (txt / md / srt / json)
// sont construits ici, côté frontend — qui détient les données du résultat
// affiché (transcription, segments, intervenantes, résumé, modèles).
// L'écriture est déléguée à la commande `save_export` (Rust), après choix
// de la destination au dialog d'enregistrement natif (tauri-plugin-dialog).
import type { Segment, Transcription } from "./types";

/** Horloge `m:ss` — même affichage que le reste de l'app. */
export function fmtClock(secs: number): string {
  const m = Math.floor(secs / 60);
  const s = Math.floor(secs % 60);
  return `${m}:${s.toString().padStart(2, "0")}`;
}

/** Horodatage SRT `HH:MM:SS,mmm`. */
function srtTime(secs: number): string {
  const ms = Math.round(Math.max(0, secs) * 1000);
  const h = Math.floor(ms / 3_600_000);
  const m = Math.floor((ms % 3_600_000) / 60_000);
  const s = Math.floor((ms % 60_000) / 1000);
  const mm = ms % 1000;
  const p = (n: number, w: number) => n.toString().padStart(w, "0");
  return `${p(h, 2)}:${p(m, 2)}:${p(s, 2)},${p(mm, 3)}`;
}

/** Transcription — **txt** : le texte intégral (même contenu que le bouton
 *  « Copier » de la page résultat). */
export function transcriptionTxt(text: string): string {
  return text;
}

/** Transcription — **md** : une ligne par segment — intervenante (si
 *  diarisation) + horloge + texte. Sans segments (ligne antérieure à la
 *  migration) : repli sur le texte intégral. */
export function transcriptionMd(segments: Segment[], text: string): string {
  if (segments.length === 0) return text;
  return segments
    .map((s) => {
      const who = s.speaker ? `**${s.speaker}** · ` : "";
      return `${who}${fmtClock(s.start)} — ${s.text}`;
    })
    .join("\n");
}

/** Transcription — **srt** : index, `HH:MM:SS,mmm --> …`, texte —
 *  l'intervenante (si diarisation) figure dans la réplique
 *  (« Intervenante 1: … ») ; CRLF entre les cues (convention SRT). */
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

/** Résumé — **txt** : le Markdown du résumé sans ses marqueurs
 *  (titres, gras, italique, barré) — même contenu, sans balisage. */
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

/** Entrées du **package JSON complet** — traçabilité : modèles, version
 *  de l'app, dates (enregistrement + export). */
export interface PackageInput {
  file: string;
  durationSecs: number;
  sectionStart: number;
  sectionEnd: number;
  /** Transcription complète (texte + segments + langue) — même forme que
   *  le `transcription_json` consigné. */
  transcription: Transcription;
  /** Markdown du résumé ("" si indisponible). */
  summary: string;
  summaryError: string | null;
  /** Nom du contexte de prompt ("" = contexte par défaut). */
  context: string;
  asrModel: string;
  llmModel: string;
  device: string;
  deviceNote: string | null;
  diarError: string | null;
  appVersion: string;
  /** Horodatage Unix (secondes) de l'enregistrement ; `null` s'il n'y a
   *  pas d'enregistrement sous-jacent (résultat en mémoire). */
  created: number | null;
}

/** Le package complet (objet) — `JSON.stringify` à l'appelant. */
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

/** Le package complet, sérialisé (indentation 2 + newline final). */
export function packageJson(input: PackageInput): string {
  return JSON.stringify(buildPackage(input), null, 2) + "\n";
}
