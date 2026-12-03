import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import ConfirmDialog from "../components/ConfirmDialog";
import {
  cancelModelDownload,
  deleteModel,
  downloadCustomModel,
  downloadModel,
  getConfig,
  listDevices,
  listModels,
  setConfig,
} from "../api/tauri";
import type {
  AppConfig,
  DeviceInfo,
  LlmProvider,
  ModelInfo,
} from "../types";

interface Props {
  config: AppConfig;
  onChange: (c: AppConfig) => void;
}

interface Dl {
  id: string;
  received: number;
  total: number;
}

const MB = 1024 * 1024;

export default function SettingsPage({ config, onChange }: Props) {
  const [models, setModels] = useState<ModelInfo[]>([]);
  const [devices, setDevices] = useState<DeviceInfo[]>([]);
  const [saved, setSaved] = useState(false);
  const [dl, setDl] = useState<Dl | null>(null);
  const [error, setError] = useState<string | null>(null);
  // Suppression d'un modèle : `toDelete` posé = boîte ouverte.
  const [toDelete, setToDelete] = useState<ModelInfo | null>(null);

  // F18 : formulaire « modèle hors catalogue » (mode avancé) — l'utilisateur
  // fournit l'URL d'un modèle autre que ceux conseillés.
  const [cmKind, setCmKind] = useState<"asr" | "llm" | "diar">("llm");
  const [cmId, setCmId] = useState("");
  const [cmName, setCmName] = useState("");
  const [cmSize, setCmSize] = useState(0);
  const [cmUrl, setCmUrl] = useState("");
  const [cmBusy, setCmBusy] = useState(false);

  useEffect(() => {
    listModels()
      .then(setModels)
      .catch(() => setModels([]));
    listDevices()
      .then(setDevices)
      .catch(() => setDevices([]));
    let un: (() => void) | undefined;
    listen("model-download-progress", (e) => {
      const p = e.payload as { id: string; received: number; total: number };
      setDl(
        (d) =>
          d && d.id === p.id ? { id: p.id, received: p.received, total: p.total } : d,
      );
    })
      .then((u) => (un = u))
      .catch(() => undefined);
    return () => {
      un?.();
    };
  }, []);

  const asr = models.filter((m) => m.kind === "asr");
  const llm = models.filter((m) => m.kind === "llm");
  const diar = models.filter((m) => m.kind === "diar");
  const busy = dl !== null;
  // F17 : `prov` = provider **persisté** (la vérité — le mode n'est actif
  // qu'une fois persisté) ; `provDraft` = brouillon du formulaire.
  const prov = config.llmProvider;
  const [provDraft, setProvDraft] = useState<LlmProvider | null>(prov);
  const [provSaved, setProvSaved] = useState(false);

  // F18 : progression du téléchargement hors catalogue (mêmes événements
  // que F11) — le total connu est le `Content-Length`, sinon la taille
  // saisie par l'utilisateur (0 = inconnue).
  const dlTotal = dl ? (dl.total > 0 ? dl.total : cmSize * MB) : 0;
  const dlPct = dl && dlTotal > 0 ? Math.min(100, (dl.received / dlTotal) * 100) : 0;
  const dlLabel = dl
    ? dlTotal > 0
      ? `${(dl.received / MB).toFixed(0)} / ${(dlTotal / MB).toFixed(0)} Mo`
      : `${(dl.received / MB).toFixed(0)} Mo reçus`
    : "";

  function save(next: AppConfig) {
    onChange(next);
    setSaved(true);
    setConfig(next).catch(() => undefined);
  }

  function startDownload(id: string) {
    setDl({ id, received: 0, total: 0 });
    setError(null);
    downloadModel(id)
      .then(() => {
        setDl(null);
        listModels()
          .then(setModels)
          .catch(() => undefined);
      })
      .catch((err) => {
        setDl(null);
        setError(String(err));
      });
  }

  function doCancel() {
    if (dl) {
      cancelModelDownload(dl.id).catch(() => undefined);
      setDl(null);
    }
  }

  function doDelete(m: ModelInfo) {
    // Boîte de confirmation in-app (pas de `window.confirm` — pas fiable
    // sous le webview Tauri 2) : `toDelete` posé = la boîte est ouverte.
    setToDelete(m);
  }

  function confirmDelete() {
    const m = toDelete;
    if (!m) return;
    setToDelete(null);
    deleteModel(m.id)
      .then(() => listModels().then(setModels).catch(() => undefined))
      .catch((err) => setError(String(err)));
  }

  // F18 : téléchargement du modèle hors catalogue — même contrat que F11
  // (`.part` + renommage atomique, annulation gérée) ; le modèle est ensuite
  // enregistré au sélecteur.
  function downloadCustom() {
    if (!cmId.trim() || !cmName.trim() || !cmUrl.trim() || cmBusy) return;
    const id = cmId.trim();
    setCmBusy(true);
    setDl({ id, received: 0, total: 0 });
    setError(null);
    downloadCustomModel(cmKind, id, cmName.trim(), cmSize, cmUrl.trim())
      .then(() => {
        setCmId("");
        setCmName("");
        setCmSize(0);
        setCmUrl("");
        // Le backend est la source de vérité de `customModels` — on la
        // recharge (sinon la prochaine sauvegarde étalerait une copie
        // périmée du frontend).
        getConfig()
          .then(onChange)
          .catch(() => undefined);
        listModels()
          .then(setModels)
          .catch(() => undefined);
      })
      .catch((err) => setError(String(err)))
      .finally(() => {
        setCmBusy(false);
        setDl(null);
      });
  }

  function doCancelCustom() {
    cancelModelDownload(cmId.trim()).catch(() => undefined);
  }

  // F17 : le provider est un **formulaire** — les champs (Base URL,
  // modèle, clé) sont un brouillon, persistés au clic « Enregistrer »
  // (pas de sauvegarde au clavier : un provider à moitié rempli ne doit
  // pas être actif — l'app reste 100 % local tant qu'il n'est pas
  // persisté).
  function editProv(patch: Partial<LlmProvider>) {
    if (!provDraft) return;
    setProvDraft({ ...provDraft, ...patch });
    setProvSaved(false);
  }

  function saveProvider() {
    if (!provDraft) return;
    save({
      ...config,
      llmProvider: {
        baseUrl: provDraft.baseUrl.trim(),
        model: provDraft.model.trim(),
        apiKey: provDraft.apiKey.trim(),
      },
    });
    setProvSaved(true);
  }

  function dlControl(m: ModelInfo) {
    const active = dl && dl.id === m.id;
    if (active && dl) {
      const total = dl.total > 0 ? dl.total : m.sizeMb * MB;
      const pct = Math.min(100, (dl.received / total) * 100);
      return (
        <span className="dl">
          <span className="dl-bar">
            <span style={{ width: `${pct}%` }} />
          </span>
          <span className="dl-pct">
            {(dl.received / MB).toFixed(0)} / {(total / MB).toFixed(0)} Mo
          </span>
          <button className="btn" onClick={doCancel}>
            Annuler
          </button>
        </span>
      );
    }
    return (
      <button
        className="btn"
        disabled={busy}
        onClick={() => startDownload(m.id)}
      >
        Télécharger ({m.sizeMb} Mo)
      </button>
    );
  }

  function rowCell(m: ModelInfo) {
    if (m.available) {
      return (
        <span className="dl-cell">
          <button className="btn danger" onClick={() => doDelete(m)}>
            Supprimer
          </button>
        </span>
      );
    }
    return <span className="dl-cell">{dlControl(m)}</span>;
  }

  return (
    <div className="page">
      <h2>Configuration</h2>
      <p className="muted">
        Les modèles sont stockés localement, téléchargement opt-in.
        Hors ligne : déposez les fichiers GGUF/.bin à la main dans le dossier
        <code> models/</code> de l'app.
      </p>

      {error && (
        <div className="error" role="alert">
          {error}
        </div>
      )}

      <section className="card">
        <h3>ASR — transcription (whisper.cpp)</h3>
        {asr.map((m) => (
          <div
            key={m.id}
            className={m.id === config.asrModel ? "model-row active" : "model-row"}
          >
            <label className="model-pick">
              <input
                type="radio"
                name="asr"
                checked={m.id === config.asrModel}
                onChange={() => save({ ...config, asrModel: m.id })}
              />
              <span className="model-name">{m.name}</span>
              <span className="muted">
                {m.sizeMb > 0 ? `${m.sizeMb} Mo` : "taille n.c."}
                {m.ramGb > 0 ? ` · ~${m.ramGb} Go RAM` : ""}
                {m.available ? "" : " · à télécharger"}
              </span>
              {m.isDefault && <span className="badge">défaut</span>}
            </label>
            {rowCell(m)}
          </div>
        ))}
      </section>

      <section className="card">
        <h3>LLM — résumé (llama.cpp)</h3>
        {llm.map((m) => (
          <div
            key={m.id}
            className={m.id === config.llmModel ? "model-row active" : "model-row"}
          >
            <label className="model-pick">
              <input
                type="radio"
                name="llm"
                checked={m.id === config.llmModel}
                onChange={() => save({ ...config, llmModel: m.id })}
              />
              <span className="model-name">{m.name}</span>
              <span className="muted">
                {m.sizeMb > 0
                  ? `${(m.sizeMb / 1024).toFixed(1).replace(".", ",")} Go`
                  : "taille n.c."}
                {m.ramGb > 0 ? ` · ~${m.ramGb} Go RAM` : ""}
                {m.available ? "" : " · à télécharger"}
              </span>
              {m.isDefault && <span className="badge">défaut</span>}
            </label>
            {rowCell(m)}
          </div>
        ))}
      </section>

      <section className="card">
        <h3>Intervenants — séparation</h3>
        <p className="muted">
          Qui a parlé quand : un intervenant par segment. Le modèle
          d'embeddings est au format ONNX ; sans lui, la
          séparation se désactive d'elle-même (dégradation gracie).
        </p>
        <label className="field field-check">
          <input
            type="checkbox"
            checked={config.diarize}
            onChange={(e) => save({ ...config, diarize: e.target.checked })}
          />
          Séparer les intervenants
        </label>
        {config.diarize && (
          <p className="muted">
            Le nombre d'intervenants (auto / N) est demandé au moment de la
            transcription (page d'import), pas réglé ici.
          </p>
        )}
        {diar.map((m) => (
          <div className="model-row" key={m.id}>
            <label className="model-pick">
              <span className="model-name">{m.name}</span>
              <span className="muted">
                {m.sizeMb > 0 ? `${m.sizeMb} Mo` : "taille n.c."}
                {m.available ? "" : " · à télécharger"}
              </span>
            </label>
            {rowCell(m)}
          </div>
        ))}
      </section>

      <section className="card">
        <h3>Général</h3>
        <label className="field">
          Langue
          <select
            value={config.language}
            onChange={(e) => save({ ...config, language: e.target.value })}
          >
            <option value="auto">auto</option>
            <option value="fr">français</option>
            <option value="en">anglais</option>
          </select>
        </label>
        <label className="field">
          Température LLM (
          {config.temperature.toFixed(1).replace(".", ",")})
          <input
            type="range"
            min={0}
            max={1}
            step={0.05}
            value={config.temperature}
            onChange={(e) =>
              save({ ...config, temperature: Number(e.target.value) })
            }
          />
          <span className="muted">
            Plus c'est haut, plus le résumé varie (risque de répétitions) ;
            plus c'est bas, plus il est stable et factuel.
          </span>
        </label>
        <label className="field">
          Profil
          <select
            value={config.profile}
            onChange={(e) =>
              save({
                ...config,
                profile: e.target.value as AppConfig["profile"],
              })
            }
          >
            <option value="leger">Léger — 8 Go</option>
            <option value="equilibre">Équilibré — 16 Go</option>
            <option value="puissant">Puissant — 32 Go / GPU</option>
          </select>
          <span className="muted">
            Configuration conseillée selon la RAM de la machine — indicatif
            : ne modifie pas les modèles choisis ci-dessus.
          </span>
        </label>
      </section>

      <section className="card">
        <h3>Accélération</h3>
        <label className="field field-check">
          <input
            type="checkbox"
            checked={config.useGpu}
            onChange={(e) => save({ ...config, useGpu: e.target.checked })}
          />
          Utiliser le GPU s'il en existe un (sinon bascule automatique sur CPU)
        </label>
        <div className="muted">
          Devices détectés :{" "}
          {devices.length > 0
            ? devices.map((d) => `${d.name} (${d.kind})`).join(" · ")
            : "aucun"}
        </div>
        {config.useGpu && !devices.some((d) => d.kind === "gpu" || d.kind === "igpu") && (
          <div className="error" role="alert">
            Aucun GPU détecté : chaque pipeline basculera sur le CPU
            (build CPU-only ou machine sans GPU — C3 « GPU optionnel, CPU
            viable »).
          </div>
        )}
      </section>

      <section className="card">
        <h3>Mode avancé</h3>
        <p className="muted">
          Options pour aller plus loin — à vos risques et à vos
          responsabilités : le 100 % local reste la valeur par défaut.
        </p>

        <label className="field field-check">
          <input
            type="checkbox"
            checked={provDraft !== null}
            onChange={(e) => {
              setProvSaved(false);
              // Cocher ouvre le formulaire (brouillon — rien n'est actif
              // tant que « Enregistrer » n'est pas cliqué) ; décocher
              // désactive le mode (config persistée à null).
              if (e.target.checked) {
                setProvDraft({
                  baseUrl: "http://localhost:11434/v1",
                  model: "",
                  apiKey: "",
                });
              } else {
                setProvDraft(null);
                save({ ...config, llmProvider: null });
              }
            }}
          />
          Résumer via un provider LLM distant (OpenAI-compatible)
        </label>
        {provDraft !== null && (
          <>
            <label className="field">
              Base URL
              <input
                type="text"
                value={provDraft.baseUrl}
                placeholder="http://localhost:11434/v1"
                onChange={(e) => editProv({ baseUrl: e.target.value })}
              />
              <span className="muted">
                La requête part sur <code>{(provDraft.baseUrl || "…").trimEnd() + "/chat/completions"}</code> —
                Ollama (<code>/v1</code>), llama-server, vLLM, LM Studio…
              </span>
            </label>
            <label className="field">
              Modèle (côté provider)
              <input
                type="text"
                value={provDraft.model}
                placeholder="llama3.1"
                onChange={(e) => editProv({ model: e.target.value })}
              />
            </label>
            <label className="field">
              Clé API (facultatif)
              <input
                type="password"
                value={provDraft.apiKey}
                onChange={(e) => editProv({ apiKey: e.target.value })}
              />
            </label>
            <div className="row" style={{ marginTop: 0 }}>
              <button
                className="btn primary"
                disabled={
                  !provDraft.baseUrl.trim() || !provDraft.model.trim()
                }
                onClick={saveProvider}
              >
                Enregistrer
              </button>
              <button className="btn" onClick={() => setProvDraft(prov)}>
                Annuler
              </button>
              {provSaved && <span className="muted">Enregistré ✓</span>}
            </div>
            {prov !== null && (
              <div className="error" role="alert">
                Attention : le prompt et le résumé transitent sur le réseau —
                le 100 % local est désactivé tant que ce mode est actif.
                C'est le provider (pas le LLM local choisi ci-dessus) qui
                produit le résumé.
              </div>
            )}
          </>
        )}

        <h3 style={{ marginTop: 16 }}>
          Télécharger un modèle hors catalogue (URL)
        </h3>
        <p className="muted">
          Un modèle autre que ceux conseillés : l'URL du fichier
          (GGUF / .bin / .onnx) — il sera enregistré au sélecteur ci-
          dessus et sélectionnable.
        </p>
        <div className="row" style={{ marginTop: 0 }}>
          <label className="field" style={{ margin: 0, flex: "0 1 120px" }}>
            Type
            <select
              value={cmKind}
              onChange={(e) => setCmKind(e.target.value as "asr" | "llm" | "diar")}
            >
              <option value="llm">LLM (GGUF)</option>
              <option value="asr">ASR (whisper .bin)</option>
              <option value="diar">Intervenant (ONNX)</option>
            </select>
          </label>
          <label className="field" style={{ margin: 0, flex: 1 }}>
            Identifiant
            <input
              type="text"
              value={cmId}
              placeholder="mon-modele"
              onChange={(e) => setCmId(e.target.value)}
            />
          </label>
          <label className="field" style={{ margin: 0, flex: 1 }}>
            Nom
            <input
              type="text"
              value={cmName}
              placeholder="Mon modèle 7B"
              onChange={(e) => setCmName(e.target.value)}
            />
          </label>
          <label className="field" style={{ margin: 0, flex: "0 1 90px" }}>
            Taille (Mo)
            <input
              type="number"
              min={0}
              value={cmSize}
              onChange={(e) => setCmSize(Number(e.target.value))}
            />
          </label>
        </div>
        <label className="field">
          URL
          <input
            type="text"
            value={cmUrl}
            placeholder="https://huggingface.co/…/resolve/main/modèle.gguf"
            onChange={(e) => setCmUrl(e.target.value)}
          />
        </label>
        {dl && dl.id === cmId.trim() ? (
          <span className="dl">
            <span className="dl-bar">
              <span style={{ width: `${dlPct}%` }} />
            </span>
            <span className="dl-pct">{dlLabel}</span>
            <button className="btn" onClick={doCancelCustom}>
              Annuler
            </button>
          </span>
        ) : (
          <button
            className="btn primary"
            disabled={busy || !cmId.trim() || !cmName.trim() || !cmUrl.trim()}
            onClick={downloadCustom}
          >
            {cmBusy ? "Téléchargement…" : "Télécharger et enregistrer"}
          </button>
        )}
      </section>
      {toDelete && (
        <ConfirmDialog
          title="Supprimer le modèle"
          message={`Supprimer « ${toDelete.name} » de models/ ?`}
          onConfirm={confirmDelete}
          onCancel={() => setToDelete(null)}
        />
      )}
      {saved && <p className="muted">Enregistré ✓</p>}
    </div>
  );
}
