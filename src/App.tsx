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
  // F15/F16: id + metadata of the displayed history recording —
  // re-summary and per-context summaries from the result
  // (`null` = untraceable).
  const [recordId, setRecordId] = useState<number | null>(null);
  const [resultMeta, setResultMeta] = useState<ResultMeta | null>(null);
  const [config, setConfigState] = useState<AppConfig | null>(null);

  useEffect(() => {
    let cancelled = false;
    getConfig()
      .then((c) => {
        if (cancelled) return;
        setConfigState(c);
        // F20: **first launch** — the default language is the system one
        // (the webview's `navigator.language` — « fr-… » / « en-… »);
        // otherwise `auto` left unchanged (FR UI). One-shot: marker in
        // the webview's localStorage + only if `language` is still
        // `auto` (the user has not changed it).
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

  // F20: the UI language is derived from `config.language`
  // (auto / fr / en — FR by default); it is the same value that drives the
  // ASR bias and the summary prompt (on the Rust side).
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

// The navigation shell + the rendering of the pages (the language is provided
// by the `I18nContext` context above).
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
            // F16: redirect to an existing result of the file.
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
