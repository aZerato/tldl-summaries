import { useEffect, useRef, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import ConfirmDialog from "../components/ConfirmDialog";
import Progress from "../components/Progress";
import SegmentList from "../components/SegmentList";
import { isDefaultContext, useT } from "../i18n";
import {
  convertFileSrc,
  deleteHistory,
  getHistory,
  historyForFile,
  listContexts,
  listFolders,
  moveRecord,
  reSummarize,
  saveExport,
  toOutput,
} from "../api/tauri";
import {
  packageJson,
  summaryTxt,
  transcriptionMd,
  transcriptionSrt,
  transcriptionTxt,
} from "../export";
import type {
  Folder,
  HistoryRecord,
  PipelineOutput,
  PromptContext,
  Progress as ProgressEvent,
  ResultMeta,
} from "../types";

interface Props {
  result: PipelineOutput;
  /** F15/F16: id of the opened recording — `null` = no re-summary
   *  possible from this view. */
  recordId: number | null;
  /** F15/F16: context + date of the displayed recording. */
  resultMeta: ResultMeta | null;
  /** F15/F16: the displayed result is replaced by the given recording
   *  (re-summary finished or choice of an existing summary); `rec`
   *  `null` = in-memory result with no recorded recording
   *  (re-summary impossible). */
  onShown: (updated: PipelineOutput, rec: HistoryRecord | null) => void;
}

function fmtDate(epoch: number): string {
  return new Date(epoch * 1000).toLocaleString();
}

function fmtTime(secs: number): string {
  const m = Math.floor(secs / 60);
  const s = Math.floor(secs % 60);
  return `${m}:${s.toString().padStart(2, "0")}`;
}

export default function ResultPage({
  result,
  recordId,
  resultMeta,
  onShown,
}: Props) {
  const t = useT();
  // No summary? Open the transcription directly.
  const [tab, setTab] = useState<"resume" | "transcription">(
    result.summaryMarkdown ? "resume" : "transcription"
  );
  const [copied, setCopied] = useState(false);

  // F8: export — the format is chosen per tab (transcription /
  // summary); destination = native save dialog, write =
  // `save_export` command. The app version traces the full JSON
  // package.
  const [exportFormat, setExportFormat] = useState("");
  const [exported, setExported] = useState(false);
  const [exportError, setExportError] = useState<string | null>(null);
  const [appVersion, setAppVersion] = useState("");

  // F13: player of the source media (Tauri asset protocol), synchronized
  // to the segments — click on a segment = jump + resume at that segment.
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const [currentTime, setCurrentTime] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [mediaMissing, setMediaMissing] = useState(false);

  // F15/F16: re-summary with another context from the result — LLM
  // only, the stored transcription is reused (never re-transcribed).
  const [contexts, setContexts] = useState<PromptContext[]>([]);
  const [contextId, setContextId] = useState<number | null>(null);
  const [resuming, setResuming] = useState(false);
  const [resumError, setResumError] = useState<string | null>(null);
  // F15/F16: re-summary progress bar — `re_summarize` emits
  // `pipeline-progress` (steps `llm` → `done`), same contract as the
  // full pipeline of the import.
  const [progress, setProgress] = useState<ProgressEvent | null>(null);

  // F15/F16: per-context summaries — all the summaries of the file are
  // kept (each re-summary records a new one, context + date
  // traced); click on a row = open that summary without recompute.
  const [summaries, setSummaries] = useState<HistoryRecord[] | null>(null);
  const [opening, setOpening] = useState<number | null>(null);

  // F19: storage folders — the selector here is the alternative to
  // the drag & drop of the History page.
  const [folders, setFolders] = useState<Folder[]>([]);
  // Deletion of a summary variant: `toDelete` set = dialog
  // open (no native `confirm` — not reliable under the Tauri 2 webview).
  const [toDelete, setToDelete] = useState<HistoryRecord | null>(null);

  useEffect(() => {
    let cancelled = false;
    listContexts()
      .then((c) => {
        if (cancelled) return;
        setContexts(c);
        // A gone (deleted) context must not remain selected.
        setContextId((id) =>
          id === null || c.some((x) => x.id === id) ? id : null,
        );
      })
      .catch((e) => {
        if (!cancelled) setResumError(String(e));
      });
    return () => {
      cancelled = true;
    };
  }, []);

  // The list refreshes when the displayed recording changes
  // (re-summary, opening of another summary of the same file).
  useEffect(() => {
    let cancelled = false;
    historyForFile(result.file)
      .then((rows) => {
        if (!cancelled) setSummaries(rows);
      })
      .catch((e) => {
        if (!cancelled) setResumError(String(e));
      });
    return () => {
      cancelled = true;
    };
  }, [result.file, recordId]);

  // F19: folder catalog (once).
  useEffect(() => {
    let cancelled = false;
    listFolders()
      .then((fs) => {
        if (!cancelled) setFolders(fs);
      })
      .catch(() => {
        if (!cancelled) setFolders([]);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  // F8: app version — traceability of the full JSON package.
  useEffect(() => {
    if (!isTauri) return;
    let cancelled = false;
    getVersion()
      .then((v) => {
        if (!cancelled) setAppVersion(v);
      })
      .catch(() => {
        if (!cancelled) setAppVersion("");
      });
    return () => {
      cancelled = true;
    };
  }, []);

  // F8: the export options depend on the tab — on a switch,
  // the chosen value no longer exists: reset.
  useEffect(() => {
    setExportFormat("");
  }, [tab]);

  // F15/F16: the `re_summarize` command emits `pipeline-progress`
  // (steps `llm` → `done`) — same contract as the full pipeline of
  // the import; it is displayed here under the re-summary bar.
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

  const segments = result.transcription.segments;
  const activeIndex = playing
    ? segments.findIndex((s) => s.start <= currentTime && currentTime < s.end)
    : -1;

  function seekTo(t: number) {
    const a = audioRef.current;
    if (!a) return;
    a.currentTime = t;
    void a.play().catch(() => undefined);
  }

  async function copy() {
    const text =
      tab === "resume"
        ? result.summaryMarkdown
        : result.transcription.text;
    try {
      await navigator.clipboard.writeText(text);
      setCopied(true);
      setTimeout(() => setCopied(false), 1500);
    } catch {
      // clipboard unavailable
    }
  }

  // F8: export — the content is built here (the data is already
  // in the displayed result), written to the destination chosen in the
  // native save dialog by the `save_export` command.
  const sourceStem =
    (result.file.split(/[\\/]/).pop() ?? "export").replace(/\.[a-z0-9]+$/i, "") ||
    "export";

  function exportContent(fmt: string): string | null {
    const tr = result.transcription;
    switch (fmt) {
      case "tr-txt":
        return transcriptionTxt(tr.text);
      case "tr-md":
        return transcriptionMd(tr.segments, tr.text);
      case "tr-srt":
        // Row without segments (pre-migration): unavailable, no
        // silent fallback — txt/md/json remain available.
        return tr.segments.length > 0 ? transcriptionSrt(tr.segments) : null;
      case "su-md":
        return result.summaryMarkdown;
      case "su-txt":
        return summaryTxt(result.summaryMarkdown);
      case "pkg":
        return packageJson({
          file: result.file,
          durationSecs: result.durationSecs,
          sectionStart: result.sectionStart,
          sectionEnd: result.sectionEnd,
          transcription: tr,
          summary: result.summaryMarkdown,
          summaryError: result.summaryError,
          context:
            resultMeta && !isDefaultContext(resultMeta.contextName)
              ? resultMeta.contextName
              : "",
          asrModel: result.asrModel,
          llmModel: result.llmModel,
          device: result.device,
          deviceNote: result.deviceNote,
          diarError: result.diarError,
          appVersion,
          created: resultMeta?.created ?? null,
        });
      default:
        return null;
    }
  }

  const exportOptions: { value: string; label: string; disabled?: boolean }[] =
    tab === "transcription"
      ? [
          { value: "tr-txt", label: t("result.exportTrTxt") },
          { value: "tr-md", label: t("result.exportTrMd") },
          {
            value: "tr-srt",
            label: `${t("result.exportTrSrt")}${
              segments.length === 0 ? t("result.exportUnavailable") : ""
            }`,
            disabled: segments.length === 0,
          },
        ]
      : [
          { value: "su-md", label: t("result.exportSuMd") },
          { value: "su-txt", label: t("result.exportSuTxt") },
        ];
  exportOptions.push({ value: "pkg", label: t("result.exportPkg") });

  const EXPORT_EXT: Record<string, string> = {
    "tr-txt": ".txt",
    "tr-md": ".md",
    "tr-srt": ".srt",
    "su-md": ".md",
    "su-txt": ".txt",
    pkg: ".tldl.json",
  };

  async function doExport(fmt: string) {
    setExportError(null);
    const content = exportContent(fmt);
    if (content === null) {
      setExportError(t("result.exportSrtErr"));
      setExportFormat("");
      return;
    }
    const ext = EXPORT_EXT[fmt] ?? ".txt";
    // Suggested destination: same folder as the source file, stem of
    // the name + the extension of the chosen format.
    const sep = result.file.includes("\\") ? "\\" : "/";
    const dir = result.file
      .split(/[\\/]/)
      .slice(0, -1)
      .join(sep);
    const p = await saveDialog({
      defaultPath: dir
        ? `${dir}${sep}${sourceStem}${ext}`
        : `${sourceStem}${ext}`,
      filters: [{ name: "Export", extensions: [ext.slice(1)] }],
    });
    if (typeof p !== "string") return; // dialog cancelled
    try {
      await saveExport(p, content);
      setExported(true);
      setTimeout(() => setExported(false), 1500);
    } catch (e) {
      setExportError(String(e));
    }
    setExportFormat("");
  }

  // F15/F16: re-summary — only the LLM step is relaunched
  // (chosen context), on the stored transcription; a new recording is
  // recorded (the old one remains intact in the history).
  async function resume() {
    if (recordId === null || resuming) return;
    setResuming(true);
    setResumError(null);
    setProgress(null);
    try {
      const rec = await reSummarize(recordId, contextId);
      onShown(toOutput(rec), rec);
    } catch (e) {
      setResumError(String(e));
    } finally {
      setResuming(false);
      setProgress(null);
    }
  }

  // Opening of an existing summary of the same file — no recompute.
  async function openSummary(rec: HistoryRecord) {
    if (rec.id === recordId || opening !== null) return;
    setOpening(rec.id);
    getHistory(rec.id)
      .then((r) => onShown(toOutput(r), r))
      .catch((e) => setResumError(String(e)))
      .finally(() => setOpening(null));
  }

  // F15/F16: deletion of a summary variant of this file
  // (in-app confirmation, like the F7 history). If the deleted
  // recording is the one displayed: open the most recent remaining —
  // or keep the in-memory result if none remain (re-summary
  // disabled: no underlying recording).
  function removeSummary(rec: HistoryRecord) {
    if (resuming || opening !== null) return;
    setToDelete(rec);
  }

  async function doDeleteSummary() {
    const rec = toDelete;
    if (!rec) return;
    try {
      await deleteHistory(rec.id);
      const rows = await historyForFile(result.file);
      setSummaries(rows);
      if (rec.id === recordId) {
        if (rows.length > 0) {
          // `history_for_file`: most recent first (id DESC).
          onShown(toOutput(rows[0]), rows[0]);
        } else {
          onShown(result, null);
        }
      }
    } catch (e) {
      setResumError(String(e));
    }
  }

  // F19: filing of this result into a folder (or « Sans dossier »).
  async function fileRecord(fid: number | null) {
    if (recordId === null) return;
    try {
      await moveRecord(recordId, fid);
      const rows = await historyForFile(result.file);
      setSummaries(rows);
    } catch (e) {
      setResumError(String(e));
    }
  }

  // F19: current filing of the displayed recording.
  const currentRec = summaries?.find((r) => r.id === recordId);

  return (
    <div className="page">
      <div className="row spread">
        <div className="tabs">
          <button
            className={tab === "resume" ? "tab active" : "tab"}
            onClick={() => setTab("resume")}
          >
            {t("result.tabSummary")}
          </button>
          <button
            className={tab === "transcription" ? "tab active" : "tab"}
            onClick={() => setTab("transcription")}
          >
            {t("result.tabTranscription")}
          </button>
        </div>
        {/* F8: export — per-tab selector + full JSON package;
            the native save dialog carries the destination. */}
        <div className="row" style={{ marginTop: 0 }}>
          <button className="btn" onClick={copy}>
            {copied ? t("common.copied") : t("common.copy")}
          </button>
          <select
            className="export-pick"
            aria-label={t("result.exportPick")}
            value={exportFormat}
            disabled={!isTauri}
            onChange={(e) => doExport(e.target.value)}
          >
            <option value="" disabled>
              {t("result.exportPick")}
            </option>
            {exportOptions.map((o) => (
              <option key={o.value} value={o.value} disabled={o.disabled}>
                {o.label}
              </option>
            ))}
          </select>
          {exported && <span className="muted">{t("common.saved")}</span>}
        </div>
      </div>
      {exportError && <div className="error">{exportError}</div>}

      {/* F13: source media. The intermediate WAV file has been deleted at
          the end of the pipeline — the original file is read, not the
          conversion. */}
      {mediaMissing ? (
        <p className="muted player-note">{t("result.playerMissing")}</p>
      ) : (
        <audio
          ref={audioRef}
          className="player"
          controls
          src={convertFileSrc(result.file)}
          onTimeUpdate={(e) => setCurrentTime(e.currentTarget.currentTime)}
          onPlay={() => setPlaying(true)}
          onPause={() => setPlaying(false)}
          onEnded={(e) =>
            setCurrentTime(e.currentTarget.duration || e.currentTarget.currentTime)
          }
          onError={() => setMediaMissing(true)}
        />
      )}

      {/* F15/F16: re-summary with another context — LLM only, the
          stored transcription is reused, no re-transcription. */}
      {recordId !== null && (
        <div className="resum">
          <span className="muted">
            {t("result.resumeIntro")}
            {resultMeta
              ? ` · ${t("result.resumeCurrentCtx")}${
                  isDefaultContext(resultMeta.contextName)
                    ? t("common.defaultContext")
                    : resultMeta.contextName
                }`
              : ""}
          </span>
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
          <button
            className="btn primary"
            disabled={resuming}
            onClick={resume}
          >
            {resuming
              ? t("result.resumeRunning")
              : t("result.resumeButton")}
          </button>
        </div>
      )}
      {resumError && <div className="error">{resumError}</div>}
      {progress && <Progress progress={progress} />}

      {/* F19: filing of the result — alternative to the drag & drop of
          the History page. */}
      {recordId !== null && summaries !== null && (
        <div className="row">
          <span className="muted">{t("result.filing")}</span>
          <select
            className="folder-pick"
            value={
              currentRec
                ? currentRec.folderId === null
                  ? ""
                  : String(currentRec.folderId)
                : ""
            }
            onChange={(e) => {
              const v = e.target.value;
              void fileRecord(v === "" ? null : Number(v));
            }}
          >
            <option value="">{t("common.noneFolder")}</option>
            {folders.map((f) => (
              <option key={f.id} value={f.id}>
                {f.name}
              </option>
            ))}
          </select>
        </div>
      )}

      {tab === "resume" ? (
        result.summaryMarkdown ? (
          <pre className="markdown">{result.summaryMarkdown}</pre>
        ) : (
          <p className="muted">
            {result.summaryError ?? t("result.summaryUnavailable")}
          </p>
        )
      ) : (
        <>
          {result.diarError && (
            <p className="muted" role="alert">
              {result.diarError}
            </p>
          )}
          <SegmentList
            segments={segments}
            onSeek={seekTo}
            activeIndex={activeIndex}
          />
        </>
      )}

      {/* F15/F16: per-context summaries — each re-summary of the same
          file is kept (context + timestamp traced). */}
      {summaries !== null && summaries.length > 0 && (
        <>
          <h3 className="summ-title">
            {t("result.summariesTitle", { n: summaries.length })}
          </h3>
          <div className="history-list">
            {summaries.map((r) => (
              <div
                key={r.id}
                className={
                  [
                    "history-row",
                    opening === r.id ? "opening" : "",
                    r.id === recordId ? "current" : "",
                  ]
                    .filter(Boolean)
                    .join(" ")
                }
                role="button"
                tabIndex={0}
                onClick={() => openSummary(r)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") openSummary(r);
                }}
              >
                <div className="row" style={{ marginTop: 0 }}>
                  <span className="history-file">
                    {isDefaultContext(r.contextName)
                      ? t("common.defaultContext")
                      : `« ${r.contextName} »`}
                  </span>
                  {r.id === recordId && (
                    <span className="badge">{t("result.badgeCurrent")}</span>
                  )}
                  <span
                    className="muted"
                    style={{ marginLeft: "auto" }}
                  >
                    {fmtDate(r.created)} · LLM {r.llmModel}
                    {r.device ? ` · ${r.device}` : ""}
                  </span>
                  <button
                    className="btn danger"
                    disabled={resuming}
                    onClick={(e) => {
                      e.stopPropagation();
                      removeSummary(r);
                    }}
                  >
                    {t("common.delete")}
                  </button>
                </div>
                <span className="history-excerpt">
                  {r.summaryMarkdown.length > 140
                    ? r.summaryMarkdown.slice(0, 140) + "…"
                    : r.summaryMarkdown}
                </span>
              </div>
            ))}
          </div>
        </>
      )}

      {result.deviceNote && (
        <div className="error" role="alert">
          {result.deviceNote}
        </div>
      )}

      <div className="muted">
        {resultMeta && (
          <>
            {t("result.metaPrefix")}
            {isDefaultContext(resultMeta.contextName)
              ? t("common.defaultContext")
              : `« ${resultMeta.contextName} »`}
            {" · "}{fmtDate(resultMeta.created)} ·{" "}
          </>
        )}
        {t("result.metaModels", {
          asr: result.asrModel,
          llm: result.llmModel,
          device: result.device,
        })}{" "}
        {t("result.metaMedia", { n: Math.round(result.durationSecs) })} ·{" "}
        {result.sectionStart > 0 || result.sectionEnd < result.durationSecs ? (
          <span title={t("result.metaSectionTitle")}>
            {t("result.metaSection", {
              a: fmtTime(result.sectionStart),
              b: fmtTime(result.sectionEnd),
            })}
          </span>
        ) : (
          t("result.metaWhole")
        )}
      </div>

      {toDelete && (
        <ConfirmDialog
          title={t("result.deleteTitle")}
          message={t("result.deleteMsg", {
            name: isDefaultContext(toDelete.contextName)
              ? t("common.defaultContext")
              : toDelete.contextName,
          })}
          onConfirm={doDeleteSummary}
          onCancel={() => setToDelete(null)}
        />
      )}
    </div>
  );
}
