import { useEffect, useRef, useState } from "react";
import ConfirmDialog from "../components/ConfirmDialog";
import {
  deleteContext,
  listContexts,
  saveContext,
  setContextFavorite,
} from "../api/tauri";
import type { PromptContext } from "../types";
import { useT } from "../i18n";

function fmtDate(epoch: number): string {
  return new Date(epoch * 1000).toLocaleDateString();
}

/** Page dédiée : création / gestion des contextes de prompt (F15). */
export default function ContextsPage() {
  const t = useT();
  const [rows, setRows] = useState<PromptContext[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  // Formulaire : `editId` null = création, sinon modification.
  const [editId, setEditId] = useState<number | null>(null);
  const [name, setName] = useState("");
  const [instructions, setInstructions] = useState("");
  const [saving, setSaving] = useState(false);
  // Suppression : `toDelete` posé = la boîte de confirmation est ouverte
  // (pas de `confirm` natif — pas fiable sous le webview Tauri 2).
  const [toDelete, setToDelete] = useState<PromptContext | null>(null);
  // F15 : ancre du formulaire (l'édition y remonte — voir `edit`).
  const formRef = useRef<HTMLDivElement>(null);

  async function load() {
    const r = await listContexts();
    setRows(r);
    setError(null);
    return r;
  }

  useEffect(() => {
    load().catch((e) => {
      setError(String(e));
      setRows([]);
    });
  }, []);

  function reset() {
    setEditId(null);
    setName("");
    setInstructions("");
  }

  function edit(c: PromptContext) {
    setEditId(c.id);
    setName(c.name);
    setInstructions(c.instructions);
    // F15 : l'édition se fait dans le formulaire ci-dessus — on y remonte
    // pour que la modification soit immédiatement visible.
    formRef.current?.scrollIntoView({ behavior: "smooth", block: "start" });
  }

  async function submit() {
    if (!name.trim() || saving) return;
    setSaving(true);
    try {
      await saveContext(editId, name.trim(), instructions.trim());
      reset();
      await load();
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  }

  function remove(c: PromptContext) {
    setToDelete(c);
  }

  async function doRemove() {
    const c = toDelete;
    if (!c) return;
    setToDelete(null);
    try {
      await deleteContext(c.id);
      if (editId === c.id) reset();
      await load();
    } catch (e) {
      setError(String(e));
    }
  }

  async function fav(c: PromptContext) {
    try {
      await setContextFavorite(c.id, !c.isFavorite);
      await load();
    } catch (e) {
      setError(String(e));
    }
  }

  return (
    <div className="page">
      <h2>{t("contexts.title")}</h2>
      <p className="muted">{t("contexts.intro")}</p>

      {error && (
        <div className="error" role="alert">
          {error}
        </div>
      )}

      <div className="context-form" ref={formRef}>
        <h3>
          {editId === null
            ? t("contexts.formNew")
            : t("contexts.formEdit")}
        </h3>
        <label className="field">
          {t("import.name")}
          <input
            type="text"
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder={t("import.namePh")}
          />
        </label>
        <label className="field">
          {t("import.instructions")}
          <textarea
            rows={5}
            value={instructions}
            onChange={(e) => setInstructions(e.target.value)}
            placeholder={t("contexts.instructionsPh")}
          />
        </label>
        <div className="row">
          <button
            className="btn primary"
            disabled={!name.trim() || saving}
            onClick={submit}
          >
            {editId === null
              ? t("contexts.formCreate")
              : t("contexts.formSave")}
          </button>
          {editId !== null && (
            <button className="btn" onClick={reset}>
              {t("common.cancel")}
            </button>
          )}
        </div>
      </div>

      {rows === null ? (
        <p className="muted">{t("common.loading")}</p>
      ) : rows.length === 0 ? (
        <p className="muted">{t("contexts.empty")}</p>
      ) : (
        <div className="history-list">
          {rows.map((c) => (
            <div key={c.id} className="history-row">
              <div className="row" style={{ marginTop: 0 }}>
                <button
                  className="btn fav"
                  title={
                    c.isFavorite
                      ? t("contexts.favRemove")
                      : t("contexts.favAdd")
                  }
                  onClick={() => fav(c)}
                >
                  {c.isFavorite ? "★" : "☆"}
                </button>
                <span className="history-file">{c.name}</span>
                <span className="muted">{fmtDate(c.created)}</span>
                <div
                  className="row"
                  style={{ marginLeft: "auto", marginTop: 0 }}
                >
                  <button className="btn" onClick={() => edit(c)}>
                    {t("contexts.edit")}
                  </button>
                  <button className="btn danger" onClick={() => remove(c)}>
                    {t("common.delete")}
                  </button>
                </div>
              </div>
              <span className="history-excerpt">{c.instructions}</span>
            </div>
          ))}
        </div>
      )}

      {toDelete && (
        <ConfirmDialog
          title={t("contexts.deleteTitle")}
          message={t("contexts.deleteMsg", { name: toDelete.name })}
          onConfirm={doRemove}
          onCancel={() => setToDelete(null)}
        />
      )}
    </div>
  );
}
