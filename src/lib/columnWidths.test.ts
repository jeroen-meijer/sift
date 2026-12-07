import { describe, expect, it } from "vitest";
import {
  DEFAULT_COLUMN_WIDTHS,
  MIN_COLUMN_WIDTHS,
  columnGridTemplate,
  mergeColumnWidths,
  minimumTableWidth,
} from "./columnWidths";

describe("columnGridTemplate", () => {
  it("fills with the default Name column and uses pixel widths for metadata", () => {
    const template = columnGridTemplate(
      ["name", "type", "bpm"],
      DEFAULT_COLUMN_WIDTHS,
    );
    expect(template.startsWith("31px ")).toBe(true);
    expect(template).toContain(
      "minmax(120px, 1fr)",
    );
    expect(template).toContain(
      `${String(DEFAULT_COLUMN_WIDTHS.type)}px`,
    );
    expect(template.endsWith(" 34px")).toBe(true);
  });

  it("keeps its minimum pixel width even if a saved width is tiny", () => {
    const template = columnGridTemplate(["bpm"], {
      ...DEFAULT_COLUMN_WIDTHS,
      bpm: 0,
    });
    expect(template).toContain(`${String(MIN_COLUMN_WIDTHS.bpm)}px`);
  });

  it("keeps saved metadata widths and gives Name the same minimum for older settings", () => {
    const stored = { name: 720, bpm: 80 };
    const widths = mergeColumnWidths(stored);
    expect(widths).not.toHaveProperty("name");
    expect(widths.bpm).toBe(80);
    expect(minimumTableWidth(["name"], widths)).toBe(209);
  });
});
