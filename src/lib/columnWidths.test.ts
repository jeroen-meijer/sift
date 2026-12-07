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
      `minmax(${String(MIN_COLUMN_WIDTHS.name)}px, 1fr)`,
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

  it("keeps an explicit 720px name and maps the legacy default to flexible", () => {
    expect(mergeColumnWidths({ name: 720 }).name).toBe(0);
    expect(mergeColumnWidths({ name: 720, unit: "px" }).name).toBe(720);
    expect(minimumTableWidth(["name"], { ...DEFAULT_COLUMN_WIDTHS, name: 720 })).toBe(815);
  });
});
