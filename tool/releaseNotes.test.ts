import { describe, expect, it } from "bun:test";
import { releaseNotes } from "./releaseNotes";

describe("releaseNotes", () => {
  const changelog = [
    "## Upcoming",
    "",
    "- Next release",
    "",
    "## 0.5.30",
    "",
    "- Another version",
    "",
    "## 0.5.3",
    "",
    "- Fix trackpad scrolling",
    "- Show the playhead on first play",
    "",
    "## 0.5.2",
    "",
    "- Fix search filters",
  ].join("\r\n");

  it("returns only the requested version, in changelog order", () => {
    expect(releaseNotes(changelog, "0.5.3")).toBe(
      "- Fix trackpad scrolling\n- Show the playhead on first play",
    );
    expect(releaseNotes(changelog, "0.5.2")).toBe("- Fix search filters");
  });

  it("rejects missing and empty notes", () => {
    expect(() => releaseNotes(changelog, "0.5.1")).toThrow("has no ## 0.5.1 section");
    expect(() => releaseNotes("## 0.5.4\n\n## 0.5.3\n- Previous release", "0.5.4")).toThrow(
      "has no release notes under ## 0.5.4",
    );
  });
});
