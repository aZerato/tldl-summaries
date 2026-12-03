import { useEffect, useMemo, useState } from "react";
import ImportPage from "./pages/ImportPage";
import ResultPage from "./pages/ResultPage";
import SettingsPage from "./pages/SettingsPage";
import HistoryPage from "./pages/HistoryPage";
import ContextsPage from "./pages/ContextsPage";
import { getConfig, setConfig, toOutput } from "./api/tauri";
import { I18nContext, makeT, systemUiLang, uiLangFor, useT } from "./i18n";
import type { AppConfig, PipelineOutput, ResultMeta } from "./types";

type Page = "import" | "result" | "history" | "contexts" | "settings";

export default function App() {
  const [page, setPage] = useState<Page>("import");
  const [result, setResult] = useState<PipelineOutput | null>(null);
  // F15/F16 : id + métadonnées de l'enregistrement de l'historique affiché —
  // re-résumé et résumés par contexte depuis le résultat (`null` = non
  // traçable).
  const [recordId, setRecordId] = useState<number | null>(null);
  const [resultMeta, setResultMeta] = useState<ResultMeta | null>(null);
  const [config, setConfigState] = useState<AppConfig | null>(null);

  useEffect(() => {
    let cancelled = false;
    getConfig()
      .then((c) => {
        if (cancelled) return;
        setConfigState(c);
        // F20 : **premier lancement** — la langue par défaut est celle du
        // système (webview `navigator.language` — « fr-… » / « en-… ») ;
        // sinon `auto` inchangé (interface FR). One-shot : marqueur dans
        // le localStorage du webview + seulement si `language` est
        // encore à `auto` (l'utilisateur ne l'a pas modifiée).
        if (!localStorage.getItem("tldl.f20.langInit") && c.language === "auto") {
          localStorage.setItem("tldl.f20.langInit", "1");
          const sys = systemUiLang(navigator.language);
          if (sys !== null) {
            const next = { ...c, language: sys };
            setConfigState(next);
            setConfig(next).catch(() => undefined);
          }
        }
      })
      .catch(() => {
        if (!cancelled) setConfigState(null);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  // F20 : la langue d'interface est déduite de `config.language`
  // (auto / fr / en — FR par défaut) ; c'est la même valeur qui pilote le
  // bias ASR et le prompt de résumé (côté Rust).
  const uiLang = uiLangFor(config?.language);
  const t = useMemo(() => makeT(uiLang), [uiLang]);
  useEffect(() => {
    document.documentElement.lang = uiLang;
  }, [uiLang]);

  return (
    <I18nContext.Provider value={t}>
      <AppInner
        page={page}
        setPage={setPage}
        result={result}
        setResult={setResult}
        recordId={recordId}
        setRecordId={setRecordId}
        resultMeta={resultMeta}
        setResultMeta={setResultMeta}
        config={config}
        setConfigState={setConfigState}
      />
    </I18nContext.Provider>
  );
}

// La coquille de navigation + le rendu des pages (la langue est fournie par
// le contexte `I18nContext` ci-dessus).
function AppInner({
  page,
  setPage,
  result,
  setResult,
  recordId,
  setRecordId,
  resultMeta,
  setResultMeta,
  config,
  setConfigState,
}: {
  page: Page;
  setPage: (p: Page) => void;
  result: PipelineOutput | null;
  setResult: (r: PipelineOutput) => void;
  recordId: number | null;
  setRecordId: (id: number | null) => void;
  resultMeta: ResultMeta | null;
  setResultMeta: (m: ResultMeta | null) => void;
  config: AppConfig | null;
  setConfigState: (c: AppConfig) => void;
}) {
  const t = useT();
  return (
    <div className="app">
      <header className="app-header">
        <span className="brand">TL;DL</span>
        <nav className="tabs">
          <button
            className={page === "import" ? "tab active" : "tab"}
            onClick={() => setPage("import")}
          >
            {t("nav.new")}
          </button>
          <button
            className={page === "result" ? "tab active" : "tab"}
            disabled={result === null}
            onClick={() => setPage("result")}
          >
            {t("nav.result")}
          </button>
          <button
            className={page === "history" ? "tab active" : "tab"}
            onClick={() => setPage("history")}
          >
            {t("nav.history")}
          </button>
          <button
            className={page === "contexts" ? "tab active" : "tab"}
            onClick={() => setPage("contexts")}
          >
            {t("nav.contexts")}
          </button>
          <button
            className={page === "settings" ? "tab active" : "tab"}
            onClick={() => setPage("settings")}
          >
            {t("nav.settings")}
          </button>
        </nav>
        <span className="app-sub">{t("app.tagline")}</span>
      </header>
      <main className="app-main">
        {page === "import" && (
          <ImportPage
            config={config}
            onDone={(r, rec) => {
              setResult(r);
              setRecordId(rec ? rec.id : null);
              setResultMeta(
                rec
                  ? { contextName: rec.contextName, created: rec.created }
                  : null,
              );
              setPage("result");
            }}
            onGoContexts={() => setPage("contexts")}
            // F16 : redirection vers un résultat existant du fichier.
            onOpenExisting={(rec) => {
              setResult(toOutput(rec));
              setRecordId(rec.id);
              setResultMeta({
                contextName: rec.contextName,
                created: rec.created,
              });
              setPage("result");
            }}
          />
        )}
        {page === "result" && result && (
          <ResultPage
            result={result}
            recordId={recordId}
            resultMeta={resultMeta}
            onShown={(updated, rec) => {
              setResult(updated);
              setRecordId(rec ? rec.id : null);
              setResultMeta(
                rec
                  ? { contextName: rec.contextName, created: rec.created }
                  : null,
              );
            }}
          />
        )}
        {page === "settings" && config && (
          <SettingsPage config={config} onChange={setConfigState} />
        )}
        {page === "history" && (
          <HistoryPage
            onOpen={(r, rec) => {
              setResult(r);
              setRecordId(rec.id);
              setResultMeta({
                contextName: rec.contextName,
                created: rec.created,
              });
              setPage("result");
            }}
          />
        )}
        {page === "contexts" && <ContextsPage />}
      </main>
    </div>
  );
}
