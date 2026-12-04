import { useEffect, useRef, useState } from "react";
import ConfirmDialog from "../components/ConfirmDialog";
import {
  createFolder,
  deleteFolder,
  deleteHistory,
  getHistory,
  listFolders,
  listHistoryFolder,
  moveFileToFolder,
  moveRecord,
  searchHistory,
  toOutput,
} from "../api/tauri";
import type { Folder, HistoryRecord, PipelineOutput } from "../types";
import { isDefaultContext, useT, type T } from "../i18n";

interface Props {
  /** F15/F16: the result + the opened recording (re-summary, per-context
   *  summaries). */
  onOpen: (result: PipelineOutput, rec: HistoryRecord) => void;
}

/** F7/F15: one group per file — the transcription is common, the
 *  rows are the summary variants (context + date); click = open. */
interface FileGroup {
  file: string;
  baseName: string;
  /** Recordings, most recent first. */
  rows: HistoryRecord[];
}

function fmtDate(epoch: number): string {
  return new Date(epoch * 1000).toLocaleString();
}

// Duration « X min Y s » / « Y s » — translated (F20); `t` = the function
// of the current page.
function makeFmtDur(t: T) {
  return (secs: number): string => {
    const m = Math.floor(secs / 60);
    const s = Math.round(secs % 60);
    return m > 0 ? t("common.minSecs", { m, s }) : t("common.secs", { s });
  };
}

function baseName(p: string): string {
  return p.split(/[\\/]/).filter(Boolean).pop() ?? p;
}

// The recordings arrive most recent first (`list_history_folder`
// / `search_history` sorted); the groups are ordered the same (the most
// recent first).
function groupByFile(rows: HistoryRecord[]): FileGroup[] {
  const byFile = new Map<string, HistoryRecord[]>();
  for (const r of rows) {
    const arr = byFile.get(r.file);
    if (arr) {
      arr.push(r);
    } else {
      byFile.set(r.file, [r]);
    }
  }
  return [...byFile.values()]
    .map((rs) => ({
      file: rs[0].file,
      baseName: baseName(rs[0].file),
      rows: rs,
    }))
    .sort((a, b) => b.rows[0].created - a.rows[0].created);
}

/** F19: drag in progress of the gesture (before/after the movement threshold).
 *  `kind`: a row (one summary) or a GROUP (all the summaries of the same
 *  file). `started` = the movement threshold is crossed (real drag). */
type Grab =
  | { kind: "record"; rec: HistoryRecord; x0: number; y0: number; started: boolean }
  | { kind: "file"; file: string; x0: number; y0: number; started: boolean };

/** `null` = « Sans dossier » (the default state of filing — F19). */
export default function HistoryPage({ onOpen }: Props) {
  const t = useT();
  const fmtDur = makeFmtDur(t);
  const [rows, setRows] = useState<HistoryRecord[] | null>(null);
  const [folders, setFolders] = useState<Folder[] | null>(null);
  // F19: the "open" folder (`null` = « Sans dossier »).
  const [view, setView] = useState<number | null>(null);
  const [query, setQuery] = useState("");
  const [opening, setOpening] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  // F19: drag & drop by POINTER (press + move + release) —
  // decoupled from the OS file drop (F1, wry's native `dragDropEnabled`):
  // under WebView2/Windows, the HTML5 drag events are intercepted by the
  // native target (IDropTarget/RegisterDragDrop) before reaching the page
  // (dragover/drop no longer fire); POINTER events, on the other hand, do.
  // The F19 drag & drop (row / group → folder) is therefore driven by
  // pointer, no HTML5 DnD, and F1 (OS file drop) stays native.
  //   - `drag`: the active drag (rendered = ghost + target highlight)
  //   - `dropOver`: target under the pointer (folder id, `"none"`, `null`)
  const [drag, setDrag] = useState<Grab | null>(null);
  const [dropOver, setDropOver] = useState<number | "none" | null>(null);
  // Gesture in progress (shared by the pointer handlers of `window`) — ref.
  const grabRef = useRef<Grab | null>(null);
  // Last point (position the ghost on the first render, without re-render/move).
  const lastPointRef = useRef({ x: 0, y: 0 });
  const ghostRef = useRef<HTMLDivElement | null>(null);
  // Fresh actions (doMove/doMoveGroup/open) for the `window` handlers
  // (mounted once) — avoids stale closures on `query`/`view`.
  const actionsRef = useRef({ doMove, doMoveGroup, open });
  // F19: quick creation of a folder (name being typed).
  const [newName, setNewName] = useState("");
  // Deletions (no native `confirm` — not reliable under the Tauri 2
  // webview): `toDelete`/`toDeleteFolder` set = dialog open.
  const [toDelete, setToDelete] = useState<HistoryRecord | null>(null);
  const [toDeleteFolder, setToDeleteFolder] = useState<Folder | null>(null);

  const searching = query.trim().length > 0;

  // Reloads the row list of the open folder + the folder catalog
  // (counts per folder) — no debounce; to be called after
  // each mutation (folder creation/deletion, move,
  // row deletion).
  function refresh() {
    listFolders()
      .then(setFolders)
      .catch((e) => setError(String(e)));
    const q = query.trim();
    if (q.length === 0) {
      listHistoryFolder(view)
        .then(setRows)
        .catch((e) => {
          setError(String(e));
          setRows([]);
        });
    } else {
      searchHistory(q)
        .then(setRows)
        .catch((e) => {
          setError(String(e));
          setRows([]);
        });
    }
  }

  // Loading at mount + at each change: content of the open
  // folder, full text search (F7 — global, all folders) and
  // folder catalog (counts). Debounce 300 ms.
  useEffect(() => {
    if (!searching) {
      refresh();
      return;
    }
    const t = setTimeout(() => refresh(), 300);
    return () => clearTimeout(t);
  }, [query, view]);

  // Fresh actions for the pointer handlers of `window` (below):
  // `doMove`/`doMoveGroup`/`open` are recreated on each render (closures on
  // `query`/`view`/`opening`) — they always point to the latest.
  useEffect(() => {
    actionsRef.current = { doMove, doMoveGroup, open };
  });

  function open(r: HistoryRecord) {
    if (opening !== null) return;
    setOpening(r.id);
    getHistory(r.id)
      .then((rec) => onOpen(toOutput(rec), rec))
      .catch((e) => setError(String(e)))
      .finally(() => setOpening(null));
  }

  function remove(r: HistoryRecord) {
    setToDelete(r);
  }

  async function doRemove() {
    const r = toDelete;
    if (!r) return;
    setToDelete(null);
    try {
      await deleteHistory(r.id);
      refresh();
    } catch (e) {
      setError(String(e));
    }
  }

  // F19: move (drag & drop or selector) — to a folder, or
  // « Sans dossier » (`null`).
  async function doMove(id: number, fid: number | null) {
    try {
      await moveRecord(id, fid);
      refresh();
    } catch (e) {
      setError(String(e));
    }
  }

  // F19: move of a GROUP — all the summaries of the same file
  // (same transcription) at once (atomic on the Rust side).
  async function doMoveGroup(file: string, fid: number | null) {
    try {
      await moveFileToFolder(file, fid);
      refresh();
    } catch (e) {
      setError(String(e));
    }
  }

  // ── F19: drag & drop by POINTER (press + move + release) ──
  //
  // Decoupled from the OS file drop (F1, wry's native
  // `dragDropEnabled: true`): under WebView2/Windows, the native target
  // (IDropTarget / RegisterDragDrop) intercepts the HTML5 drag events
  // (dragover / drop) before the page — hence an HTML5 drag that "does
  // not start" on the page. POINTER events
  // (pointerdown/pointermove/pointerup), on the other hand, are not
  // intercepted: F19's drag & drop is therefore driven by pointer, no
  // HTML5 DnD, and F1 (OS file drop) stays native.
  //
  // Drop target: the `[data-folder-id]` element under the pointer
  // (« Sans dossier » = `data-folder-id="none"`). `elementFromPoint` is
  // indifferent to the ghost (it has `pointer-events: none`).
  function hitTest(x: number, y: number): number | "none" | null {
    const el = document.elementFromPoint(x, y);
    if (!el) return null;
    const f = el.closest('[data-folder-id]');
    if (!f) return null;
    const v = f.getAttribute("data-folder-id");
    return v === "none" ? "none" : Number(v);
  }

  // Grab (pointerdown) — row (one summary). No grab if starting on
  // a control (select/button): it must not carry the row.
  function onRowPointerDown(e: React.PointerEvent, r: HistoryRecord) {
    if (e.pointerType === "mouse" && e.button !== 0) return;
    const el = document.elementFromPoint(e.clientX, e.clientY);
    if (el && el.closest("select, button, input")) return;
    grabRef.current = {
      kind: "record",
      rec: r,
      x0: e.clientX,
      y0: e.clientY,
      started: false,
    };
    // Capture: guarantees a `pointerup` even if released outside the window.
    e.currentTarget.setPointerCapture(e.pointerId);
  }

  // Grab (pointerdown) — GROUP header (all the summaries of the file).
  function onGroupHeadPointerDown(e: React.PointerEvent, file: string) {
    if (e.pointerType === "mouse" && e.button !== 0) return;
    const el = document.elementFromPoint(e.clientX, e.clientY);
    if (el && el.closest("select, button, input")) return;
    grabRef.current = {
      kind: "file",
      file,
      x0: e.clientX,
      y0: e.clientY,
      started: false,
    };
    e.currentTarget.setPointerCapture(e.pointerId);
  }

  // `window` handlers (mounted once): the gesture lives here, not in the
  // JSX. `pointermove` = threshold + hit-test + ghost; `pointerup` = commit.
  useEffect(() => {
    const onMove = (e: PointerEvent) => {
      const g = grabRef.current;
      if (!g) return;
      lastPointRef.current = { x: e.clientX, y: e.clientY };
      if (!g.started) {
        // No drag yet until the threshold is crossed — a
        // simple click (no movement) opens the row, without drag.
        if (Math.hypot(e.clientX - g.x0, e.clientY - g.y0) < 5) return;
        g.started = true;
        setDrag({ ...g });
        document.body.classList.add("tldl-dnd");
      }
      e.preventDefault();
      setDropOver(hitTest(e.clientX, e.clientY));
      const gh = ghostRef.current;
      if (gh) {
        gh.style.left = e.clientX + "px";
        gh.style.top = e.clientY + "px";
      }
    };
    const onUp = (e: PointerEvent) => {
      const g = grabRef.current;
      if (!g) return;
      grabRef.current = null;
      document.body.classList.remove("tldl-dnd");
      if (g.started) {
        const target = hitTest(e.clientX, e.clientY);
        setDrag(null);
        setDropOver(null);
        if (target != null) {
          if (g.kind === "record") {
            actionsRef.current.doMove(
              g.rec.id,
              target === "none" ? null : target,
            );
          } else {
            actionsRef.current.doMoveGroup(
              g.file,
              target === "none" ? null : target,
            );
          }
        }
      } else {
        // No drag: it is a CLICK — opens the row (no commit).
        if (g.kind === "record") actionsRef.current.open(g.rec);
        setDrag(null);
        setDropOver(null);
      }
    };
    // System cancellation: clean up without commit.
    const onCancel = () => {
      grabRef.current = null;
      document.body.classList.remove("tldl-dnd");
      setDrag(null);
      setDropOver(null);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onCancel);
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onCancel);
    };
  }, []);

  // F19: quick creation (the new folder opens).
  async function createFolderNow() {
    const name = newName.trim();
    if (name.length === 0) return;
    try {
      const id = await createFolder(name);
      setNewName("");
      setView(id);
    } catch (e) {
      setError(String(e));
    }
  }

  // F19: deletion of a folder — its results go back to « Sans
  // dossier » (never deleted); in-app confirmation.
  function removeFolder(f: Folder) {
    setToDeleteFolder(f);
  }

  async function doDeleteFolder() {
    const f = toDeleteFolder;
    if (!f) return;
    setToDeleteFolder(null);
    try {
      await deleteFolder(f.id);
      if (view === f.id) setView(null);
      refresh();
    } catch (e) {
      setError(String(e));
    }
  }

  // `rows === null` = loading; otherwise `groups` is always an array
  // (empty if no recording).
  const groups = rows === null ? [] : groupByFile(rows);
  const viewName =
    view === null
      ? t("common.noneFolder")
      : folders?.find((f) => f.id === view)?.name ?? t("common.folder");

  // Ghost label, depending on the drag (a row or a whole group).
  let ghostLabel = "";
  if (drag !== null) {
    if (drag.kind === "record") {
      ghostLabel = isDefaultContext(drag.rec.contextName)
        ? t("common.defaultContext")
        : `« ${drag.rec.contextName} »`;
    } else {
      const g = groups.find((x) => x.file === drag.file);
      const n = g ? g.rows.length : 1;
      ghostLabel = t("history.ghostGroup", {
        file: baseName(drag.file),
        n,
        unit: t(n === 1 ? "common.summary" : "common.summaries"),
      });
    }
  }

  return (
    <div className="page wide">
      <h2>{t("history.title")}</h2>
      <p className="muted">{t("history.intro")}</p>

      <div className="folders-layout">
        <aside className="folders-panel">
          <h3>{t("history.folders")}</h3>
          <div className="row" style={{ marginTop: 0 }}>
            <input
              type="text"
              className="search"
              style={{ flex: 1, minWidth: 0 }}
              placeholder={t("history.newFolderPh")}
              value={newName}
              onChange={(e) => setNewName(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") createFolderNow();
              }}
            />
            <button className="btn primary" onClick={createFolderNow}>
              {t("history.create")}
            </button>
          </div>
          <div
            className={
              (view === null ? "folder-item active " : "folder-item ") +
              (dropOver === "none" ? "drop-over" : "")
            }
            data-folder-id="none"
            role="button"
            tabIndex={0}
            onClick={() => setView(null)}
            onKeyDown={(e) => {
              if (e.key === "Enter") setView(null);
            }}
          >
            <span className="folder-name">{t("common.noneFolder")}</span>
          </div>
          {folders?.map((f) => (
            <div
              key={f.id}
              className={
                (view === f.id ? "folder-item active " : "folder-item ") +
                (dropOver === f.id ? "drop-over" : "")
              }
              data-folder-id={String(f.id)}
              role="button"
              tabIndex={0}
              onClick={() => setView(f.id)}
              onKeyDown={(e) => {
                if (e.key === "Enter") setView(f.id);
              }}
            >
              <span className="folder-name" title={f.name}>
                {f.name}
              </span>
              <span className="badge" style={{ marginLeft: "auto" }}>
                {f.count}
              </span>
              <button
                className="btn danger"
                title={t("history.deleteFolderTitle")}
                onClick={(e) => {
                  e.stopPropagation();
                  removeFolder(f);
                }}
              >
                {t("history.deleteFolderBtn")}
              </button>
            </div>
          ))}
          <p className="muted" style={{ fontSize: 11, opacity: 0.85 }}>
            {t("history.dragHint")}
          </p>
        </aside>

        <section className="folders-main">
          <div className="row" style={{ marginTop: 0 }}>
            <h3 style={{ margin: 0 }}>{viewName}</h3>
            {view !== null && (
              <button className="btn" onClick={() => setView(null)}>
                {t("history.viewNone")}
              </button>
            )}
          </div>

          <label className="field">
            {t("history.search")}
            <input
              className="search"
              type="search"
              placeholder={t("history.searchPh")}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
          </label>
          {searching && (
            <p className="muted">{t("history.searchGlobal")}</p>
          )}

          {error && (
            <div className="error" role="alert">
              {error}
            </div>
          )}

          {rows === null ? (
            <p className="muted">{t("common.loading")}</p>
          ) : groups.length === 0 ? (
            <p className="muted">
              {searching
                ? t("history.noResults")
                : view === null
                  ? t("history.noResultsNone")
                  : t("history.noResultsIn", { name: viewName })}
            </p>
          ) : (
            <div className="history-list">
              {groups.map((g) => (
                <div className="history-group" key={g.file}>
                  <div
                    className={
                      "history-group-head" +
                      (drag?.kind === "file" && drag.file === g.file
                        ? " dragging"
                        : "")
                    }
                    onPointerDown={(e) => onGroupHeadPointerDown(e, g.file)}
                  >
                    <span className="history-file" title={g.file}>
                      {g.baseName}
                    </span>
                    <select
                      className="folder-pick"
                      title={t("history.fileAllTitle")}
                      value={
                        g.rows.every(
                          (r) => r.folderId === g.rows[0].folderId,
                        )
                          ? g.rows[0].folderId === null
                            ? ""
                            : String(g.rows[0].folderId)
                          : "mixed"
                      }
                      onClick={(e) => e.stopPropagation()}
                      onChange={(e) => {
                        const v = e.target.value;
                        if (v === "mixed") return;
                        doMoveGroup(g.file, v === "" ? null : Number(v));
                      }}
                    >
                      <option value="">{t("common.noneFolder")}</option>
                      <option value="mixed" disabled>
                        {t("history.sharedGroup")}
                      </option>
                      {folders?.map((f) => (
                        <option key={f.id} value={f.id}>
                          {f.name}
                        </option>
                      ))}
                    </select>
                    <span
                      className="muted"
                      style={{ marginLeft: "auto" }}
                    >
                      {g.rows.length}{" "}
                      {t(
                        g.rows.length > 1
                          ? "common.summaries"
                          : "common.summary",
                      )}{" "}
                      · {fmtDur(g.rows[0].durationSecs)} · ASR{" "}
                      {g.rows[0].asrModel}
                    </span>
                  </div>
                  {g.rows.map((r) => (
                    <div
                      key={r.id}
                      className={
                        "history-row" +
                        (opening === r.id ? " opening" : "") +
                        (drag?.kind === "record" && drag.rec.id === r.id
                          ? " dragging"
                          : "")
                      }
                      role="button"
                      tabIndex={0}
                      onPointerDown={(e) => onRowPointerDown(e, r)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") open(r);
                      }}
                    >
                      <div className="row" style={{ marginTop: 0 }}>
                        <span className="history-file">
                          {isDefaultContext(r.contextName)
                            ? t("common.defaultContext")
                            : `« ${r.contextName} »`}
                        </span>
                        <span
                          className="muted"
                          style={{ marginLeft: "auto" }}
                        >
                          {fmtDate(r.created)} · LLM {r.llmModel}
                          {r.device ? ` · ${r.device}` : ""}
                        </span>
                        <select
                          className="folder-pick"
                          title={t("history.fileOneTitle")}
                          value={
                            r.folderId === null ? "" : String(r.folderId)
                          }
                          onClick={(e) => e.stopPropagation()}
                          onChange={(e) => {
                            const v = e.target.value;
                            doMove(
                              r.id,
                              v === "" ? null : Number(v),
                            );
                          }}
                        >
                          <option value="">{t("common.noneFolder")}</option>
                          {folders?.map((f) => (
                            <option key={f.id} value={f.id}>
                              {f.name}
                            </option>
                          ))}
                        </select>
                        <button
                          className="btn danger"
                          onClick={(e) => {
                            e.stopPropagation();
                            remove(r);
                          }}
                        >
                          {t("common.delete")}
                        </button>
                      </div>
                      <span className="history-excerpt">
                        {r.summaryMarkdown.length > 140
                          ? r.summaryMarkdown.slice(0, 140) + "…"
                          : r.summaryMarkdown || t("history.noSummary")}
                      </span>
                    </div>
                  ))}
                </div>
              ))}
            </div>
          )}
        </section>
      </div>

      {/* Drag & drop ghost (F19, driven by pointer): follows the
       *  cursor, `pointer-events: none` (does not disturb the hit-test). */}
      {drag !== null && (
        <div
          ref={ghostRef}
          className="dnd-ghost"
          style={{
            left: lastPointRef.current.x + "px",
            top: lastPointRef.current.y + "px",
          }}
        >
          {ghostLabel}
        </div>
      )}

      {toDelete && (
        <ConfirmDialog
          title={t("history.deleteTitle")}
          message={t("history.deleteMsg", { file: baseName(toDelete.file) })}
          onConfirm={doRemove}
          onCancel={() => setToDelete(null)}
        />
      )}
      {toDeleteFolder && (
        <ConfirmDialog
          title={t("history.deleteFolderTitle")}
          message={t("history.folderDeleteMsg", { name: toDeleteFolder.name })}
          onConfirm={doDeleteFolder}
          onCancel={() => setToDeleteFolder(null)}
        />
      )}
    </div>
  );
}
