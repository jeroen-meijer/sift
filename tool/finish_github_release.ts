import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { releaseNotes } from "./releaseNotes";

const [version, sha, directory] = process.argv.slice(2);
if (!version || !sha || !directory) {
  throw new Error("Usage: bun tool/finish_github_release.ts <version> <commit> <assets-dir>");
}

const assets = [
  "Sift_macOS_aarch64.dmg",
  "Sift_macOS_x64.dmg",
  "Sift_Windows_x64-setup.exe",
].map((name) => join(directory, name));
const notes = releaseNotes(readFileSync("CHANGELOG.md", "utf8"), version);
const result = spawnSync(
  "gh",
  ["release", "create", version, "--target", sha, "--title", `Sift ${version}`, "--notes-file", "-", ...assets],
  { input: notes, stdio: ["pipe", "inherit", "inherit"] },
);
process.exit(result.status ?? 1);
