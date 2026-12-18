import type { MsgKey } from "../i18n";
import { useT } from "../i18n";
import type { Progress } from "../types";

const STEPS: Record<string, MsgKey> = {
  probe: "progress.probe",
  convert: "progress.convert",
  asr: "progress.asr",
  diar: "progress.diar",
  llm: "progress.llm",
  done: "progress.done",
};

export default function Progress({ progress }: { progress: Progress }) {
  const t = useT();
  const pct =
    progress.total > 0
      ? Math.min(100, Math.max(0, (progress.position / progress.total) * 100))
      : 0;
  const labelKey = STEPS[progress.step];
  return (
    <div className="progress">
      <div className="progress-label">
        {labelKey ? t(labelKey) : progress.step}
      </div>
      <div className="progress-bar">
        <div style={{ width: `${pct}%` }} />
      </div>
    </div>
  );
}
