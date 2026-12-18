import { useT } from "../i18n";
import type { Segment } from "../types";

interface Props {
  segments: Segment[];
  /** F13: play of the segment (seek + play) — if absent, not clickable. */
  onSeek?: (t: number) => void;
  /** F13: index of the segment currently playing (-1 = none). */
  activeIndex?: number;
}

function fmt(secs: number): string {
  const m = Math.floor(secs / 60);
  const s = Math.floor(secs % 60);
  return `${m}:${s.toString().padStart(2, "0")}`;
}

export default function SegmentList({
  segments,
  onSeek,
  activeIndex = -1,
}: Props) {
  const t = useT();
  if (segments.length === 0) return <p className="muted">{t("result.segmentsNone")}</p>;
  const interactive = onSeek !== undefined;
  // F9: one tint per speaker (along the transcription).
  const colorOf = new Map<string, string>();
  for (const s of segments) {
    if (s.speaker && !colorOf.has(s.speaker)) {
      colorOf.set(
        s.speaker,
        `var(--spk-${colorOf.size % 4})`,
      );
    }
  }
  return (
    <ul className="segments">
      {segments.map((s, i) => (
        <li
          key={i}
          className={
            [
              "segment",
              interactive ? "clickable" : "",
              i === activeIndex ? "active" : "",
            ]
              .filter(Boolean)
              .join(" ")
          }
          role={interactive ? "button" : undefined}
          tabIndex={interactive ? 0 : undefined}
          title={interactive ? t("result.playFromSegment") : undefined}
          onClick={interactive ? () => onSeek(s.start) : undefined}
          onKeyDown={
            interactive
              ? (e) => {
                  if (e.key === "Enter") onSeek(s.start);
                }
              : undefined
          }
        >
          <span className="segment-time">{fmt(s.start)}</span>
          {s.speaker && (
            <span
              className="segment-speaker"
              style={{ color: colorOf.get(s.speaker) }}
            >
              {s.speaker}
            </span>
          )}
          <span>{s.text}</span>
        </li>
      ))}
    </ul>
  );
}
