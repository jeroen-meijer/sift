import { spawnSync } from "node:child_process";
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { writeLegacyManifest } from "./legacyUpdate";
import { changelogPath, githubReleaseBody, readReleaseNotes } from "./releaseNotes";

const [version, sha, directory] = process.argv.slice(2);
if (!version || !sha || !directory) {
  throw new Error("Usage: bun tool/finish_github_release.ts <version> <commit> <assets-dir>");
}

const notes = readReleaseNotes(version);
const changelog = readReleaseNotes(version, changelogPath);
const notesAsset = "release-notes.md";
writeFileSync(join(directory, notesAsset), `${notes}\n`);
const assets = new Set([
  "Sift_macOS_aarch64.dmg",
  "Sift_macOS_x64.dmg",
  "Sift_Windows_x64-setup.exe",
  notesAsset,
]);
if (process.env.SIFT_LEGACY_BRIDGE === "true") {
  const repo = process.env.GITHUB_REPOSITORY;
  if (!repo) throw new Error("Missing GITHUB_REPOSITORY for legacy update URLs");
  for (const file of writeLegacyManifest(version, notes, directory, repo)) assets.add(file);
}
const assetPaths = Array.from(assets, (name) => join(directory, name));
const result = spawnSync(
  "gh",
  ["release", "create", version, "--target", sha, "--title", `Sift ${version}`, "--notes-file", "-", ...assetPaths],
  { input: githubReleaseBody(notes, changelog), stdio: ["pipe", "inherit", "inherit"] },
);
process.exit(result.status ?? 1);
