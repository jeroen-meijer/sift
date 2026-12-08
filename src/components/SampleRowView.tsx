import { PauseIcon, WarningCircleIcon } from "@phosphor-icons/react";
import { memo, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import type { TableColumn } from "../lib/columnWidths";
import { formatShortDate, formatTime, splitFilename } from "../lib/format";
import type { SampleRow } from "../lib/ipc";
import { analysisStore } from "../lib/liveStores";
import type { OmniKey } from "../lib/omni";
import { bpmMatchBadge, keyMatchIsRelativeOnly } from "../lib/omniMatch";
import { highlightRanges } from "../lib/searchHighlight";
import { useStoreSelector } from "../lib/store";
import { TagPill } from "../ui/TagPill";
import { RowPlayIcon, RowSpliceIcon, RowStarIcon } from "./RowIcons";
import { RowWaveform } from "./RowWaveform";

const MISSING_VALUE = "-";

function highlight(name: string, query: string): ReactNode {
  const ranges = highlightRanges(name, query);
  if (ranges.length === 0) return name;
  const parts: ReactNode[] = [];
  let at = 0;
  for (const [start, end] of ranges) {
    if (start > at) parts.push(name.slice(at, start));
    parts.push(<mark key={start}>{name.slice(start, end)}</mark>);
    at = end;
  }
  if (at < name.length) parts.push(name.slice(at));
  return <>{parts}</>;
}

export interface SampleRowHandlers {
  onPlay: (sample: SampleRow) => void;
  onSelect: (sample: SampleRow, e: React.MouseEvent) => void;
  onToggleFavorite: (id: number, favorite: boolean) => void;
  onOpenMenu: (sample: SampleRow, e: React.MouseEvent) => void;
  onDragStart: (sample: SampleRow, e: React.DragEvent) => void;
  onHover: (sample: SampleRow) => void;
  onScrub: (sample: SampleRow, fraction: number) => void;
}

interface Props {
  sample: SampleRow;
  index: number;
  /** `virtual.start` from the virtualizer. */
  top: number;
  template: string;
  columns: readonly TableColumn[];
  narrow: boolean;
  selected: boolean;
  playing: boolean;
  playheadActive: boolean;
  colored: boolean;
  highlightText: string;
  bpmFilter?: { min: number | null; max: number | null; halfDouble: boolean } | undefined;
  keyFilter?: { key: OmniKey | null; relative: boolean } | undefined;
  /** Row waveform canvas width in CSS px. */
  waveWidth: number;
  handlers: SampleRowHandlers;
}

/**
 * One table row. Memoized: a row re-renders only when its own sample, its
 * selected/playing flags, or its analyzing flag (from `analysisStore`) change.
 */
export const SampleRowView = memo(function SampleRowView({
  sample,
  index,
  top,
  template,
  columns,
  selected,
  narrow,
  playing,
  playheadActive,
  colored,
  highlightText,
  bpmFilter,
  keyFilter,
  waveWidth,
  handlers,
}: Props) {
  const { t } = useTranslation("common");
  const analyzing = useStoreSelector(analysisStore, (s) => s.activeIds.has(sample.id));
  const bpmBadge = bpmMatchBadge(
    sample.bpm,
    bpmFilter?.min ?? null,
    bpmFilter?.max ?? null,
    bpmFilter?.halfDouble ?? false,
  );
  const showRel = keyMatchIsRelativeOnly(
    sample.key_name,
    keyFilter?.key ?? null,
    keyFilter?.relative ?? false,
  );

  const renderCell = (column: TableColumn) => {
    switch (column) {
      case "name": {
        const { base, ext } = splitFilename(sample.filename);
        return (
          <div key={column} className="col name" data-col={column} title={sample.path}>
            {sample.missing ? (
              <WarningCircleIcon size={11} weight="fill" className="row-missing-icon" />
            ) : sample.availability === "cloud" ? (
              <span className="row-cloud-badge" title={t("statusBar.onlineOnly")}>
                {t("statusBar.onlineOnly")}
              </span>
            ) : null}
            <span className="row-name-stack"><span className="name-text">
              {highlight(base, highlightText)}
              {ext ? <span className="name-ext">{ext}</span> : null}
            </span>
            {narrow ? <small>{[sample.parent_path.split(/[\\/]/).at(-1), sample.bpm != null ? `${String(Math.round(sample.bpm))} BPM` : null, sample.key_name].filter(Boolean).join(", ")}</small> : null}
            </span>
          </div>
        );
      }
      case "duration":
        return <div key={column} className="col mono-cell" data-col={column}>{sample.duration_ms == null ? MISSING_VALUE : formatTime(sample.duration_ms / 1000)}</div>;
      case "folder":
        return <div key={column} className="col" data-col={column} title={sample.parent_path}>{sample.parent_path.split(/[\\/]/).at(-1)}</div>;
      case "source":
        return (
          <div key={column} className="col source" data-col={column}>
            {sample.catalog_source === "splice" ? <RowSpliceIcon size={16} /> : null}
          </div>
        );
      case "type":
        return (
          <div key={column} className="col type" data-col={column}>
            {sample.missing ? "" : (sample.sample_type ?? "")}
          </div>
        );
      case "bpm":
        return (
          <div key={column} className="col mono-cell" data-col={column}>
            {sample.bpm == null ? (
              MISSING_VALUE
            ) : (
              <>
                {Math.round(sample.bpm)}
                {bpmBadge ? <span className="cell-badge">{bpmBadge}</span> : null}
              </>
            )}
          </div>
        );
      case "key":
        return (
          <div key={column} className="col mono-cell" data-col={column}>
            {sample.key_name == null ? (
              MISSING_VALUE
            ) : (
              <>
                {sample.key_name}
                {showRel ? <span className="cell-badge">{t("omni.relBadge")}</span> : null}
              </>
            )}
          </div>
        );
      case "date_added":
        return (
          <div key={column} className="col mono-cell" data-col={column}>
            {formatShortDate(sample.date_added_ms) ?? MISSING_VALUE}
          </div>
        );
      case "date_created":
        return (
          <div key={column} className="col mono-cell" data-col={column}>
            {formatShortDate(sample.date_created_ms) ?? MISSING_VALUE}
          </div>
        );
      case "wave":
        return (
          <div key={column} className="col wave" data-col={column}>
            <RowWaveform
              sampleId={sample.id}
              missing={sample.missing}
              availability={sample.availability}
              analyzing={analyzing}
              selected={selected}
              colored={colored}
              playing={playheadActive}
              durationMs={sample.duration_ms ?? 0}
              width={waveWidth}
              onScrub={(fraction) => {
                handlers.onScrub(sample, fraction);
              }}
            />
          </div>
        );
      case "tags":
        return (
          <div key={column} className="col tags" data-col={column}>
            {analyzing ? (
              <span className="analyzing-label">{t("statusBar.analyzing")}</span>
            ) : (
              sample.tags.map((tag) => <TagPill key={tag.id} path={tag.path} color={tag.color} />)
            )}
          </div>
        );
    }
  };

  return (
    <div
      data-index={index}
      data-sample-id={sample.id}
      role="option"
      className={`sample-row${selected ? " selected" : ""}${sample.missing ? " missing" : ""}`}
      aria-selected={selected}
      style={{
        gridTemplateColumns: template,
        transform: `translateY(${String(top)}px)`,
      }}
      draggable={!sample.missing}
      onDragStart={(e) => {
        handlers.onDragStart(sample, e);
      }}
      onClick={(e) => {
        handlers.onSelect(sample, e);
      }}
      onMouseEnter={() => {
        handlers.onHover(sample);
      }}
      onContextMenu={(e) => {
        handlers.onOpenMenu(sample, e);
      }}
    >
      <button type="button" className="col row-play" tabIndex={-1}
        aria-label={t(playing ? "row.pause" : "row.play", { filename: sample.filename })}
        disabled={sample.availability !== "local" || sample.missing}
        onClick={(event) => { event.stopPropagation(); handlers.onPlay(sample); }}>
        {playing ? <PauseIcon size={14} /> : <RowPlayIcon size={13} className="row-play-icon" />}
      </button>
      {columns.map((column) => renderCell(column))}
      <button type="button" className="col fav" tabIndex={-1}
        aria-label={sample.favorite ? t("menu.unfavorite") : t("menu.favorite")} aria-pressed={sample.favorite}
        onClick={(event) => { event.stopPropagation(); handlers.onToggleFavorite(sample.id, !sample.favorite); }}>
        <RowStarIcon size={14} filled={sample.favorite} className="fav-star" />
      </button>
    </div>
  );
});
