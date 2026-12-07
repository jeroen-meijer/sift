import { PulseIcon } from "@phosphor-icons/react";
import { memo } from "react";
import { useTranslation } from "react-i18next";
import { formatCount } from "../lib/format";
import { analysisStore } from "../lib/liveStores";
import { useStoreSelector } from "../lib/store";

export type { AnalysisBar } from "../lib/liveStores";

export const StatusBar = memo(function StatusBar({ fileCount, waiting, compact = false }: { fileCount: number; waiting: number; compact?: boolean }) {
  const { t } = useTranslation("common");
  const work = useStoreSelector(analysisStore, (state) => state.bar);
  if (compact && !work && waiting === 0) return null;
  const label = t(work?.completed ? "statusBar.completed" : work?.total === 0 ? "statusBar.scanning"
    : work ? "statusBar.processing" : waiting > 0 ? "statusBar.waiting" : "statusBar.indexed");
  const count = waiting || fileCount;
  const detail = work
    ? work.total > 0
      ? t("statusBar.processingProgress", { done: formatCount(work.done), total: formatCount(work.total) })
      : t("statusBar.processingCount", { done: formatCount(work.done) })
    : t(waiting ? "statusBar.waitingFiles" : "statusBar.samples", { count, formatted: formatCount(count) });
  return (
    <div className={`statusbar${compact ? " statusbar-compact" : ""}${work ? " statusbar-working" : ""}`}>
      <PulseIcon size={16} aria-hidden />
      <div className="statusbar-copy">
        <span role="status">{label}</span>
        <span className="statusbar-hint">{detail}</span>
      </div>
      {work ? (
        <progress className="statusbar-bar" aria-label={label}
          {...(work.total > 0 ? { max: work.total, value: Math.min(work.done, work.total) } : {})} />
      ) : null}
    </div>
  );
});
