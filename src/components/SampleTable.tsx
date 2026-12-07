import { minimumTableWidth } from "../lib/columnWidths";
import { CheckIcon } from "@phosphor-icons/react";
import { Menu } from "../ui/Menu";
import { OPTIONAL_COLUMNS } from "../lib/omni";
import { useVirtualizer } from "@tanstack/react-virtual";
import {
  CaretDownIcon,
  CaretUpIcon,
  CircleNotchIcon,
  MagnifyingGlassIcon,
} from "@phosphor-icons/react";
import { memo, useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import {
  clampColumnWidth,
  columnGridTemplate,
  DEFAULT_COLUMN_WIDTHS,
  isResizableColumn,
  type ColumnWidths,
  type ResizableColumn,
  type TableColumn,
  type TrackWidths,
} from "../lib/columnWidths";
import {
  dropIndexFromClientX,
  mergeColumnOrder,
  reorderByVisibleDrop,
  visibleOrderedColumns,
} from "../lib/columnOrder";
import {
  measureAllColLefts,
  measureColRects,
  playColumnFlip,
} from "../lib/flipColumns";
import { formatCount } from "../lib/format";
import type { SampleRow, SortColumn, SortDirection } from "../lib/ipc";
import type { OmniKey, OptionalColumn } from "../lib/omni";
import { isProfileOn, profileMark, useRenderTiming } from "../lib/profile";

/** Exposed so LibraryView can keep arrow-key selection on screen. */
export interface SampleTableScrollApi {
  scrollToIndex: (index: number) => void;
}
import { peaksQueueSnapshot, requestVisible } from "../lib/rowPeaks";
import { assignSlots, emptySlots, type SlotState } from "../lib/rowSlots";
import { useStableCallback } from "../lib/useStableCallback";
import { SampleRowView, type SampleRowHandlers } from "./SampleRowView";

const narrowTable = "(max-width: 555px)";
function isNarrowTable(): boolean {
  return typeof window.matchMedia === "function" && window.matchMedia(narrowTable).matches;
}
function subscribeNarrowTable(notify: () => void): () => void {
  if (typeof window.matchMedia !== "function") return () => undefined;
  const match = window.matchMedia(narrowTable);
  match.addEventListener("change", notify);
  return () => { match.removeEventListener("change", notify); };
}

const ROW_HEIGHT = 35;
/**
 * Extra rows above/below the viewport so a normal flick does not outrun the
 * rendered rows. Paints are ~1 ms now, so a larger window is cheap.
 */
const ROW_OVERSCAN = 40;
/** Fetch peaks this many rows past the mounted window. */
const PEAK_PREFETCH_PAD = 12;
/** Matches `.sample-row .col.wave { padding: 0 14px 0 2px }`. */
const WAVE_PAD_X = 16;
const DEFAULT_WAVE_WIDTH = 120;
/** Movement past this (css px) turns a header press into a column reorder. */
const REORDER_THRESHOLD_PX = 5;

const SORTABLE = new Set<TableColumn>(["name", "type", "bpm", "key", "date_added", "date_created"]);

function ordersEqual(a: readonly TableColumn[], b: readonly TableColumn[]): boolean {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    if (a[i] !== b[i]) return false;
  }
  return true;
}

interface Props {
  samples: SampleRow[];
  indexedCount: number;
  /** True while the first (or empty) list query is in flight. */
  loading?: boolean;
  selectedIds: Set<number>;
  playingId: number | null;
  previewPlaying: boolean;
  coloredWaveforms: boolean;
  hiddenColumns: Set<OptionalColumn>;
  onToggleColumn?: (column: OptionalColumn) => void;
  columnWidths: ColumnWidths;
  columnOrder: TableColumn[];
  sortColumn: SortColumn;
  sortDirection: SortDirection;
  highlightText: string;
  /** Active BPM filter for ×2/÷2 badges. */
  bpmFilter?: { min: number | null; max: number | null; halfDouble: boolean };
  /** Active key filter for rel badges. */
  keyFilter?: { key: OmniKey | null; relative: boolean };
  hoverPreviewHeld: boolean;
  /** Imperative scroll API for arrow-key selection (virtualizer.scrollToIndex). */
  scrollApiRef?: RefObject<SampleTableScrollApi | null>;
  onSelect: (id: number, e: React.MouseEvent) => void;
  onHoverPreview: (id: number) => void;
  onToggleFavorite: (id: number, favorite: boolean) => void;
  onSort: (column: SortColumn) => void;
  onColumnWidthsChange: (widths: ColumnWidths) => void;
  onColumnOrderChange: (order: TableColumn[]) => void;
  onOpenMenu: (x: number, y: number, sample: SampleRow) => void;
  onDragSelected: () => void;
  onPlayRow?: (sample: SampleRow) => void;
  onScrubRow: (sample: SampleRow, fraction: number) => void;
}

export const SampleTable = memo(function SampleTable({
  samples,
  indexedCount,
  loading = false,
  selectedIds,
  playingId,
  previewPlaying,
  coloredWaveforms,
  hiddenColumns,
  onToggleColumn,
  columnWidths,
  columnOrder,
  sortColumn,
  sortDirection,
  highlightText,
  bpmFilter,
  keyFilter,
  hoverPreviewHeld,
  scrollApiRef,
  onSelect,
  onHoverPreview,
  onToggleFavorite,
  onSort,
  onColumnWidthsChange,
  onColumnOrderChange,
  onOpenMenu,
  onDragSelected,
  onScrubRow,
  onPlayRow,
}: Props) {
  const { t } = useTranslation("library");
  useRenderTiming("SampleTable");
  const tableRef = useRef<HTMLDivElement>(null);
  const [columnMenu, setColumnMenu] = useState<{ x: number; y: number } | null>(null);
  const headerRef = useRef<HTMLDivElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  const lastScrollAt = useRef(0);
  const lastScrollTop = useRef(0);
  const lastRangeKey = useRef("");
  const dragRef = useRef<{
    column: ResizableColumn;
    startX: number;
    startWidth: number;
    pointerId: number;
    baseline: TrackWidths;
    draft: TrackWidths | null;
    compact: boolean;
    fromLeft: boolean;
  } | null>(null);
  const reorderRef = useRef<{
    column: TableColumn;
    startX: number;
    active: boolean;
    pointerId: number;
    drop: number;
    visible: TableColumn[];
    rects: ReturnType<typeof measureColRects>;
  } | null>(null);
  const savedWidthsRef = useRef(columnWidths);
  savedWidthsRef.current = columnWidths;
  const orderRef = useRef(columnOrder);
  orderRef.current = columnOrder;
  const flipBeforeRef = useRef<Map<HTMLElement, number> | null>(null);

  const [draftWidths, setDraftWidths] = useState<TrackWidths | null>(null);
  const [dropLine, setDropLine] = useState<number | null>(null);
  const effectiveOrder = mergeColumnOrder(columnOrder);
  const narrow = useSyncExternalStore(subscribeNarrowTable, isNarrowTable);
  const layoutWidths: ColumnWidths = narrow ? columnWidths.compact ?? DEFAULT_COLUMN_WIDTHS : columnWidths;
  const columns = visibleOrderedColumns(effectiveOrder, hiddenColumns).filter((column) =>
    !narrow || (column !== "bpm" && column !== "key"));
  const effectiveWidths = draftWidths ?? layoutWidths;
  const minWidth = minimumTableWidth(columns, effectiveWidths);
  const showWaveforms = !hiddenColumns.has("wave");
  const orderKey = effectiveOrder.join(",");

  useLayoutEffect(() => {
    const body = scrollRef.current;
    const header = headerRef.current;
    if (!body || !header) return;
    const syncViewportWidth = () => { header.style.width = `${String(body.clientWidth)}px`; };
    const observer = new ResizeObserver(syncViewportWidth);
    observer.observe(body);
    syncViewportWidth();
    return () => { observer.disconnect(); };
  }, []);

  const virtualizer = useVirtualizer({
    count: samples.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: ROW_OVERSCAN,
  });

  useEffect(() => {
    if (!scrollApiRef) return;
    scrollApiRef.current = {
      scrollToIndex: (index: number) => {
        virtualizer.scrollToIndex(index, { align: "auto" });
      },
    };
    return () => {
      scrollApiRef.current = null;
    };
  }, [scrollApiRef, virtualizer]);

  const virtualItems = virtualizer.getVirtualItems();
  const rangeStart = virtualItems[0]?.index ?? 0;
  const rangeEnd = virtualItems.at(-1)?.index ?? -1;

  /* Pixel span covered by the rows of the last render (for fe.void_scroll). */
  const renderedSpan = useRef({ start: 0, end: 0 });
  useLayoutEffect(() => {
    renderedSpan.current = {
      start: virtualItems[0]?.start ?? 0,
      end: virtualItems.at(-1)?.end ?? 0,
    };
  });

  /* Profile scroll / void marks. Full rows always (lite mode delayed tags and
   * felt like pop-in). */
  const profileDetail = useRef("");
  profileDetail.current = `n=${String(samples.length)} waves=${String(showWaveforms)}`;
  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    let lastTop = el.scrollTop;
    let lastAt = performance.now();
    const onScroll = () => {
      if (!isProfileOn()) return;
      const now = performance.now();
      /* Rubber-band overscroll can be negative; voids use clamped top. */
      const top = Math.max(0, el.scrollTop);
      const rawTop = el.scrollTop;
      const dt = now - lastAt;
      const dy = rawTop - lastTop;
      lastAt = now;
      lastTop = rawTop;
      const speed = Math.abs(dy) / Math.max(1, dt);
      lastScrollAt.current = now;
      lastScrollTop.current = top;
      const span = renderedSpan.current;
      const bottom = top + el.clientHeight;
      const gap = Math.max(0, span.start - top) + Math.max(0, bottom - span.end);
      const q = peaksQueueSnapshot();
      profileMark(
        "fe.scroll",
        dt,
        `top=${top.toFixed(0)} dy=${dy.toFixed(0)} speed=${speed.toFixed(2)} gap=${gap.toFixed(0)} ${profileDetail.current} q_active=${String(q.active)} q_wait=${String(q.queued)}`,
      );
      if (gap > 0) {
        profileMark("fe.void_scroll", gap, `px top=${top.toFixed(0)} speed=${speed.toFixed(2)}`);
      }
    };
    el.addEventListener("scroll", onScroll, { passive: true });
    return () => {
      el.removeEventListener("scroll", onScroll);
    };
  }, []);

  useLayoutEffect(() => {
    if (!isProfileOn()) return;
    const key = `${String(rangeStart)}:${String(rangeEnd)}:${String(virtualItems.length)}`;
    if (key === lastRangeKey.current) return;
    lastRangeKey.current = key;
    const sinceScroll =
      lastScrollAt.current > 0 ? performance.now() - lastScrollAt.current : -1;
    const q = peaksQueueSnapshot();
    profileMark(
      "fe.virt_range",
      sinceScroll < 0 ? 0 : sinceScroll,
      `range=${String(rangeStart)}-${String(rangeEnd)} mounted=${String(virtualItems.length)} total_h=${String(virtualizer.getTotalSize())} n=${String(samples.length)} since_scroll_ms=${sinceScroll.toFixed(1)} q_wait=${String(q.queued)}`,
    );
  }, [rangeStart, rangeEnd, samples.length, virtualItems.length, virtualizer]);

  /* fe.void (profile builds): after each render, how many px of the visible
   * area have no rendered rows. Measures the "void" while scrolling. */
  useLayoutEffect(() => {
    if (!isProfileOn()) return;
    const el = scrollRef.current;
    const first = virtualItems[0];
    const last = virtualItems.at(-1);
    if (!el || !first || !last) return;
    const top = Math.max(0, el.scrollTop);
    const bottom = top + el.clientHeight;
    const gap = Math.max(0, first.start - top) + Math.max(0, bottom - last.end);
    if (gap > 0) {
      profileMark(
        "fe.void",
        gap,
        `px top=${top.toFixed(0)} view_h=${String(el.clientHeight)} rows=${String(first.start)}-${String(last.end)} range=${String(first.index)}-${String(last.index)}`,
      );
    }
  });

  /* Fetch peaks for the mounted window, also while scrolling. Each call
   * replaces the queue, so rows that scrolled past are dropped; a fetch is a
   * ~4 ms peakfile read off the main thread, so a flick wastes little. */
  useEffect(() => {
    if (!showWaveforms || samples.length === 0 || rangeEnd < rangeStart) return;
    const from = Math.max(0, rangeStart - PEAK_PREFETCH_PAD);
    const to = Math.min(samples.length - 1, rangeEnd + PEAK_PREFETCH_PAD);
    const ids: number[] = [];
    for (let index = from; index <= to; index++) {
      const sample = samples[index];
      if (sample && !sample.missing && sample.availability === "local") ids.push(sample.id);
    }
    requestVisible(ids);
  }, [showWaveforms, samples, rangeStart, rangeEnd]);

  /* One width measurement for every row canvas (rows never read layout). */
  const [waveWidth, setWaveWidth] = useState(DEFAULT_WAVE_WIDTH);
  useEffect(() => {
    const header = headerRef.current?.querySelector<HTMLElement>('[data-col="wave"]');
    if (!header) return;
    const observer = new ResizeObserver(([entry]) => {
      if (!entry) return;
      const next = Math.max(40, Math.round(entry.contentRect.width - WAVE_PAD_X));
      setWaveWidth((prev) => (prev === next ? prev : next));
    });
    observer.observe(header);
    return () => {
      observer.disconnect();
    };
  }, [showWaveforms, orderKey]);

  /* Recycle row DOM (and canvases) as rows scroll: see rowSlots.ts. */
  const slotsRef = useRef<SlotState>(emptySlots());
  const slots = assignSlots(
    slotsRef.current,
    virtualItems.map((v) => v.index),
  );
  slotsRef.current = slots;

  /* Stable handlers so memoized rows skip re-rendering. */
  const handleSelect = useStableCallback((sample: SampleRow, e: React.MouseEvent) => {
    onSelect(sample.id, e);
  });
  const handleToggleFavorite = useStableCallback((id: number, favorite: boolean) => {
    onToggleFavorite(id, favorite);
  });
  const handleOpenMenu = useStableCallback((sample: SampleRow, e: React.MouseEvent) => {
    e.preventDefault();
    if (!selectedIds.has(sample.id)) onSelect(sample.id, e);
    onOpenMenu(e.clientX, e.clientY, sample);
  });
  const handleDragStart = useStableCallback((sample: SampleRow, e: React.DragEvent) => {
    if (sample.missing) {
      e.preventDefault();
      return;
    }
    if (!selectedIds.has(sample.id)) onSelect(sample.id, e);
    e.dataTransfer.effectAllowed = "copy";
    e.dataTransfer.setData("text/plain", sample.path);
    onDragSelected();
  });
  const handleHover = useStableCallback((sample: SampleRow) => {
    if (hoverPreviewHeld && !sample.missing && sample.availability === "local") {
      onHoverPreview(sample.id);
    }
  });
  const handleScrub = useStableCallback((sample: SampleRow, fraction: number) => {
    onScrubRow(sample, fraction);
  });
  const handlePlay = useStableCallback((sample: SampleRow) => { onPlayRow?.(sample); });
  const rowHandlers = useMemo<SampleRowHandlers>(
    () => ({
      onSelect: handleSelect,
      onToggleFavorite: handleToggleFavorite,
      onOpenMenu: handleOpenMenu,
      onDragStart: handleDragStart,
      onHover: handleHover,
      onScrub: handleScrub,
      onPlay: handlePlay,
    }),
    [handleSelect, handleToggleFavorite, handleOpenMenu, handleDragStart, handleHover, handleScrub, handlePlay],
  );

  useLayoutEffect(() => {
    const root = tableRef.current;
    const before = flipBeforeRef.current;
    if (!root || !before) return;
    flipBeforeRef.current = null;
    playColumnFlip(root, before);
  }, [orderKey]);

  useEffect(() => {
    const onMove = (e: PointerEvent) => {
      const drag = dragRef.current;
      if (drag?.pointerId !== e.pointerId) return;
      const delta = e.clientX - drag.startX;
      const next = clampColumnWidth(drag.column, drag.startWidth + (drag.fromLeft ? -delta : delta));
      if (next === drag.startWidth && !drag.draft) return;
      drag.draft = { ...drag.baseline, [drag.column]: next };
      setDraftWidths(drag.draft);
    };
    const end = (event: Event) => {
      const drag = dragRef.current;
      if (!drag || (event instanceof PointerEvent && event.pointerId !== drag.pointerId)) return;
      dragRef.current = null;
      if (event.type === "pointerup" && drag.draft && drag.draft[drag.column] !== drag.startWidth) {
        const savedWidths = savedWidthsRef.current;
        onColumnWidthsChange(drag.compact ? { ...savedWidths, compact: drag.draft } : { ...savedWidths, ...drag.draft });
      }
      setDraftWidths(null);
      document.body.classList.remove("col-resizing");
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
    window.addEventListener("blur", end);
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", end);
      window.removeEventListener("pointercancel", end);
      window.removeEventListener("blur", end);
    };
  }, [onColumnWidthsChange]);

  useEffect(() => {
    const onMove = (e: PointerEvent) => {
      const session = reorderRef.current;
      if (session?.pointerId !== e.pointerId) return;
      const dx = e.clientX - session.startX;
      if (!session.active) {
        if (Math.abs(dx) < REORDER_THRESHOLD_PX) return;
        session.active = true;
        document.body.classList.add("col-reordering");
      }

      const header = headerRef.current;
      if (!header) return;
      const x = e.clientX - header.getBoundingClientRect().left;
      session.drop = dropIndexFromClientX(session.visible, session.column, x, session.rects);
      if (session.drop === session.visible.indexOf(session.column)) { setDropLine(null); return; }
      const others = session.visible.filter((column) => column !== session.column);
      const before = others[session.drop];
      const previous = others[session.drop - 1];
      const edge = before ? session.rects.get(before)?.left : previous ? session.rects.get(previous)?.right : undefined;
      setDropLine(edge ?? null);
    };

    const end = (event: Event) => {
      const session = reorderRef.current;
      if (!session || (event instanceof PointerEvent && event.pointerId !== session.pointerId)) return;
      reorderRef.current = null;
      document.body.classList.remove("col-reordering");
      setDropLine(null);
      if (event.type !== "pointerup") return;

      if (!session.active) {
        if (SORTABLE.has(session.column)) {
          onSort(session.column as SortColumn);
        }
        return;
      }

      const current = mergeColumnOrder(orderRef.current);
      if (session.drop === session.visible.indexOf(session.column)) return;
      const committed = reorderByVisibleDrop(current, session.visible, session.column, session.drop);
      if (!ordersEqual(committed, current)) {
        if (tableRef.current) flipBeforeRef.current = measureAllColLefts(tableRef.current);
        onColumnOrderChange(committed);
      }
    };

    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
    window.addEventListener("blur", end);
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", end);
      window.removeEventListener("pointercancel", end);
      window.removeEventListener("blur", end);
    };
  }, [onColumnOrderChange, onSort]);

  const template = columnGridTemplate(columns, effectiveWidths);

  const startResize = (column: ResizableColumn, fromLeft: boolean, e: React.PointerEvent) => {
    if (e.button !== 0 || reorderRef.current || dragRef.current) return;
    e.preventDefault();
    e.stopPropagation();
    const header = headerRef.current?.querySelector<HTMLElement>(`[data-col="${column}"]`);
    const rendered = header?.getBoundingClientRect().width;
    const startWidth = clampColumnWidth(column, rendered ?? layoutWidths[column]);
    const { unit: _unit, compact: _compact, ...baseline } = layoutWidths;
    e.currentTarget.setPointerCapture(e.pointerId);
    dragRef.current = {
      column,
      startX: e.clientX,
      startWidth,
      baseline,
      draft: null,
      pointerId: e.pointerId,
      compact: narrow,
      fromLeft,
    };
    document.body.classList.add("col-resizing");
  };

  const startReorder = (column: TableColumn, e: React.PointerEvent) => {
    const header = headerRef.current;
    if (e.button !== 0 || dragRef.current || reorderRef.current || !header) return;
    e.preventDefault();
    const origin = header.getBoundingClientRect().left;
    const rects = measureColRects(header);
    for (const rect of rects.values()) { rect.left -= origin; rect.right -= origin; }
    e.currentTarget.setPointerCapture(e.pointerId);
    reorderRef.current = {
      column,
      startX: e.clientX,
      active: false,
      pointerId: e.pointerId,
      drop: columns.indexOf(column),
      visible: columns,
      rects,
    };
  };

  const columnLabel = (column: TableColumn): string => {
    switch (column) {
      case "name":
        return t("table.column.name");
      case "duration":
        return t("table.column.duration");
      case "folder":
        return t("table.column.folder");
      case "source":
        return t("table.column.source");
      case "type":
        return t("table.column.type");
      case "bpm":
        return t("table.column.bpm");
      case "key":
        return t("table.column.key");
      case "wave":
        return t("table.column.waveform");
      case "tags":
        return t("table.column.tags");
      case "date_added":
        return t("table.column.dateAdded");
      case "date_created":
        return t("table.column.dateCreated");
    }
  };

  const renderHeader = (column: TableColumn) => {
    const label = columnLabel(column);
    const sortable = SORTABLE.has(column);
    const active = sortable && sortColumn === column;
    const resizable = isResizableColumn(column);
    const resizeFromLeft = columns.indexOf(column) > columns.indexOf("name");
    return (
      <div key={column} className="col-header" data-col={column}>
        {sortable ? (
          <button
            type="button"
            className="col"
            aria-sort={active ? (sortDirection === "asc" ? "ascending" : "descending") : "none"}
            onPointerDown={(e) => {
              startReorder(column, e);
            }}
            onClick={(e) => { if (e.detail === 0) onSort(column as SortColumn); }}
          >
            {label}
            {active ? (
              sortDirection === "asc" ? (
                <CaretUpIcon size={8} weight="bold" className="sort-mark" />
              ) : (
                <CaretDownIcon size={8} weight="bold" className="sort-mark" />
              )
            ) : null}
          </button>
        ) : (
          <span
            className="col"
            onPointerDown={(e) => {
              startReorder(column, e);
            }}
          >
            {label}
          </span>
        )}
        {resizable ? (
          <button
            type="button"
            className={`col-resize${resizeFromLeft ? " col-resize-leading" : ""}`}
            tabIndex={-1}
            aria-label={t("table.resizeColumn", { column: label })}
            onPointerDown={(e) => {
              startResize(column, resizeFromLeft, e);
            }}
          />
        ) : null}
      </div>
    );
  };

  return (
    <div className="sample-table" ref={tableRef}>
      <div className="sample-table-header-window">
      <div
        className="sample-table-header"
        ref={headerRef}
        tabIndex={0}
        aria-label={t("table.columnSettings")}
        onContextMenu={(event) => {
          if (!onToggleColumn) return;
          event.preventDefault();
          setColumnMenu({ x: event.clientX, y: event.clientY });
        }}
        onKeyDown={(event) => {
          if (!onToggleColumn || (event.key !== "ContextMenu" && !(event.key === "F10" && event.shiftKey))) return;
          event.preventDefault();
          event.stopPropagation();
          const rect = event.currentTarget.getBoundingClientRect();
          setColumnMenu({ x: rect.left + 12, y: rect.bottom });
        }}
        style={{ gridTemplateColumns: template, minWidth }}
      >
        <span />
        {columns.map((column) => renderHeader(column))}
        <span aria-hidden className="column-end" />
        {dropLine != null ? <span className="column-drop-line" aria-hidden style={{ left: dropLine }} /> : null}
      </div>
      </div>

      {columnMenu && onToggleColumn ? (
        <Menu {...columnMenu} label={t("table.columnSettings")}
          entries={OPTIONAL_COLUMNS.map((column) => {
            const checked = !hiddenColumns.has(column);
            return { kind: "item", id: column, label: columnLabel(column), checked, icon: checked ? <CheckIcon size={14} /> : null };
          })}
          onSelect={(id) => {
            const column = OPTIONAL_COLUMNS.find((item) => item === id);
            if (column) onToggleColumn(column);
          }}
          onClose={() => {
            setColumnMenu(null);
            headerRef.current?.focus();
          }}
        />
      ) : null}
      <div className={`sample-table-body${samples.length ? " sample-table-populated" : ""}`} ref={scrollRef} role="listbox" aria-multiselectable
        onScroll={(event) => {
          event.currentTarget.style.setProperty("--sample-scroll-y", `${String(-Math.max(0, event.currentTarget.scrollTop))}px`);
          headerRef.current?.style.setProperty("transform", `translateX(-${String(event.currentTarget.scrollLeft)}px)`);
        }}>
        {/* Row lines are the container's background, so an area the browser has
          * scrolled to before React renders its rows (fast flicks, scrollbar
          * yanks) looks like empty rows for a frame instead of a void. */}
        <div
          className={samples.length > 0 ? "sample-table-rows" : undefined}
          style={{ height: virtualizer.getTotalSize(), position: "relative", minWidth: samples.length > 0 ? minWidth : undefined }}
        >
          {virtualItems.map((virtual) => {
            const sample = samples[virtual.index];
            if (!sample) return null;
            return (
              <SampleRowView
                key={slots.byIndex.get(virtual.index) ?? virtual.index}
                sample={sample}
                index={virtual.index}
                top={virtual.start}
                template={template}
                columns={columns}
                narrow={narrow}
                selected={selectedIds.has(sample.id)}
                playheadActive={playingId === sample.id}
                playing={previewPlaying && playingId === sample.id}
                colored={coloredWaveforms}
                highlightText={highlightText}
                bpmFilter={bpmFilter}
                keyFilter={keyFilter}
                waveWidth={waveWidth}
                handlers={rowHandlers}
              />
            );
          })}
        </div>

        {loading && samples.length === 0 ? (
          <div className="sample-table-empty" role="status" aria-live="polite">
            <div className="sample-table-loading">
              <CircleNotchIcon size={28} className="sample-table-spin" aria-hidden />
              <div className="sample-table-empty-title">{t("table.loading")}</div>
            </div>
          </div>
        ) : null}

        {!loading && samples.length === 0 ? (
          <div className="sample-table-empty">
            <div>
              <MagnifyingGlassIcon size={26} />
              <div className="sample-table-empty-title">{t("table.empty.title")}</div>
              <div className="sample-table-empty-body">
                {t("table.empty.body")}
                <br />
                {t("table.empty.count", {
                  count: indexedCount,
                  formatted: formatCount(indexedCount),
                })}
              </div>
            </div>
          </div>
        ) : null}
      </div>
    </div>
  );
});
