import { readFileSync } from "node:fs";

export const releaseNotesPath = "RELEASE_NOTES.md";
export const changelogPath = "CHANGELOG.md";

export function releaseNotes(markdown: string, version: string, path: string): string {
  const lines = markdown.split(/\r?\n/);
  const heading = `## ${version}`;
  const start = lines.indexOf(heading);
  if (start === -1) throw new Error(`${path} has no ${heading} section`);
  if (start !== lines.lastIndexOf(heading)) throw new Error(`${path} has more than one ${heading} section`);

  const remaining = lines.slice(start + 1);
  const end = remaining.findIndex((line) => /^## \d+\.\d+\.\d+$/.test(line));
  const notes = (end === -1 ? remaining : remaining.slice(0, end)).join("\n").trim();
  if (!notes) throw new Error(`${path} has no entries under ${heading}`);
  return notes;
}

export function readReleaseNotes(version: string, path = releaseNotesPath): string {
  return releaseNotes(readFileSync(path, "utf8"), version, path);
}

export function githubReleaseBody(notes: string, changelog: string): string {
  return `${notes}\n\n<details>\n<summary>Full changelog</summary>\n\n${changelog}\n\n</details>\n`;
}

if (import.meta.main) {
  const version = process.argv[2];
  if (!version) throw new Error("Usage: bun tool/releaseNotes.ts <version> [path]");
  try {
    readReleaseNotes(version, process.argv[3]);
  } catch (error) {
    console.error(error instanceof Error ? error.message : error);
    process.exitCode = 1;
  }
}
