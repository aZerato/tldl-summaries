// F20 — i18n de l'interface (FR/EN).
//
// Une **seule** source de vérité : `config.language` (auto / fr / en) —
// elle pilote l'interface ici, le bias ASR et la langue du prompt de
// résumé (cf. src-tauri/src/llm/mod.rs). Pas de lib i18n : deux tables de
// chaînes (FR/EN) + un contexte React minimal.
//
// - `auto` (et codes inconnus) → interface **FR** (valeur par défaut) ;
// - `fr` → FR ; `en` → EN.

import { createContext, useContext } from "react";

export type UiLang = "fr" | "en";

/** Déduit la langue d'interface de `config.language` (FR par défaut). */
export function uiLangFor(language: string | null | undefined): UiLang {
  return language === "en" ? "en" : "fr";
}

/** F20 : langue par défaut au **premier lancement** — celle du système
 *  (`navigator.language` du webview, « fr-FR », « en-US »…) → `fr` /
 *  `en` ; `null` si ni l'un ni l'autre (on garde la valeur par défaut
 *  `auto` — interface FR). */
export function systemUiLang(navigatorLanguage: string): UiLang | null {
  const p = (navigatorLanguage || "").slice(0, 2).toLowerCase();
  if (p === "fr" || p === "en") return p;
  return null;
}

// F20 : les enregistrements antérieurs à la consignation vide portent le
// libellé **FR figé** du contexte par défaut dans `context_name` — à
// traiter comme le contexte par défaut à l'affichage (pas affiché tel
// quel en interface EN).
export const LEGACY_DEFAULT_CONTEXT = "Contexte par défaut";

/** `true` si le nom de contexte est le **défaut** : vide d'origine
 *  (nouveaux enregistrements) **ou** le libellé FR figé des
 *  enregistrements antérieurs. */
export function isDefaultContext(name: string | null | undefined): boolean {
  return !name || name === LEGACY_DEFAULT_CONTEXT;
}

// Convention des clés : `{page}.{libellé}` ; les chaînes partagées sont
// sous `common.` / `app.`. Les tokens d'interpolation sont `{nom}`.
const MSG = {
  // ── Coquille ──
  "app.tagline": {
    fr: "transcription + résumé · 100 % local",
    en: "transcription + summary · 100% local",
  },
  "nav.new": { fr: "Nouveau", en: "New" },
  "nav.result": { fr: "Résultat", en: "Result" },
  "nav.history": { fr: "Historique", en: "History" },
  "nav.contexts": { fr: "Contextes", en: "Contexts" },
  "nav.settings": { fr: "Configuration", en: "Settings" },

  // ── Commun ──
  "common.cancel": { fr: "Annuler", en: "Cancel" },
  "common.delete": { fr: "Supprimer", en: "Delete" },
  "common.save": { fr: "Enregistrer", en: "Save" },
  "common.loading": { fr: "Chargement…", en: "Loading…" },
  "common.copy": { fr: "Copier", en: "Copy" },
  "common.copied": { fr: "Copié ✓", en: "Copied ✓" },
  "common.saved": { fr: "Enregistré ✓", en: "Saved ✓" },
  "common.sizeUnknown": { fr: "taille n.c.", en: "size n/a" },
  "common.toDownload": { fr: "à télécharger", en: "to download" },
  "common.default": { fr: "défaut", en: "default" },
  "common.defaultContext": {
    fr: "contexte par défaut",
    en: "default context",
  },
  "common.noneFolder": { fr: "Sans dossier", en: "No folder" },
  "common.folder": { fr: "Dossier", en: "Folder" },
  "common.minSecs": { fr: "{m} min {s} s", en: "{m} min {s} s" },
  "common.secs": { fr: "{s} s", en: "{s} s" },
  "common.summary": { fr: "résumé", en: "summary" },
  "common.summaries": { fr: "résumés", en: "summaries" },
  "common.ramGb": { fr: "{n} Go RAM", en: "{n} GB RAM" },
  "common.mb": { fr: "{n} Mo", en: "{n} MB" },
  "common.go": { fr: "Go", en: "GB" },

  // ── Barre de progression (étapes du pipeline) ──
  "progress.probe": {
    fr: "Lecture du fichier…",
    en: "Reading file…",
  },
  "progress.convert": {
    fr: "Extraction de la piste audio…",
    en: "Extracting audio track…",
  },
  "progress.asr": { fr: "Transcription…", en: "Transcribing…" },
  "progress.diar": {
    fr: "Séparation des intervenants…",
    en: "Separating speakers…",
  },
  "progress.llm": { fr: "Rédaction du résumé…", en: "Writing summary…" },
  "progress.done": { fr: "Terminé.", en: "Done." },

  // ── Import ──
  "import.dropTitle": {
    fr: "Glissez un fichier audio ou vidéo ici",
    en: "Drop an audio or video file here",
  },
  "import.dropFormats": {
    fr: "wav · mp3 · m4a · flac · ogg · opus — mp4 · mov · mkv · webm · avi",
    en: "wav · mp3 · m4a · flac · ogg · opus — mp4 · mov · mkv · webm · avi",
  },
  "import.choose": { fr: "Choisir un fichier…", en: "Choose a file…" },
  "import.reading": { fr: "lecture du fichier…", en: "reading file…" },
  "import.unsupported": {
    fr: "format non pris en charge",
    en: "unsupported format",
  },
  "import.videoNote": {
    fr: "vidéo (convertie en audio)",
    en: "video (converted to audio)",
  },
  "import.errorUnsupported": {
    fr: "Format non pris en charge{ext}. Formats acceptés : {list}.",
    en: "Unsupported format{ext}. Accepted formats: {list}.",
  },
  "import.preview": { fr: "Pré-écoute", en: "Preview" },
  "import.start": { fr: "Début", en: "Start" },
  "import.end": { fr: "Fin", en: "End" },
  "import.section": {
    fr: "Section : {a} → {b} ({d} s traitées)",
    en: "Section: {a} → {b} ({d}s processed)",
  },
  "import.wholeFile": { fr: "Tout le fichier", en: "Whole file" },
  "import.existingTitle": {
    fr: "Ce fichier a déjà été analysé",
    en: "This file has already been analyzed",
  },
  "import.existingResults": {
    fr: "({n} résultats)",
    en: "({n} results)",
  },
  "import.existingLatest": {
    fr: "Plus récent :",
    en: "Most recent:",
  },
  "import.forced": {
    fr: "Nouvelle analyse forcée — transcription + résumé recalculés ; les résultats existants restent dans l'historique.",
    en: "Forced new analysis — transcription + summary recomputed; existing results remain in the history.",
  },
  "import.existingNote": {
    fr: "Le résumé seul est recalculé (LLM) avec le contexte choisi ci-dessous ; la transcription stockée est réutilisée, pas de re-transcription.",
    en: "Only the summary is recomputed (LLM) with the context chosen below; the stored transcription is reused, no re-transcription.",
  },
  "import.resumeNoAsr": {
    fr: "Résumer à nouveau sans re-transcrire",
    en: "Summarize again without re-transcribing",
  },
  "import.openExisting": {
    fr: "Ouvrir le résultat existant",
    en: "Open existing result",
  },
  "import.force": {
    fr: "Forcer une nouvelle analyse",
    en: "Force a new analysis",
  },
  "import.running": { fr: "En cours…", en: "Running…" },
  "import.contextLabel": {
    fr: "Contexte de résumé",
    en: "Summary context",
  },
  "import.contextDefault": {
    fr: "Contexte par défaut (rencontre)",
    en: "Default context (meeting)",
  },
  "import.contextCreate": {
    fr: "Créer un contexte",
    en: "Create a context",
  },
  "import.contextClose": {
    fr: "Fermer la création",
    en: "Close creation",
  },
  "import.contextCreateAndUse": {
    fr: "Créer et utiliser",
    en: "Create and use",
  },
  "import.contextManage": {
    fr: "Gérer les contextes",
    en: "Manage contexts",
  },
  "import.contextSelected": {
    fr: "« {name} » — {desc}",
    en: "\u201c{name}\u201d — {desc}",
  },
  "import.contextNone": {
    fr: "Aucun contexte : le prompt « rencontre » (Synthèse / Points clés / Décisions / Actions) est utilisé.",
    en: "No context: the meeting prompt (Summary / Key points / Decisions / Upcoming actions) is used.",
  },
  "import.contextNote": {
    fr: "Le contexte n'agit que sur le **résumé** (LLM) — la transcription reste fidèle à l'audio.",
    en: "The context only affects the **summary** (LLM) — the transcription stays faithful to the audio.",
  },
  "import.speakers": { fr: "Intervenants", en: "Speakers" },
  "import.speakersAuto": { fr: "auto (détecté)", en: "auto (detected)" },
  "import.run": { fr: "Lancer la synthèse", en: "Start synthesis" },
  "import.runningRun": { fr: "Synthèse en cours…", en: "Synthesis in progress…" },
  "import.hint": {
    fr: "Premier lancement : les modèles ASR/LLM doivent être en place (page « Configuration »).",
    en: "First run: the ASR/LLM models must be in place (Settings page).",
  },
  "import.filterAudio": { fr: "Audio", en: "Audio" },
  "import.filterVideo": { fr: "Vidéo", en: "Video" },
  "import.name": { fr: "Nom", en: "Name" },
  "import.instructions": { fr: "Instructions", en: "Instructions" },
  "import.namePh": {
    fr: "ex. Rapport de contrôle qualité",
    en: "e.g. Quality control report",
  },
  "import.instructionsPh": {
    fr: "Instructions pour le résumé — la transcription reste identique",
    en: "Instructions for the summary — the transcription stays identical",
  },

  // ── Historique ──
  "history.title": { fr: "Historique", en: "History" },
  "history.intro": {
    fr: "Traitements conservés localement (SQLite), groupés par fichier : même transcription, une ligne par variante de résumé (contexte + date). Glissez une ligne (ou un en-tête de groupe) sur un dossier pour le ranger ; « Sans dossier » le sort.",
    en: "Processing kept locally (SQLite), grouped by file: same transcription, one row per summary variant (context + date). Drag a row (or a group header) onto a folder to file it; « No folder » takes it out.",
  },
  "history.folders": { fr: "Dossiers", en: "Folders" },
  "history.newFolderPh": { fr: "Nouveau dossier…", en: "New folder…" },
  "history.create": { fr: "Créer", en: "Create" },
  "history.deleteFolderTitle": {
    fr: "Supprimer le dossier",
    en: "Delete folder",
  },
  "history.deleteFolderBtn": { fr: "Suppr.", en: "Del." },
  "history.dragHint": {
    fr: "Glissez une ligne (un résumé) ou un en-tête de groupe (tous les résumés d'un fichier) sur un dossier pour le ranger ; « Sans dossier » pour le sortir.",
    en: "Drag a row (a summary) or a group header (all summaries of a file) onto a folder to file it; « No folder » to take it out.",
  },
  "history.viewNone": {
    fr: "Voir « Sans dossier »",
    en: "View « No folder »",
  },
  "history.search": { fr: "Recherche", en: "Search" },
  "history.searchPh": {
    fr: "fichier, transcription, résumé…",
    en: "file, transcription, summary…",
  },
  "history.searchGlobal": {
    fr: "Recherche dans tout l'historique (tous dossiers).",
    en: "Search across the whole history (all folders).",
  },
  "history.noResults": { fr: "Aucun résultat.", en: "No results." },
  "history.noResultsNone": {
    fr: "Aucun résultat sans dossier.",
    en: "No results in No folder.",
  },
  "history.noResultsIn": {
    fr: "Aucun résultat dans « {name} ».",
    en: "No results in \u201c{name}\u201d.",
  },
  "history.sharedGroup": { fr: "Groupe partagé…", en: "Shared group…" },
  "history.fileAllTitle": {
    fr: "Ranger tous les résumés de ce fichier",
    en: "File all summaries of this file",
  },
  "history.fileOneTitle": {
    fr: "Ranger dans un dossier",
    en: "File into a folder",
  },
  "history.noSummary": { fr: "Aucun résumé.", en: "No summary." },
  "history.deleteTitle": {
    fr: "Supprimer de l'historique",
    en: "Delete from history",
  },
  "history.deleteMsg": {
    fr: "Supprimer « {file} » de l'historique ?",
    en: "Delete \u201c{file}\u201d from the history?",
  },
  "history.folderDeleteMsg": {
    fr: "Supprimer le dossier « {name} » ? Ses résultats repassent « Sans dossier » (jamais supprimés).",
    en: "Delete the \u201c{name}\u201d folder? Its results go back to « No folder » (never deleted).",
  },
  "history.ghostGroup": {
    fr: "Groupe · {file} ({n} {unit})",
    en: "Group · {file} ({n} {unit})",
  },

  // ── Résultat ──
  "result.tabSummary": { fr: "Résumé", en: "Summary" },
  "result.tabTranscription": {
    fr: "Transcription",
    en: "Transcript",
  },
  "result.exportPick": { fr: "Exporter…", en: "Export…" },
  "result.exportTrTxt": {
    fr: "Transcription .txt",
    en: "Transcript .txt",
  },
  "result.exportTrMd": { fr: "Transcription .md", en: "Transcript .md" },
  "result.exportTrSrt": { fr: "Transcription .srt", en: "Transcript .srt" },
  "result.exportUnavailable": {
    fr: " (indisponible)",
    en: " (unavailable)",
  },
  "result.exportSuMd": { fr: "Résumé .md", en: "Summary .md" },
  "result.exportSuTxt": { fr: "Résumé .txt", en: "Summary .txt" },
  "result.exportPkg": {
    fr: "Package complet .json",
    en: "Complete package .json",
  },
  "result.exportSrtErr": {
    fr: "Export SRT indisponible — cet enregistrement ne porte pas de segments (ligne antérieure à la migration).",
    en: "SRT export unavailable — this record has no segments (pre-migration row).",
  },
  "result.playerMissing": {
    fr: "Média source indisponible (fichier déplacé ou supprimé ?) — lecture impossible.",
    en: "Source media unavailable (file moved or deleted?) — cannot play.",
  },
  "result.resumeIntro": {
    fr: "Relancer le résumé — LLM seul, transcription conservée",
    en: "Restart the summary — LLM only, transcription kept",
  },
  "result.resumeCurrentCtx": {
    fr: "contexte actuel : ",
    en: "current context: ",
  },
  "result.resumeButton": {
    fr: "Relancer le résumé",
    en: "Restart the summary",
  },
  "result.resumeRunning": {
    fr: "Résumé en cours…",
    en: "Summarizing…",
  },
  "result.filing": { fr: "Rangement", en: "Filing" },
  "result.summaryUnavailable": {
    fr: "Résumé indisponible.",
    en: "Summary unavailable.",
  },
  "result.summariesTitle": {
    fr: "Résumés de ce fichier ({n})",
    en: "Summaries of this file ({n})",
  },
  "result.badgeCurrent": { fr: "affiché", en: "shown" },
  "result.deleteTitle": {
    fr: "Supprimer le résumé",
    en: "Delete summary",
  },
  "result.deleteMsg": {
    fr: "Supprimer le résumé « {name} » ?",
    en: "Delete the \u201c{name}\u201d summary?",
  },
  "result.metaPrefix": { fr: "Résumé : ", en: "Summary: " },
  "result.metaModels": {
    fr: "ASR : {asr} · LLM : {llm} · Device : {device}",
    en: "ASR: {asr} · LLM: {llm} · Device: {device}",
  },
  "result.metaMedia": { fr: "{n} s de média", en: "{n}s of media" },
  "result.metaSectionTitle": {
    fr: "Section traitée — les segments sont décalés du début de section pour rester alignés sur le fichier source",
    en: "Processed section — segments are offset from the section start to stay aligned with the source file",
  },
  "result.metaSection": {
    fr: "section {a} → {b}",
    en: "section {a} → {b}",
  },
  "result.metaWhole": { fr: "fichier complet", en: "whole file" },
  "result.segmentsNone": { fr: "Aucun segment.", en: "No segments." },
  "result.playFromSegment": {
    fr: "Jouer à partir de ce segment",
    en: "Play from this segment",
  },

  // ── Contextes ──
  "contexts.title": {
    fr: "Contextes de prompt",
    en: "Prompt contexts",
  },
  "contexts.intro": {
    fr: "Chaque contexte oriente le **résumé** uniquement : il est injecté dans le prompt LLM. La transcription (ASR) n'est jamais modifiée — elle reste fidèle à l'audio. À l'import, choisissez-le avant de lancer la synthèse — les favoris (★) restent épinglés en tête de liste.",
    en: "Each context only steers the **summary**: it is injected into the LLM prompt. The transcription (ASR) is never modified — it stays faithful to the audio. At import, choose it before starting the synthesis — favorites (★) stay pinned at the top of the list.",
  },
  "contexts.formNew": { fr: "Nouveau contexte", en: "New context" },
  "contexts.formEdit": {
    fr: "Modifier le contexte",
    en: "Edit context",
  },
  "contexts.instructionsPh": {
    fr: "ex. Produis un rapport : constats verbatim, non-conformités, actions correctives. N'invente aucune mesure ; « rien à signaler » est accepté.",
    en: "e.g. Produce a report: verbatim findings, nonconformities, corrective actions. Invent nothing; \u201cnothing to report\u201d is accepted.",
  },
  "contexts.formCreate": { fr: "Créer le contexte", en: "Create context" },
  "contexts.formSave": {
    fr: "Enregistrer les modifications",
    en: "Save changes",
  },
  "contexts.empty": {
    fr: "Aucun contexte pour l'instant.",
    en: "No contexts yet.",
  },
  "contexts.favAdd": { fr: "Ajouter aux favoris", en: "Add to favorites" },
  "contexts.favRemove": {
    fr: "Retirer des favoris",
    en: "Remove from favorites",
  },
  "contexts.edit": { fr: "Modifier", en: "Edit" },
  "contexts.deleteTitle": {
    fr: "Supprimer le contexte",
    en: "Delete context",
  },
  "contexts.deleteMsg": {
    fr: "Supprimer le contexte « {name} » ?",
    en: "Delete the \u201c{name}\u201d context?",
  },

  // ── Configuration ──
  "settings.title": { fr: "Configuration", en: "Settings" },
  "settings.intro": {
    fr: "Les modèles sont stockés localement, téléchargement opt-in. Hors ligne : déposez les fichiers GGUF/.bin à la main dans le dossier models/ de l'app.",
    en: "Models are stored locally, opt-in download. Offline: drop the GGUF/.bin files manually into the app's models/ folder.",
  },
  "settings.asr": {
    fr: "ASR — transcription (whisper.cpp)",
    en: "ASR — transcription (whisper.cpp)",
  },
  "settings.llm": { fr: "LLM — résumé (llama.cpp)", en: "LLM — summary (llama.cpp)" },
  "settings.diar": {
    fr: "Intervenants — séparation",
    en: "Speakers — separation",
  },
  "settings.diarIntro": {
    fr: "Qui a parlé quand : un intervenant par segment. Le modèle d'embeddings est au format ONNX ; sans lui, la séparation se désactive d'elle-même (dégradation gracie).",
    en: "Who spoke when: one speaker per segment. The embeddings model is ONNX; without it, separation switches itself off (graceful degradation).",
  },
  "settings.diarCheck": {
    fr: "Séparer les intervenants",
    en: "Separate the speakers",
  },
  "settings.diarNote": {
    fr: "Le nombre d'intervenants (auto / N) est demandé au moment de la transcription (page d'import), pas réglé ici.",
    en: "The number of speakers (auto / N) is asked at transcription time (import page), not set here.",
  },
  "settings.general": { fr: "Général", en: "General" },
  "settings.language": { fr: "Langue", en: "Language" },
  "settings.auto": { fr: "auto", en: "auto" },
  "settings.french": { fr: "français", en: "French" },
  "settings.english": { fr: "anglais", en: "English" },
  "settings.temperature": {
    fr: "Température LLM ({v})",
    en: "LLM temperature ({v})",
  },
  "settings.temperatureNote": {
    fr: "Plus c'est haut, plus le résumé varie (risque de répétitions) ; plus c'est bas, plus il est stable et factuel.",
    en: "The higher it is, the more the summary varies (risk of repetitions); the lower it is, the more stable and factual it is.",
  },
  "settings.profile": { fr: "Profil", en: "Profile" },
  "settings.profileLight": { fr: "Léger — 8 Go", en: "Light — 8 GB" },
  "settings.profileBalanced": {
    fr: "Équilibré — 16 Go",
    en: "Balanced — 16 GB",
  },
  "settings.profilePower": {
    fr: "Puissant — 32 Go / GPU",
    en: "Powerful — 32 GB / GPU",
  },
  "settings.profileNote": {
    fr: "Configuration conseillée selon la RAM de la machine — indicatif : ne modifie pas les modèles choisis ci-dessus.",
    en: "Suggested configuration based on the machine's RAM — indicative: does not change the models chosen above.",
  },
  "settings.accel": { fr: "Accélération", en: "Acceleration" },
  "settings.gpu": {
    fr: "Utiliser le GPU s'il en existe un (sinon bascule automatique sur CPU)",
    en: "Use the GPU if available (otherwise automatic fallback to CPU)",
  },
  "settings.devices": {
    fr: "Devices détectés : {list}",
    en: "Detected devices: {list}",
  },
  "settings.noDevice": { fr: "aucun", en: "none" },
  "settings.noGpu": {
    fr: "Aucun GPU détecté : chaque pipeline basculera sur le CPU (build CPU-only ou machine sans GPU — C3 « GPU optionnel, CPU viable »).",
    en: "No GPU detected: every pipeline will fall back to the CPU (CPU-only build or GPU-less machine — C3 « GPU optional, CPU viable »).",
  },
  "settings.advanced": { fr: "Mode avancé", en: "Advanced mode" },
  "settings.advancedIntro": {
    fr: "Options pour aller plus loin — à vos risques et à vos responsabilités : le 100 % local reste la valeur par défaut.",
    en: "Options to go further — at your own risk and responsibility: 100% local remains the default.",
  },
  "settings.provCheck": {
    fr: "Résumer via un provider LLM distant (OpenAI-compatible)",
    en: "Summarize via a remote LLM provider (OpenAI-compatible)",
  },
  "settings.baseUrl": { fr: "Base URL", en: "Base URL" },
  "settings.baseUrlPrefix": {
    fr: "La requête part sur ",
    en: "The request goes to ",
  },
  "settings.baseUrlSuffix": {
    fr: " — Ollama (/v1), llama-server, vLLM, LM Studio…",
    en: " — Ollama (/v1), llama-server, vLLM, LM Studio…",
  },
  "settings.provModel": {
    fr: "Modèle (côté provider)",
    en: "Model (on the provider side)",
  },
  "settings.apiKey": { fr: "Clé API (facultatif)", en: "API key (optional)" },
  "settings.provWarning": {
    fr: "Attention : le prompt et le résumé transitent sur le réseau — le 100 % local est désactivé tant que ce mode est actif. C'est le provider (pas le LLM local choisi ci-dessus) qui produit le résumé.",
    en: "Warning: the prompt and the summary go over the network — 100% local is disabled while this mode is active. The provider (not the local LLM chosen above) produces the summary.",
  },
  "settings.customModel": {
    fr: "Télécharger un modèle hors catalogue (URL)",
    en: "Download an out-of-catalog model (URL)",
  },
  "settings.customModelIntro": {
    fr: "Un modèle autre que ceux conseillés : l'URL du fichier (GGUF / .bin / .onnx) — il sera enregistré au sélecteur ci-dessus et sélectionnable.",
    en: "A model other than the recommended ones: the file URL (GGUF / .bin / .onnx) — it will be registered in the selector above and selectable.",
  },
  "settings.type": { fr: "Type", en: "Type" },
  "settings.typeLlm": { fr: "LLM (GGUF)", en: "LLM (GGUF)" },
  "settings.typeAsr": { fr: "ASR (whisper .bin)", en: "ASR (whisper .bin)" },
  "settings.typeDiar": { fr: "Intervenant (ONNX)", en: "Speaker (ONNX)" },
  "settings.id": { fr: "Identifiant", en: "ID" },
  "settings.idPh": { fr: "mon-modele", en: "my-model" },
  "settings.name": { fr: "Nom", en: "Name" },
  "settings.namePh": { fr: "Mon modèle 7B", en: "My 7B model" },
  "settings.size": { fr: "Taille (Mo)", en: "Size (MB)" },
  "settings.url": { fr: "URL", en: "URL" },
  "settings.urlPh": {
    fr: "https://huggingface.co/…/resolve/main/modèle.gguf",
    en: "https://huggingface.co/…/resolve/main/model.gguf",
  },
  "settings.download": {
    fr: "Télécharger ({size} Mo)",
    en: "Download ({size} MB)",
  },
  "settings.dlProgress": { fr: "{a} / {b} Mo", en: "{a} / {b} MB" },
  "settings.dlReceived": { fr: "{a} Mo reçus", en: "{a} MB received" },
  "settings.downloading": {
    fr: "Téléchargement…",
    en: "Downloading…",
  },
  "settings.dlAndSave": {
    fr: "Télécharger et enregistrer",
    en: "Download and save",
  },
  "settings.deleteModel": {
    fr: "Supprimer le modèle",
    en: "Delete model",
  },
  "settings.deleteModelMsg": {
    fr: "Supprimer « {name} » de models/ ?",
    en: "Delete \u201c{name}\u201d from models/?",
  },
};

export type MsgKey = keyof typeof MSG;

type Vars = Record<string, string | number>;

/** Traduit une clé (tokens `{nom}` remplacés par `vars`). */
export type T = (key: MsgKey, vars?: Vars) => string;

export function makeT(lang: UiLang): T {
  return (key, vars) => {
    let s: string = MSG[key][lang];
    if (vars) {
      for (const [k, v] of Object.entries(vars)) {
        s = s.split(`{${k}}`).join(String(v));
      }
    }
    return s;
  };
}

// Contexte React : `App` fournit la `t` courante (issue de
// `config.language`) ; les composants l'obtiennent via `useT()`.
const fallback: T = (k) => MSG[k].fr;
export const I18nContext = createContext<T>(fallback);

export function useT(): T {
  return useContext(I18nContext);
}
