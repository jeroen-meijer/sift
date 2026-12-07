import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../i18n";
import { DEFAULT_COLUMN_WIDTHS } from "../lib/columnWidths";
import { DEFAULT_COLUMN_ORDER } from "../lib/columnOrder";
import type { SampleRow } from "../lib/ipc";
import { analysisStore } from "../lib/liveStores";
import { SampleTable } from "./SampleTable";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(() => Promise.reject(new Error("no peaks in tests"))),
}));

function sample(overrides: Partial<SampleRow> = {}): SampleRow {
  return {
    id: 1,
    root_id: 1,
    path: "/Samples/Drums/Kicks/kick_tight_90.wav",
    filename: "kick_tight_90.wav",
    parent_path: "/Samples/Drums/Kicks",
    extension: "wav",
    size_bytes: 120_000,
    missing: false,
    availability: "local",
    sample_rate: 44_100,
    bit_depth: 24,
    channels: 2,
    duration_ms: 1240,
    format: "wav",
    bpm: 90,
    key_name: null,
    sample_type: "one-shot",
    favorite: false,
    tags: [{ id: 7, path: "Drums/Kick", color: null }],
    catalog_source: null,
    bpm_source: null,
    key_source: null,
    sample_type_source: null,
    date_added_ms: null,
    date_created_ms: null,
    ...overrides,
  };
}

const noop = () => undefined;

const defaultWidths = DEFAULT_COLUMN_WIDTHS;

function renderTable(props: Partial<React.ComponentProps<typeof SampleTable>> = {}) {
  return render(
    <SampleTable
      samples={[sample()]}
      indexedCount={4402}
      selectedIds={new Set()}
      playingId={null}
      previewPlaying={false}
      coloredWaveforms
      hiddenColumns={new Set()}
      columnOrder={[...DEFAULT_COLUMN_ORDER]}
      sortColumn="name"
      sortDirection="asc"
      highlightText=""
      hoverPreviewHeld={false}
      onSelect={noop}
      onHoverPreview={noop}
      onToggleFavorite={noop}
      onSort={noop}
      onOpenMenu={noop}
      onDragSelected={noop}
      onScrubRow={noop}
      columnWidths={defaultWidths}
      onColumnWidthsChange={noop}
      onColumnOrderChange={noop}
      {...props}
    />,
  );
}

describe("SampleTable", () => {
  afterEach(() => {
    analysisStore.set({ bar: null, activeIds: new Set() });
  });

  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("renders an em dash for a missing BPM or key, the way the design does", () => {
    renderTable({
      samples: [sample({ bpm: null, key_name: null })],
      hiddenColumns: new Set(["date_added", "date_created"]),
    });
    expect(screen.getAllByText("—")).toHaveLength(2);
  });

  it("shows the Splice icon when catalog_source is splice", () => {
    renderTable({ samples: [sample({ catalog_source: "splice" })] });
    expect(screen.getByRole("img", { name: "Splice" })).toBeVisible();
  });

  it("omits the Source resize handle", () => {
    renderTable();
    expect(screen.queryByRole("button", { name: /Resize Source/i })).toBeNull();
  });

  it("marks the sorted column and leaves the others unmarked", () => {
    renderTable({ sortColumn: "bpm", sortDirection: "desc" });
    expect(screen.getByRole("button", { name: "BPM" })).toHaveAttribute("aria-sort", "descending");
    expect(screen.getByRole("button", { name: "Name" })).toHaveAttribute("aria-sort", "none");
  });

  it("drops a hidden column from the header and the rows", () => {
    renderTable({ hiddenColumns: new Set(["tags"] as const) });
    expect(screen.queryByText("Tags")).toBeNull();
    expect(screen.queryByText("Drums/Kick")).toBeNull();
  });

  it("omits the waveform column when it is hidden", () => {
    renderTable({ hiddenColumns: new Set(["wave"]) });
    expect(screen.queryByText("Waveform")).toBeNull();
  });

  it("renders headers in the persisted column order", () => {
    const { container } = renderTable({
      columnOrder: ["type", "name", "bpm", "key", "wave", "tags"],
    });
    const headers = [...container.querySelectorAll(".sample-table-header [data-col]")].map(
      (el) => el.getAttribute("data-col"),
    );
    expect(headers[0]).toBe("type");
    expect(headers[1]).toBe("name");
  });

  it("sorts on pointerup without a drag", () => {
    const onSort = vi.fn();
    renderTable({ onSort });
    const typeBtn = screen.getByRole("button", { name: "Type" });
    fireEvent.pointerDown(typeBtn, { button: 0, clientX: 100, clientY: 10 });
    fireEvent.pointerUp(window, { button: 0, clientX: 102, clientY: 10 });
    expect(onSort).toHaveBeenCalledWith("type");
  });

  it("reorders on drag past the threshold and does not sort", () => {
    const onSort = vi.fn();
    const onColumnOrderChange = vi.fn();
    const { container } = renderTable({ onSort, onColumnOrderChange });

    const typeHeader = container.querySelector('[data-col="type"]');
    const nameHeader = container.querySelector('[data-col="name"]');
    expect(typeHeader).not.toBeNull();
    expect(nameHeader).not.toBeNull();
    if (!typeHeader || !nameHeader) return;
    const typeBtn = screen.getByRole("button", { name: "Type" });

    vi.spyOn(typeHeader, "getBoundingClientRect").mockReturnValue({
      left: 220,
      right: 280,
      top: 0,
      bottom: 28,
      width: 60,
      height: 28,
      x: 220,
      y: 0,
      toJSON: () => ({}),
    });
    vi.spyOn(nameHeader, "getBoundingClientRect").mockReturnValue({
      left: 26,
      right: 220,
      top: 0,
      bottom: 28,
      width: 194,
      height: 28,
      x: 26,
      y: 0,
      toJSON: () => ({}),
    });

    fireEvent.pointerDown(typeBtn, { button: 0, clientX: 250, clientY: 10 });
    fireEvent.pointerMove(window, { clientX: 80, clientY: 10 });
    expect(onColumnOrderChange).not.toHaveBeenCalled();
    expect(container.querySelector(".column-drop-line")).toBeInTheDocument();
    fireEvent.pointerUp(window, { button: 0, clientX: 80, clientY: 10 });

    expect(onSort).not.toHaveBeenCalled();
    expect(onColumnOrderChange).toHaveBeenCalled();
    const next = onColumnOrderChange.mock.calls[0]?.[0] as string[];
    expect(next[0]).toBe("type");
  });

  it("keeps a held resize handle still, previews the exact delta, and commits once", () => {
    const onColumnWidthsChange = vi.fn();
    const onSort = vi.fn();
    const { container } = renderTable({ onColumnWidthsChange, onSort });
    const header = container.querySelector('[data-col="bpm"]');
    if (!header) throw new Error("Missing BPM column");
    vi.spyOn(header, "getBoundingClientRect").mockReturnValue(DOMRect.fromRect({ width: 46 }));
    const handle = screen.getByRole("button", { name: "Resize BPM column" });
    const grid = container.querySelector(".sample-table-header");
    const initial = grid?.getAttribute("style");
    fireEvent.pointerDown(handle, { button: 0, clientX: 120, pointerId: 1 });
    expect(grid?.getAttribute("style")).toBe(initial);
    fireEvent.pointerMove(window, { clientX: 155, pointerId: 1 });
    expect(grid?.getAttribute("style")).toContain("81px");
    expect(onColumnWidthsChange).not.toHaveBeenCalled();
    fireEvent.pointerUp(window, { clientX: 155, pointerId: 1 });
    expect(onColumnWidthsChange).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ bpm: 81 }));
    expect(onSort).not.toHaveBeenCalled();
  });

  it("shows the tag path, not the leaf name", () => {
    renderTable();
    expect(screen.getByText("Drums/Kick")).toBeVisible();
  });

  it("swaps the tags cell for an analysing label while a worker has the row", () => {
    analysisStore.set({ bar: { done: 0, total: 1 }, activeIds: new Set([1]) });
    renderTable();
    expect(screen.getByText("Analyzing…")).toBeVisible();
    expect(screen.queryByText("Drums/Kick")).toBeNull();
    /* The waveform canvas stays mounted under the analyzing overlay. */
    expect(document.querySelector(".row-wave canvas")).not.toBeNull();
  });

  it("only re-renders the row whose analyzing flag changed", () => {
    renderTable({ samples: [sample({ id: 1 }), sample({ id: 2, filename: "snare.wav" })] });
    const rows = () => [...document.querySelectorAll(".sample-row")];
    const before = rows().map((r) => r.querySelector(".col.tags")?.textContent);
    act(() => {
      analysisStore.set({ bar: { done: 0, total: 2 }, activeIds: new Set([2]) });
    });
    const after = rows().map((r) => r.querySelector(".col.tags")?.textContent);
    expect(after[0]).toBe(before[0]);
    expect(after[1]).toBe("Analyzing…");
  });

  it("reuses row canvases when scrolling instead of creating new ones", () => {
    const many = Array.from({ length: 300 }, (_, i) =>
      sample({ id: i + 1, filename: `s${String(i)}.wav`, path: `/x/s${String(i)}.wav` }),
    );
    const { container } = renderTable({ samples: many });
    const body = container.querySelector<HTMLElement>(".sample-table-body");
    if (!body) throw new Error("no body");
    const before = new Set(container.querySelectorAll("canvas"));
    expect(before.size).toBeGreaterThan(0);
    act(() => {
      body.scrollTop = 28 * 100;
      fireEvent.scroll(body);
    });
    const indices = [...container.querySelectorAll<HTMLElement>(".sample-row")].map((row) =>
      Number(row.dataset.index),
    );
    /* The window moved well past the first screen... */
    expect(Math.min(...indices)).toBeGreaterThan(35);
    /* ...yet every canvas from before is still in use. Only the extra slots
     * (overscan above, which the top of the list does not have) are new. */
    const after = [...container.querySelectorAll("canvas")];
    const reused = after.filter((canvas) => before.has(canvas)).length;
    expect(reused).toBe(before.size);
  });

  it("highlights the search hit inside the filename", () => {
    const { container } = renderTable({ highlightText: "tight" });
    expect(container.querySelector("mark")?.textContent).toBe("tight");
  });

  it("blanks the type of a missing sample and strikes its name", () => {
    const { container } = renderTable({ samples: [sample({ missing: true })] });
    expect(screen.queryByText("one-shot")).toBeNull();
    expect(container.querySelector(".sample-row.missing")).not.toBeNull();
  });

  it("offers the empty state with the indexed count when nothing matches", () => {
    renderTable({ samples: [] });
    expect(screen.getByText("No samples match")).toBeVisible();
    expect(screen.getByText(/4,402 files are indexed\./)).toBeVisible();
  });

  it("shows a loading spinner instead of the empty match copy while querying", () => {
    renderTable({ samples: [], loading: true });
    expect(screen.getByText("Loading samples…")).toBeVisible();
    expect(screen.queryByText("No samples match")).toBeNull();
  });

  it("labels the favourite toggle by its current state", () => {
    const { rerender } = renderTable();
    expect(screen.getByRole("button", { name: "Favorite" })).toHaveAttribute(
      "aria-pressed",
      "false",
    );
    rerender(
      <SampleTable
        samples={[sample({ favorite: true })]}
        indexedCount={1}
        selectedIds={new Set()}
        playingId={null}
        previewPlaying={false}
        coloredWaveforms
        hiddenColumns={new Set()}
        columnOrder={[...DEFAULT_COLUMN_ORDER]}
        sortColumn="name"
        sortDirection="asc"
        highlightText=""
        hoverPreviewHeld={false}
        onSelect={noop}
        onHoverPreview={noop}
        onToggleFavorite={noop}
        onSort={noop}
        onOpenMenu={noop}
        onDragSelected={noop}
        onScrubRow={noop}
        columnWidths={defaultWidths}
        onColumnWidthsChange={noop}
        onColumnOrderChange={noop}
      />,
    );
    expect(screen.getByRole("button", { name: "Unfavorite" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
  });

  it("keeps tags and icons while scrolling", () => {
    const many = Array.from({ length: 300 }, (_, i) =>
      sample({ id: i + 1, filename: `s${String(i)}.wav`, path: `/x/s${String(i)}.wav` }),
    );
    const { container } = renderTable({ samples: many });
    const body = container.querySelector<HTMLElement>(".sample-table-body");
    if (!body) throw new Error("no body");
    act(() => {
      body.scrollTop = 28 * 150;
      fireEvent.scroll(body);
    });
    expect(container.querySelector(".tag-chip")).not.toBeNull();
    expect(container.querySelector(".fav-star")).not.toBeNull();
    expect(container.querySelector(".row-wave canvas")).not.toBeNull();
  });

  it("marks the playing row", () => {
    const { container } = renderTable({ playingId: 1, previewPlaying: true });
    expect(screen.getByRole("button", { name: /Pause kick_tight_90.wav/i })).toBeVisible();
    expect(container.querySelector(".sample-row .fav-star")).not.toBeNull();
  });
});
