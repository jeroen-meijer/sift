import { PulseIcon } from "@phosphor-icons/react";
import { memo } from "react";
import { useTranslation } from "react-i18next";
import { formatCount } from "../lib/format";
import { analysisStore } from "../lib/liveStores";
import { useStoreSelector } from "../lib/store";

export type { AnalysisBar } from "../lib/liveStores";

export const StatusBar = memo(function StatusBar({ fileCount, compact = false }: { fileCount: number; compact?: boolean }) {
  const { t } = useTranslation("common");
  const work = useStoreSelector(analysisStore, (state) => state.bar);
  if (compact && !work) return null;
  const label = work ? t("statusBar.analyzing") : t("statusBar.indexed");
  const detail = work
    ? work.total > 0
      ? t("statusBar.processingProgress", { done: formatCount(work.done), total: formatCount(work.total) })
      : t("statusBar.processingCount", { done: formatCount(work.done) })
    : t("statusBar.samples", { count: fileCount });
  return (
    <div className={`statusbar${compact ? " statusbar-compact" : ""}`}>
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
