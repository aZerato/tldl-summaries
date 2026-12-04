import { useEffect } from "react";
import { useT } from "../i18n";

interface Props {
  /** Dialog title (e.g. « Supprimer de l'historique »). */
  title: string;
  /** What is about to be deleted. */
  message: string;
  /** Confirm button label (default « Supprimer » / « Delete »). */
  confirmLabel?: string;
  /** Runs the deletion (the dialog is closed by the caller). */
  onConfirm: () => void;
  /** Closes without deleting (Cancel / Escape / click on the backdrop). */
  onCancel: () => void;
}

/** In-app confirmation dialog (deletions) — replaces the native `confirm`
 *  (not reliable under the Tauri 2 webview) with a dialog in the app's
 *  theme. Escape and click on the backdrop close without confirming;
 *  initial focus is on « Annuler » (the safe default option). */
export default function ConfirmDialog({
  title,
  message,
  confirmLabel,
  onConfirm,
  onCancel,
}: Props) {
  const t = useT();
  // Escape = Cancel.
  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (e.key === "Escape") onCancel();
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onCancel]);

  return (
    <div
      className="confirm-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label={title}
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onCancel();
      }}
    >
      <div className="confirm-card">
        <h3>{title}</h3>
        <p>{message}</p>
        <div className="row">
          <button className="btn" autoFocus onClick={onCancel}>
            {t("common.cancel")}
          </button>
          <button className="btn danger" onClick={onConfirm}>
            {confirmLabel ?? t("common.delete")}
          </button>
        </div>
      </div>
    </div>
  );
}
