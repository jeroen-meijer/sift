import { describe, expect, it } from "bun:test";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { writeLegacyManifest } from "./legacyUpdate";

const packages = {
  "darwin-aarch64": "Sift_aarch64.app.tar.gz",
  "darwin-x86_64": "Sift_x64.app.tar.gz",
  "windows-x86_64": "Sift_legacy_Windows_x64-setup.exe",
};

describe("legacy updater manifest", () => {
  it("points all legacy clients to their signed bridge package", () => {
    const directory = mkdtempSync(join(tmpdir(), "sift-legacy-update-"));
    try {
      for (const [platform, file] of Object.entries(packages)) {
        writeFileSync(join(directory, file), "test package");
        writeFileSync(join(directory, `${file}.sig`), `test signature for ${platform}\n`);
      }
      const assets = writeLegacyManifest("1.0.1", "- Upgrade to the native app", directory, "example/sift");
      const manifest = JSON.parse(readFileSync(join(directory, "latest.json"), "utf8"));
      expect(manifest.version).toBe("1.0.1");
      expect(manifest.notes).toBe("- Upgrade to the native app");
      for (const [platform, file] of Object.entries(packages)) {
        expect(manifest.platforms[platform]).toEqual({
          signature: `test signature for ${platform}`,
          url: `https://github.com/example/sift/releases/download/1.0.1/${file}`,
        });
        expect(assets).toContain(file);
        expect(assets).toContain(`${file}.sig`);
      }
    } finally {
      rmSync(directory, { recursive: true });
    }
  });

  it("refuses an empty signature", () => {
    const directory = mkdtempSync(join(tmpdir(), "sift-legacy-update-"));
    try {
      writeFileSync(join(directory, packages["darwin-aarch64"]), "test package");
      writeFileSync(join(directory, `${packages["darwin-aarch64"]}.sig`), "\n");
      expect(() => writeLegacyManifest("1.0.1", "Notes", directory, "example/sift")).toThrow("Empty updater signature");
    } finally {
      rmSync(directory, { recursive: true });
    }
  });
});
