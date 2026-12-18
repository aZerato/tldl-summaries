import { useEffect, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { listen } from "@tauri-apps/api/event";
import { open as openFileDialog } from "@tauri-apps/plugin-dialog";
import {
  convertFileSrc,
  historyForFile,
  listContexts,
  probeMedia,
  reSummarize,
  runPipeline,
  saveContext,
  toOutput,
} from "../api/tauri";
import Progress from "../components/Progress";
import { isDefaultContext, useT, type T } from "../i18n";
import type {
  AppConfig,
  HistoryRecord,
  MediaInfo,
  PipelineOutput,
  Progress as ProgressEvent,
  PromptContext,
} from "../types";

interface Props {
  config: AppConfig | null;
  /** F15/F16: the result + the recorded recording (re-summary and
   *  per-context summaries from the result); `null` if the refetch
   *  failed. */
  onDone: (result: PipelineOutput, rec: HistoryRecord | null) => void;
  onGoContexts: () => void;
  /** F16: redirect to an existing result of the chosen file. */
  onOpenExisting: (rec: HistoryRecord) => void;
}

export default function ImportPage({
  config,
  onDone,
  onGoContexts,
  onOpenExisting,
}: Props) {
  const t = useT();
  const formatDuration = makeFormatDuration(t);
  const [path, setPath] = useState<string | null>(null);
  const [info, setInfo] = useState<MediaInfo | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [progress, setProgress] = useState<ProgressEvent | null>(null);
  const [dragging, setDragging] = useState(false);
  // F15: prompt context (null = default « rencontre » context).
  const [contexts, setContexts] = useState<PromptContext[]>([]);
  const [contextId, setContextId] = useState<number | null>(null);
  const [creating, setCreating] = useState(false);
  const [newName, setNewName] = useState("");
  const [newInstructions, setNewInstructions] = useState("");
  const [creatingBusy, setCreatingBusy] = useState(false);
  // F16: existing results of the chosen file (null = none/unknown).
  const [existing, setExisting] = useState<HistoryRecord[] | null>(null);
  // F16: the user chose to force a new analysis.
  const [forced, setForced] = useState(false);
  // F14: start/end cut (sliders) — `null` = default position
  // (full file). The section applies to the **processing** (ASR + LLM see
  // only the section), not only the display.
  const [secStart, setSecStart] = useState<number | null>(null);
  const [secEnd, setSecEnd] = useState<number | null>(null);
  // F9: number of speakers requested at transcription time
  // (0 = auto). Only meaningful if the separation is enabled in
  // Settings — otherwise the option does not appear in the form.
  const [diarSpeakers, setDiarSpeakers] = useState(0);

  async function loadContexts() {
    try {
      const c = await listContexts();
      setContexts(c);
      // A gone (deleted) favorite must not remain selected.
      setContextId((id) => (id === null || c.some((x) => x.id === id) ? id : null));
    } catch (e) {
      setError(String(e));
    }
  }

  useEffect(() => {
    loadContexts().catch(() => undefined);
  }, []);

  useEffect(() => {
    if (!isTauri) return;
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    listen<ProgressEvent>("pipeline-progress", (event) =>
      setProgress(event.payload),
    ).then((u) => {
      if (!cancelled) unlisten = u;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  // Tauri 2: the file drop is intercepted by the native layer — the
  // DOM events (dragover/drop) do NOT fire in the webview, and the
  // sandboxed `File`s do not expose `.path`. So `onDragDropEvent` is
  // listened to, which provides the absolute paths of the dropped files.
  useEffect(() => {
    if (!isTauri) return;
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    getCurrentWebview()
      .onDragDropEvent((event) => {
        const t = event.payload.type;
        if (t === "drop") {
          const p = event.payload.paths[0];
          if (p) pickPath(p);
        } else if (t === "enter" || t === "over") {
          setDragging(true);
        } else {
          // "leave": drag cancelled or out of the window.
          setDragging(false);
        }
      })
      .then((u) => {
        if (!cancelled) unlisten = u;
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  async function pickPath(p: string) {
    setPath(p);
    setInfo(null);
    setError(null);
    // F16: the "forced" state only holds for the last file chosen.
    setExisting(null);
    setForced(false);
    // F14: the cut restarts on the full file for each new file.
    setSecStart(null);
    setSecEnd(null);
    // F1: extension validation at import — an unsupported format gives
    // a clear message (no crash, no ffprobe on a non-media that would
    // fail without a readable message).
    if (!isSupportedExt(p)) {
      const e = extOf(p);
      setError(
        t("import.errorUnsupported", {
          ext: e ? ` (${e})` : "",
          list: SUPPORTED_EXT.join(", "),
        }),
      );
      return;
    }
    try {
      const i = await probeMedia(p);
      setInfo(i);
      const prev = await historyForFile(p);
      setExisting(prev.length > 0 ? prev : null);
    } catch (e) {
      setError(String(e));
    }
  }

  async function choose() {
    const p = await openFileDialog({
      multiple: false,
      directory: false,
      filters: [
        {
          name: t("import.filterAudio"),
          extensions: ["wav", "mp3", "m4a", "flac", "ogg", "opus"],
        },
        {
          name: t("import.filterVideo"),
          extensions: ["mp4", "mov", "mkv", "webm", "avi"],
        },
      ],
    });
    if (typeof p === "string") {
      pickPath(p);
    }
  }

  // F15: quick creation of a context from the import.
  async function createAndUse() {
    if (!newName.trim() || creatingBusy) return;
    setCreatingBusy(true);
    try {
      const id = await saveContext(null, newName.trim(), newInstructions.trim());
      setCreating(false);
      setNewName("");
      setNewInstructions("");
      await loadContexts();
      setContextId(id);
    } catch (e) {
      setError(String(e));
    } finally {
      setCreatingBusy(false);
    }
  }

  async function run() {
    if (!path || !config) return;
    setBusy(true);
    setError(null);
    try {
      const r = await runPipeline(
        path,
        config.asrModel,
        config.llmModel,
        config.language,
        contextId,
        // F14: chosen section (sliders); `null` = full file.
        secStart,
        secEnd,
        // F9: number of speakers chosen in the form (0 = auto).
        diarSpeakers,
      );
      // F15/F16: the pipeline has just recorded a new recording —
      // it is the most recent for the file (sorted history, most recent
      // first). `null` if the refetch fails: re-summary stays possible
      // via the history.
      let rec: HistoryRecord | null = null;
      try {
        const fresh = await historyForFile(path);
        rec = fresh.length > 0 ? fresh[0] : null;
      } catch {
        rec = null;
      }
      onDone(r, rec);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
      setProgress(null);
    }
  }

  // F15/F16: re-summary **without re-transcribing** — the stored
  // transcription is reused, only the LLM step is relaunched (with the
  // chosen context).
  async function resume() {
    if (!existing || existing.length === 0 || busy) return;
    setBusy(true);
    setError(null);
    setProgress(null);
    try {
      const rec = await reSummarize(existing[0].id, contextId);
      const fresh = await historyForFile(path ?? "");
      setExisting(fresh.length > 0 ? fresh : null);
      onDone(toOutput(rec), rec);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
      setProgress(null);
    }
  }

  const selectedContext =
    contextId === null ? null : contexts.find((c) => c.id === contextId) ?? null;

  return (
    <div className="page">
      <div className={dragging ? "drop over" : "drop"}>
        <p className="drop-title">{t("import.dropTitle")}</p>
        <p className="muted">{t("import.dropFormats")}</p>
        <div className="row" style={{ justifyContent: "center" }}>
          <button className="btn" onClick={choose}>
            {t("import.choose")}
          </button>
        </div>
      </div>

      {path && (
        <div className="file-card">
          <div className="file-name" title={path}>
            {path.split(/[\\/]/).pop()}
          </div>
          <div className="muted">
            {info
              ? `${info.format} · ${formatDuration(
                  info.durationSecs,
                )}${info.hasVideo ? ` · ${t("import.videoNote")}` : ""}`
              : isSupportedExt(path)
                ? t("import.reading")
                : t("import.unsupported")}
          </div>
        </div>
      )}

      {/* F14: preview of the source media (asset protocol, cf. F13) +
          start/end cut by sliders — the cut applies to the **processing**
          (ASR + LLM see only the section); default = full file. */}
      {info !== null && path !== null && (
        <div className="file-card section-card">
          <div className="file-name">{t("import.preview")}</div>
          <audio className="player" controls src={convertFileSrc(path)} />
          <div className="row">
            <label className="field" style={{ flex: 1, margin: 0 }}>
              {t("import.start")}
              <input
                type="range"
                min={0}
                max={info.durationSecs}
                step={0.1}
                value={secStart ?? 0}
                onChange={(e) => {
                  const v = Number(e.target.value);
                  // Do not exceed the current end (clamped, no inversion).
                  setSecStart(Math.min(v, secEnd ?? info.durationSecs));
                }}
              />
            </label>
            <label className="field" style={{ flex: 1, margin: 0 }}>
              {t("import.end")}
              <input
                type="range"
                min={0}
                max={info.durationSecs}
                step={0.1}
                value={secEnd ?? info.durationSecs}
                onChange={(e) => {
                  const v = Number(e.target.value);
                  // Do not come back under the current start.
                  setSecEnd(Math.max(v, secStart ?? 0));
                }}
              />
            </label>
          </div>
          <div className="row">
            <span className="muted">
              {t("import.section", {
                a: fmtTime(secStart ?? 0),
                b: fmtTime(secEnd ?? info.durationSecs),
                d: Math.max(
                  0,
                  (secEnd ?? info.durationSecs) - (secStart ?? 0),
                ).toFixed(1),
              })}
            </span>
            <button
              className="btn"
              disabled={secStart === null && secEnd === null}
              onClick={() => {
                setSecStart(null);
                setSecEnd(null);
              }}
            >
              {t("import.wholeFile")}
            </button>
          </div>
        </div>
      )}

      {/* F16: file already analyzed — warn, force or redirect. */}
      {existing !== null && existing.length > 0 && (
        <div className="file-card">
          <div className="file-name">
            {t("import.existingTitle")}
            {existing.length > 1
              ? ` ${t("import.existingResults", { n: existing.length })}`
              : ""}
          </div>
          <div className="muted">
            {t("import.existingLatest")}{" "}
            {new Date(existing[0].created * 1000).toLocaleString()} · ASR{" "}
            {existing[0].asrModel} · LLM {existing[0].llmModel}
            {isDefaultContext(existing[0].contextName)
              ? ` · ${t("common.defaultContext")}`
              : ` · ${existing[0].contextName}`}
          </div>
          {forced ? (
            <div className="muted">{t("import.forced")}</div>
          ) : (
            <>
              <div className="row" style={{ flexWrap: "wrap" }}>
                <button
                  className="btn primary"
                  disabled={busy}
                  onClick={resume}
                >
                  {busy
                    ? t("import.running")
                    : t("import.resumeNoAsr")}
                </button>
                <button
                  className="btn"
                  onClick={() => onOpenExisting(existing[0])}
                >
                  {t("import.openExisting")}
                </button>
                <button className="btn" onClick={() => setForced(true)}>
                  {t("import.force")}
                </button>
              </div>
              <div className="muted" style={{ marginTop: 8 }}>
                {t("import.existingNote")}
              </div>
            </>
          )}
        </div>
      )}

      {progress && <Progress progress={progress} />}

      {/* F15: choice of the prompt context before the synthesis. */}
      <div className="file-card">
        {/* The button is aligned to the bottom of the row (level with
            the selector, not the label above). */}
        <div className="row" style={{ marginTop: 0, alignItems: "flex-end" }}>
          <label className="field" style={{ margin: 0, flex: 1 }}>
            {t("import.contextLabel")}
            <select
              value={contextId === null ? -1 : contextId}
              onChange={(e) => {
                const v = Number(e.target.value);
                setContextId(v < 0 ? null : v);
              }}
            >
              <option value={-1}>{t("import.contextDefault")}</option>
              {contexts.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.isFavorite ? "★ " : ""}
                  {c.name}
                </option>
              ))}
            </select>
          </label>
          <button className="btn" onClick={() => setCreating(!creating)}>
            {creating ? t("import.contextClose") : t("import.contextCreate")}
          </button>
        </div>
        {creating && (
          <div className="row">
            <label className="field" style={{ margin: 0 }}>
              {t("import.name")}
              <input
                type="text"
                value={newName}
                onChange={(e) => setNewName(e.target.value)}
                placeholder={t("import.namePh")}
              />
            </label>
            <label className="field" style={{ margin: 0, flex: 1 }}>
              {t("import.instructions")}
              <textarea
                rows={3}
                value={newInstructions}
                onChange={(e) => setNewInstructions(e.target.value)}
                placeholder={t("import.instructionsPh")}
              />
            </label>
          </div>
        )}
        {creating && (
          <div className="row">
            <button
              className="btn primary"
              disabled={!newName.trim() || creatingBusy}
              onClick={createAndUse}
            >
              {t("import.contextCreateAndUse")}
            </button>
            <button className="btn" onClick={onGoContexts}>
              {t("import.contextManage")}
            </button>
          </div>
        )}
        {!creating && (
          <div className="muted">
            {selectedContext
              ? t("import.contextSelected", {
                  name: selectedContext.name,
                  desc:
                    selectedContext.instructions ||
                    t("common.defaultContext"),
                })
              : t("import.contextNone")}
            {"  "}
            <button className="link" onClick={onGoContexts}>
              {t("import.contextManage")}
            </button>
            <div>{t("import.contextNote")}</div>
          </div>
        )}
      </div>

      <div className="row">
        {/* F9: "Speakers" option (auto / N) at transcription time —
         *  displayed only if the separation is enabled in Settings. */}
        {config?.diarize && (
          <label className="field" style={{ margin: 0 }}>
            {t("import.speakers")}
            <select
              value={diarSpeakers}
              onChange={(e) => setDiarSpeakers(Number(e.target.value))}
            >
              <option value={0}>{t("import.speakersAuto")}</option>
              <option value={1}>1</option>
              <option value={2}>2</option>
              <option value={3}>3</option>
              <option value={4}>4</option>
            </select>
          </label>
        )}
        <button
          className="btn primary"
          disabled={
            !path ||
            !isSupportedExt(path) ||
            busy ||
            info?.hasAudio === false ||
            // F16: a result exists — decide first (re-summarize without
            // re-transcribing / redirect / force); the full synthesis
            // (with re-transcription) starts only once forced.
            (existing !== null && existing.length > 0 && !forced)
          }
          onClick={run}
        >
          {busy ? t("import.runningRun") : t("import.run")}
        </button>
      </div>

      {error && <div className="error">{error}</div>}
      <p className="muted hint">{t("import.hint")}</p>
    </div>
  );
}

// F1: the 11 accepted extensions (audio + video) — mirror of the
// selector filters and of the "11 accepted extensions" criterion.
const SUPPORTED_EXT = [
  "wav",
  "mp3",
  "m4a",
  "flac",
  "ogg",
  "opus",
  "mp4",
  "mov",
  "mkv",
  "webm",
  "avi",
];
function extOf(p: string): string {
  const m = p.toLowerCase().match(/\.([a-z0-9]+)$/);
  return m ? m[1] : "";
}
function isSupportedExt(p: string): boolean {
  const e = extOf(p);
  return e !== "" && SUPPORTED_EXT.includes(e);
}

// Duration « X min Y s » / « Y s » — translated (F20); `t` = the function
// of the current page.
function makeFormatDuration(t: T) {
  return (secs: number): string => {
    const m = Math.floor(secs / 60);
    const s = Math.round(secs % 60);
    return m > 0
      ? t("common.minSecs", { m, s: s.toString().padStart(2, "0") })
      : t("common.secs", { s });
  };
}

function fmtTime(secs: number): string {
  const m = Math.floor(secs / 60);
  const s = Math.floor(secs % 60);
  return `${m}:${s.toString().padStart(2, "0")}`;
}
