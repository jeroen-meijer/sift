import { describe, expect, it } from "bun:test";
import { changelogPath, githubReleaseBody, releaseNotes, releaseNotesPath } from "./releaseNotes";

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
    expect(releaseNotes(changelog, "0.5.3", changelogPath)).toBe(
      "- Fix trackpad scrolling\n- Show the playhead on first play",
    );
    expect(releaseNotes(changelog, "0.5.2", changelogPath)).toBe("- Fix search filters");
  });

  it("rejects missing and empty notes", () => {
    expect(() => releaseNotes(changelog, "0.5.1", releaseNotesPath)).toThrow("RELEASE_NOTES.md has no ## 0.5.1 section");
    expect(() => releaseNotes("## 0.5.4\n\n## 0.5.3\n- Previous release", "0.5.4", releaseNotesPath)).toThrow(
      "RELEASE_NOTES.md has no entries under ## 0.5.4",
    );
  });

  it("rejects duplicate version headings", () => {
    expect(() => releaseNotes("## 1.1.0\n- One\n## 1.1.0\n- Two", "1.1.0", releaseNotesPath)).toThrow(
      "RELEASE_NOTES.md has more than one ## 1.1.0 section",
    );
  });

  it("keeps the summary and category headings in the selected version", () => {
    const notes = "Browse samples in the new native app.\n\n## Features\n\n- Switch to Compact view.\n\n## Fixes\n\n- Keep tags when moving a folder.";
    const file = `## 1.1.0\n\n${notes}\n\n## 1.0.0\n\n## Changes\n\n- An older change.`;
    expect(releaseNotes(file, "1.1.0", releaseNotesPath)).toBe(notes);
  });

  it("puts the user notes above a collapsed changelog on GitHub", () => {
    expect(githubReleaseBody("- Resize the sidebar", "- feat(ui): resize the sidebar")).toBe(
      "- Resize the sidebar\n\n<details>\n<summary>Full changelog</summary>\n\n- feat(ui): resize the sidebar\n\n</details>\n",
    );
  });
});
