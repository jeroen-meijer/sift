import { describe, expect, it } from "vitest";
import { THEMES, applyTheme, normalizeThemeId } from "./index";

describe("theme", () => {
  it("lists Cobalt OLED next to Cobalt", () => {
    expect(THEMES).toEqual(["cobalt", "cobalt-oled", "nocturne", "ink", "graphite", "snow"]);
  });

  it("maps dark-default to nocturne and unknown ids to the Cobalt default", () => {
    expect(normalizeThemeId("dark-default")).toBe("nocturne");
    expect(normalizeThemeId("ink")).toBe("ink");
    expect(normalizeThemeId("nope")).toBe("cobalt");
    expect(normalizeThemeId(null)).toBe("cobalt");
  });

  it("applyTheme sets data-theme to a known id", () => {
    applyTheme("dark-default");
    expect(document.documentElement.dataset.theme).toBe("nocturne");
    applyTheme("cobalt-oled");
    expect(document.documentElement.dataset.theme).toBe("cobalt-oled");
  });
});
