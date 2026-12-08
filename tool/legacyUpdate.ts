import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";

const tauriCli = "@tauri-apps/cli@2.12.0";
const packages = {
  "darwin-aarch64": "Sift_aarch64.app.tar.gz",
  "darwin-x86_64": "Sift_x64.app.tar.gz",
  "windows-x86_64": "Sift_legacy_Windows_x64-setup.exe",
};

function tauri(args: string[], env = process.env): void {
  const result = spawnSync("bun", ["x", "--package", tauriCli, "tauri", ...args], { env, stdio: "inherit" });
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(`Tauri packaging command failed with exit code ${result.status}`);
}

function packageWindows(): void {
  const version = readFileSync("Cargo.toml", "utf8").match(/^version = "(\d+\.\d+\.\d+)"\r?$/m)?.[1];
  if (!version) throw new Error("Cargo.toml has no workspace version");
  const directory = resolve("app");
  const config = join(directory, "tauri.conf.json");
  writeFileSync(config, JSON.stringify({
    productName: "Sift",
    identifier: "dev.jfk.sift",
    version,
    bundle: {
      icon: ["../assets/brand/icon.ico"],
      windows: { webviewInstallMode: { type: "skip" } },
    },
  }), { flag: "wx" });
  try {
    tauri(["bundle", "--bundles", "nsis", "--no-binary-patching", "--ci"], {
      ...process.env,
      TAURI_APP_PATH: directory,
      TAURI_FRONTEND_PATH: process.cwd(),
    });
    mkdirSync("release-assets", { recursive: true });
    copyFileSync(`target/release/bundle/nsis/Sift_${version}_x64-setup.exe`, join("release-assets", packages["windows-x86_64"]));
  } finally {
    rmSync(config);
  }
}

export function writeLegacyManifest(version: string, notes: string, directory: string, repo: string): string[] {
  const attachedFiles = ["latest.json"];
  const platforms = Object.fromEntries(Object.entries(packages).map(([platform, file]) => {
    if (!statSync(join(directory, file)).isFile()) throw new Error(`Missing updater package for ${platform}: ${file}`);
    const signatureFile = `${file}.sig`;
    const signature = readFileSync(join(directory, signatureFile), "utf8").trim();
    if (!signature) throw new Error(`Empty updater signature: ${signatureFile}`);
    attachedFiles.push(file, signatureFile);
    return [platform, { signature, url: `https://github.com/${repo}/releases/download/${version}/${file}` }];
  }));
  writeFileSync(join(directory, "latest.json"), `${JSON.stringify({ version, notes, platforms }, null, 2)}\n`);
  return attachedFiles;
}

if (import.meta.main) {
  const [command, version, directory] = process.argv.slice(2);
  if (command === "package-windows") {
    packageWindows();
  } else if (command === "sign" && version && directory) {
    if (!process.env.TAURI_SIGNING_PRIVATE_KEY) throw new Error("Missing legacy updater signing key");
    for (const file of Object.values(packages)) {
      tauri(["signer", "sign", "--app-version", version, join(directory, file)]);
    }
  } else {
    throw new Error("Usage: legacyUpdate.ts package-windows | sign <version> <assets-dir>");
  }
}
