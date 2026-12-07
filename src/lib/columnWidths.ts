import type { OptionalColumn } from "./omni";

/**
 * Content columns that participate in order / visibility. Fav stays outside.
 * `source` is fixed-width (like fav); the rest have resizable tracks.
 */
export type TableColumn = "name" | OptionalColumn;

/** Name absorbs the remaining width. Source uses a fixed track. */
export type ResizableColumn = Exclude<TableColumn, "name" | "source">;

export type TrackWidths = Record<ResizableColumn, number>;
export type ColumnWidths = TrackWidths & { unit?: "px"; compact?: TrackWidths };

export const PLAY_COLUMN_WIDTH = 31;
export const FAV_COLUMN_WIDTH = 34;
/** Fixed track for the Source column (header + Splice icon). */
export const SOURCE_COLUMN_WIDTH = 54;

export const DEFAULT_COLUMN_WIDTHS: ColumnWidths = {
  unit: "px",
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
  return column !== "source" && column !== "name";
}

const MIN_NAME_WIDTH = 120;

function readTrackWidths(stored: Partial<TrackWidths> | null | undefined): TrackWidths {
  const { unit: _unit, compact: _compact, ...next } = DEFAULT_COLUMN_WIDTHS;
  if (!stored) return next;
  for (const key of Object.keys(MIN_COLUMN_WIDTHS) as ResizableColumn[]) {
    const value = stored[key];
    if (typeof value === "number" && Number.isFinite(value)) {
      next[key] = Math.max(MIN_COLUMN_WIDTHS[key], Math.round(value));
    }
  }
  return next;
}

export function mergeColumnWidths(stored: Partial<ColumnWidths> | null | undefined): ColumnWidths {
  return {
    ...readTrackWidths(stored),
    unit: "px",
    ...(stored?.compact && { compact: readTrackWidths(stored.compact) }),
  };
}

export function clampColumnWidth(column: ResizableColumn, width: number): number {
  return Math.max(MIN_COLUMN_WIDTHS[column], Math.round(width));
}

export function columnGridTemplate(
  columns: readonly TableColumn[],
  widths: TrackWidths,
): string {
  const parts = [`${String(PLAY_COLUMN_WIDTH)}px`];
  for (const column of columns) {
    if (column === "name") parts.push(`minmax(${String(MIN_NAME_WIDTH)}px, 1fr)`);
    else if (column === "source") parts.push(`${String(SOURCE_COLUMN_WIDTH)}px`);
    else parts.push(`${String(clampColumnWidth(column, widths[column]))}px`);
  }
  parts.push(`${String(FAV_COLUMN_WIDTH)}px`);
  return parts.join(" ");
}


export function minimumTableWidth(columns: readonly TableColumn[], widths: TrackWidths): number {
  return PLAY_COLUMN_WIDTH + FAV_COLUMN_WIDTH + (columns.length + 1) * 6 + 12
    + columns.reduce((width, column) => width + (column === "name" ? MIN_NAME_WIDTH : column === "source" ? SOURCE_COLUMN_WIDTH : clampColumnWidth(column, widths[column])), 0);
}
