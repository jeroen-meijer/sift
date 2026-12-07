/**
 * Paths shared by the browser and desktop test runners.
 */

import { existsSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));

/** Repo root (parent of `e2e/`). */
export const repoRoot = resolve(here, "..", "..");

/** Vite / Tauri default frontend URL. */
export const DEV_SERVER_URL = "http://localhost:1420";

/**
 * Debug binary from `bun run build:e2e:app`.
 * Product name is `Sift` (see `src-tauri/tauri.conf.json`).
 */
export function e2eAppBinary(): string {
  const name = process.platform === "win32" ? "Sift.exe" : "Sift";
  return join(repoRoot, "src-tauri", "target", "debug", name);
}
export function assertE2eBinaryExists(): void {
  const path = e2eAppBinary();
  if (!existsSync(path)) {
    throw new Error(
      `No e2e app binary at ${path}. Run \`bun run build:e2e:app\` from the repo root first.`,
    );
  }
}
