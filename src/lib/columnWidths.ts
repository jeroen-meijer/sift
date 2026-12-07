import type { OptionalColumn } from "./omni";

/**
 * Content columns that participate in order / visibility. Fav stays outside.
 * `source` is fixed-width (like fav); the rest have resizable tracks.
 */
export type TableColumn = "name" | OptionalColumn;

/** Columns the user can drag to resize (fav and source stay fixed). */
export type ResizableColumn = Exclude<TableColumn, "source">;

export type TrackWidths = Record<ResizableColumn, number>;
export type ColumnWidths = TrackWidths & { unit?: "px"; compact?: TrackWidths };

export const PLAY_COLUMN_WIDTH = 31;
export const FAV_COLUMN_WIDTH = 34;
/** Fixed track for the Source column (header + Splice icon). */
export const SOURCE_COLUMN_WIDTH = 54;

export const DEFAULT_COLUMN_WIDTHS: ColumnWidths = {
  unit: "px",
  name: 0,
  folder: 135,
  duration: 70,
  type: 58,
  bpm: 46,
  key: 54,
  wave: 126,
  tags: 210,
  date_added: 110,
  date_created: 110,
};

export const MIN_COLUMN_WIDTHS: ColumnWidths = {
  name: 120,
  folder: 90,
  duration: 62,
  type: 44,
  bpm: 40,
  key: 44,
  wave: 100,
  tags: 96,
  date_added: 72,
  date_created: 72,
};

export function isResizableColumn(column: TableColumn): column is ResizableColumn {
  return column !== "source";
}

function readTrackWidths(stored: Partial<TrackWidths> | null | undefined, legacy = false): TrackWidths {
  const { unit: _unit, compact: _compact, ...next } = DEFAULT_COLUMN_WIDTHS;
  if (!stored) return next;
  for (const key of Object.keys(MIN_COLUMN_WIDTHS) as ResizableColumn[]) {
    const value = stored[key];
    if (key === "name" && (value === 0 || (value === 720 && legacy))) continue;
    if (typeof value === "number" && Number.isFinite(value)) {
      next[key] = Math.max(MIN_COLUMN_WIDTHS[key], Math.round(value));
    }
  }
  return next;
}

export function mergeColumnWidths(stored: Partial<ColumnWidths> | null | undefined): ColumnWidths {
  return {
    ...readTrackWidths(stored, stored?.unit !== "px"),
    unit: "px",
    ...(stored?.compact && { compact: readTrackWidths(stored.compact) }),
  };
}

export function clampColumnWidth(column: ResizableColumn, width: number): number {
  return Math.max(MIN_COLUMN_WIDTHS[column], Math.round(width));
}

/** A zero Name width fills the available space until the user resizes a track. */
export function columnGridTemplate(
  columns: readonly TableColumn[],
  widths: TrackWidths,
): string {
  const parts = [`${String(PLAY_COLUMN_WIDTH)}px`];
  for (const column of columns) {
    if (column === "source") {
      parts.push(`${String(SOURCE_COLUMN_WIDTH)}px`);
      continue;
    }
    const min = MIN_COLUMN_WIDTHS[column];
    parts.push(column === "name" && widths.name === 0 ? `minmax(${String(min)}px, 1fr)` : `${String(clampColumnWidth(column, widths[column]))}px`);
  }
  parts.push(widths.name === 0 ? "0px" : "minmax(0, 1fr)");
  parts.push(`${String(FAV_COLUMN_WIDTH)}px`);
  return parts.join(" ");
}


export function minimumTableWidth(columns: readonly TableColumn[], widths: TrackWidths): number {
  return PLAY_COLUMN_WIDTH + FAV_COLUMN_WIDTH + (columns.length + 2) * 6 + 12
    + columns.reduce((width, column) => width + (column === "source" ? SOURCE_COLUMN_WIDTH : clampColumnWidth(column, widths[column])), 0);
}
