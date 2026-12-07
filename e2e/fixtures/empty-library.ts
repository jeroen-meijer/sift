import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import type { DbStats } from "../../src/lib/ipc";

const emptyLibrary: DbStats = {
  roots: 0,
  samples: 0,
  missing: 0,
  tags: 0,
  data_dir: "",
  clips_dir: "",
  clips_bytes: 0,
  library_backup_path: null,
  library_open_error: null,
};

mockIPC((command) => {
  switch (command) {
    case "get_settings": return {};
    case "db_stats": return emptyLibrary;
    case "folder_tree":
    case "list_tags":
    case "list_output_devices": return [];
    case "plugin:app|version": return "0.5.3";
    default: return null;
  }
}, { shouldMockEvents: true });
mockWindows("main");

await import("../../src/main");
