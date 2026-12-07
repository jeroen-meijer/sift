import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { keys, matchesBinding } from "../lib/bindings";
import {
  ipc, parseInvokeError, showAppError,
  type AnalysisProgress,
  type DbStats,
  type FolderNode,
  type LibraryChangedPayload,
  type OutputDevice,
  type TagNode,
} from "../lib/ipc";
import { analysisStore, rowChangesStore } from "../lib/liveStores";
import { invalidateRowPeaks } from "../lib/rowPeaks";
import { loadLibrary } from "../lib/loadLibrary";
import { revealMainWindow } from "../lib/revealWindow";
import { shellMode } from "../lib/shellMode";
import { useSettings } from "../lib/useSettings";
import { useWorkspaceWindow } from "../lib/useWorkspaceWindow";
import { readLibraryWorkspace, saveLibraryWorkspace } from "../lib/workspace";
import { bootMark, warmProfile } from "../lib/profile";
import { applyTheme } from "../theme";
import { groupByFolder } from "../lib/askIndex";
import { AskIndexToast } from "./AskIndexToast";
import { ErrorToast } from "./ErrorToast";
import { FirstLaunch } from "./FirstLaunch";
import { LibraryView } from "./LibraryView";
import { SettingsView } from "./SettingsView";
import { TagManagerView } from "./TagManagerView";
import { TitleBar } from "./TitleBar";
import { LibraryRecoveryDialog } from "./dialogs/LibraryRecoveryDialog";
import { OverlapFolderDialog } from "./dialogs/OverlapFolderDialog";
import { UpdateAvailableDialog } from "./dialogs/UpdateAvailableDialog";
import { useAppUpdate } from "../lib/useAppUpdate";
import { isDialogOpen } from "../ui/dialogStack";
import "../styles/base.css";
import "../ui/ui.css";
import "./shell.css";
import "./library.css";
import "./detail.css";
import "./views.css";

type View = "library" | "settings" | "tags";

/** Analyze progress re-renders at most this often. */
const PROGRESS_THROTTLE_MS = 500;
/** Row-level library changes refresh the status bar counts at most this often. */
const STATS_MIN_INTERVAL_MS = 10_000;

const EMPTY_STATS: DbStats = {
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

export function App() {
  const { t: tl } = useTranslation("library");
  const { settings, set: setSetting, setAnalysisRange, loaded } = useSettings();

  const [tagFilterRequest, setTagFilterRequest] = useState<{ path: string } | null>(null);
  const [inspectorOpen, setInspectorOpen] = useState(() => readLibraryWorkspace().inspectorOpen);
  const workspaceContent = useRef<HTMLDivElement>(null);
  const workspaceWindow = useWorkspaceWindow(workspaceContent);
  const windowReady = workspaceWindow.ready;
  useEffect(() => { saveLibraryWorkspace({ inspectorOpen }); }, [inspectorOpen]);
  const [view, setView] = useState<View>("library");
  /** null until the first db_stats round-trip. Not the same as zero roots. */
  const [bootFailed, setBootFailed] = useState(false);
  const [stats, setStats] = useState<DbStats | null>(null);
  const [folders, setFolders] = useState<FolderNode[]>([]);
  const [tags, setTags] = useState<TagNode[]>([]);
  const [outputDevices, setOutputDevices] = useState<OutputDevice[]>([]);
  const [refreshToken, setRefreshToken] = useState(0);

  const [askPaths, setAskPaths] = useState<string[]>([]);
  const [askVisible, setAskVisible] = useState(true);
  const [recoveryDismissed, setRecoveryDismissed] = useState(false);
  const [overlap, setOverlap] = useState<{
    reason: "nested" | "containsExisting";
    newLabel: string;
    existingLabel: string;
  } | null>(null);

  const mode = shellMode(loaded, stats);
  const updater = useAppUpdate(mode !== "boot");
  useEffect(() => {
    if (!inspectorOpen) return;
    const dismissInspector = (event: KeyboardEvent) => {
      if (event.defaultPrevented || !matchesBinding(event, keys.dismiss) || !window.matchMedia("(max-width: 555px)").matches || isDialogOpen()) return;
      if (document.querySelector(".menu, .popover, .omni-editor-anchor, .suggest-menu")) return;
      event.preventDefault();
      setInspectorOpen(false);
      document.querySelector<HTMLElement>(".titlebar-inspector")?.focus();
    };
    window.addEventListener("keydown", dismissInspector);
    return () => { window.removeEventListener("keydown", dismissInspector); };
  }, [inspectorOpen]);

  useLayoutEffect(() => {
    if (!loaded) return;
    applyTheme(settings.theme);
    bootMark("fe.theme_applied", settings.theme);
  }, [loaded, settings.theme]);

  /* Window starts hidden (tauri.conf visible:false). Show after shellMode leaves boot. */
  useLayoutEffect(() => {
    if (!windowReady || (mode === "boot" && !(loaded && bootFailed))) return;
    bootMark("fe.ready", `mode=${mode}`);
    void revealMainWindow();
  }, [mode, loaded, bootFailed, windowReady]);

  useEffect(() => {
    void warmProfile();
  }, []);

  const refreshLibrary = useCallback(() => {
    void loadLibrary({
      setStats: (next) => { setStats(next); setBootFailed(false); },
      setFolders,
      setTags,
    }).catch((err: unknown) => {
      showAppError(parseInvokeError(err));
      setBootFailed(true);
      bootMark("fe.library_refresh_failed", "");
    });
  }, []);

  useEffect(() => {
    refreshLibrary();
    void ipc.listOutputDevices().then(setOutputDevices).catch(console.error);
  }, [refreshLibrary]);

  /* Preferences shortcut; Esc is handled inside the settings dialog. */
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!matchesBinding(e, keys.preferences)) return;
      e.preventDefault();
      setView((current) => (current === "settings" ? "library" : "settings"));
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
    };
  }, []);

  /* Backend events: indexing, analysis, watcher. */
  useEffect(() => {
    const unlisteners: (() => void)[] = [];
    let cancelled = false;
    const trackListen = (promise: Promise<() => void>) => {
      void promise.then((unlisten) => {
        if (cancelled) unlisten();
        else unlisteners.push(unlisten);
      });
    };
    let bumpTimer: ReturnType<typeof setTimeout> | undefined;
    /** Structural change: refetch stats, tree, tags and the list. */
    const bump = () => {
      if (bumpTimer) clearTimeout(bumpTimer);
      bumpTimer = setTimeout(() => {
        refreshLibrary();
        setRefreshToken((n) => n + 1);
      }, 150);
    };

    /* db_stats only feeds counts in the status bar; refresh it at most every 10 s. */
    let lastStatsAt = 0;
    let statsTimer: ReturnType<typeof setTimeout> | undefined;
    const refreshStatsSoon = () => {
      if (statsTimer) return;
      const wait = Math.max(0, lastStatsAt + STATS_MIN_INTERVAL_MS - Date.now());
      statsTimer = setTimeout(() => {
        statsTimer = undefined;
        lastStatsAt = Date.now();
        void ipc.dbStats().then(setStats).catch(console.error);
      }, wait);
    };

    /* Progress arrives several times a second; the bar needs at most 2 updates a second. */
    let pendingProgress: AnalysisProgress | null = null;
    let progressTimer: ReturnType<typeof setTimeout> | undefined;
    let completionTimer: ReturnType<typeof setTimeout> | undefined;
    const applyProgress = (payload: AnalysisProgress) => {
      analysisStore.set({
        bar: payload.remaining === 0 && !payload.completed
          ? null : { done: payload.done, total: payload.total, completed: payload.completed ?? false },
        activeIds: payload.remaining === 0 ? new Set() : new Set(payload.active_ids),
      });
    };

    trackListen(
      listen<{ total: number }>("analysis-queue", ({ payload }) => {
        if (progressTimer) clearTimeout(progressTimer);
        if (completionTimer) clearTimeout(completionTimer);
        progressTimer = undefined;
        completionTimer = undefined;
        pendingProgress = null;
        analysisStore.set({ bar: { done: 0, total: payload.total }, activeIds: new Set() });
      }),
    );

    trackListen(
      listen<AnalysisProgress>("analysis-progress", ({ payload }) => {
        if (completionTimer) clearTimeout(completionTimer);
        completionTimer = undefined;
        if (payload.remaining === 0) {
          if (progressTimer) clearTimeout(progressTimer);
          progressTimer = undefined;
          pendingProgress = null;
          applyProgress(payload);
          if (payload.completed) {
            completionTimer = setTimeout(() => {
              analysisStore.set({ bar: null, activeIds: new Set() });
              completionTimer = undefined;
            }, 1800);
          }
          return;
        }
        pendingProgress = payload;
        if (progressTimer) return;
        progressTimer = setTimeout(() => {
          progressTimer = undefined;
          if (pendingProgress) applyProgress(pendingProgress);
          pendingProgress = null;
        }, PROGRESS_THROTTLE_MS);
      }),
    );

    trackListen(
      listen<LibraryChangedPayload>("library-changed", ({ payload }) => {
        if (payload.structural) {
          bump();
          return;
        }
        if (payload.sample_ids.length === 0) return;
        /* Analysis results or availability: patch rows in place, keep the tree. */
        invalidateRowPeaks(payload.sample_ids);
        const prev = rowChangesStore.get();
        rowChangesStore.set({ seq: prev.seq + 1, ids: payload.sample_ids });
        refreshStatsSoon();
      }),
    );

    trackListen(
      listen<{ paths: string[] }>("ask-index", ({ payload }) => {
        setAskPaths((prev) => [...new Set([...prev, ...payload.paths])]);
        setAskVisible(true);
      }),
    );

    return () => {
      cancelled = true;
      if (bumpTimer) clearTimeout(bumpTimer);
      if (statsTimer) clearTimeout(statsTimer);
      if (progressTimer) clearTimeout(progressTimer);
      if (completionTimer) clearTimeout(completionTimer);
      for (const off of unlisteners) off();
    };
  }, [refreshLibrary]);

  const addRoot = useCallback(() => {
    void open({ directory: true, multiple: false, title: tl("sidebar.addRoot") })
      .then(async (selected) => {
        if (typeof selected !== "string") return;
        const outcome = await ipc.addRoot(selected);
        if (outcome.kind === "overlap") {
          setOverlap({
            reason: outcome.reason,
            newLabel: outcome.newLabel,
            existingLabel: outcome.existingLabel,
          });
          return;
        }
        refreshLibrary();
      })
      .catch(console.error);
  }, [refreshLibrary, tl]);

  const respondAsk = useCallback(
    (paths: string[], index: boolean) => {
      void ipc
        .respondAskIndex(paths, index)
        .then(() => {
          setAskPaths((prev) => prev.filter((p) => !paths.includes(p)));
          if (index) {
            refreshLibrary();
            setRefreshToken((n) => n + 1);
          }
        })
        .catch(console.error);
    },
    [refreshLibrary],
  );

  const askGroups = groupByFolder(askPaths);
  const liveStats = stats ?? EMPTY_STATS;
  const showRecovery =
    !recoveryDismissed &&
    typeof liveStats.library_backup_path === "string" &&
    liveStats.library_backup_path.length > 0;

  return (
    <div className="app-shell">
      <TitleBar
        compact={workspaceWindow.compact}
        resizing={workspaceWindow.resizing}
        onToggleCompact={workspaceWindow.toggle}
        inLibrary={mode === "library"}
        inspectorOpen={inspectorOpen}
        onToggleInspector={() => { setInspectorOpen((value) => !value); }}
        onAddFolder={addRoot}
        onSettings={() => {
          setView("settings");
        }}
        onTags={() => {
          setView("tags");
        }}
      />

      {mode === "boot" && bootFailed && loaded ? (
        <main className="library-load-error">
          <h1>{tl("boot.error")}</h1>
          <button type="button" className="btn btn-primary" onClick={refreshLibrary}>{tl("boot.retry")}</button>
        </main>
      ) : null}

      {mode === "empty" ? <FirstLaunch onAddFolder={addRoot} /> : null}

      {mode === "library" ? (
        <div className="workspace-content" ref={workspaceContent}>
          <LibraryView
            settings={settings}
            onSettingChange={setSetting}
            stats={liveStats}
            folders={folders}
            tags={tags}
            refreshToken={refreshToken}
            onRefreshLibrary={refreshLibrary}
            onAddRoot={addRoot}
            waitingFiles={askPaths.length}
            onReviewFiles={() => { setAskVisible(true); }}
            onManageTags={() => {
              setView("tags");
            }}
            inspectorOpen={inspectorOpen}
            tagFilterRequest={tagFilterRequest}
            outputDevices={outputDevices}
            onSettings={() => { setView("settings"); }}
          />
        </div>
      ) : null}

      {view === "settings" ? (
        <SettingsView
          settings={settings}
          onChange={setSetting}
          outputDevices={outputDevices}
          updater={updater}
          onAnalysisRangeChange={setAnalysisRange}
          stats={liveStats}
          onClose={() => {
            setView("library");
          }}
          onClearCache={() => {
            void ipc.clearJitCache().then(refreshLibrary).catch(console.error);
          }}
          onChangeCacheDir={() => {
            void open({ directory: true, multiple: false })
              .then((selected) => {
                if (typeof selected !== "string") return;
                return ipc.setClipsDir(selected).then(refreshLibrary);
              })
              .catch(console.error);
          }}
          onPurgeMissing={() => {
            void ipc
              .purgeMissing()
              .then(() => {
                refreshLibrary();
                setRefreshToken((n) => n + 1);
              })
              .catch(console.error);
          }}
        />
      ) : null}

      {view === "tags" ? (
        <TagManagerView
          tags={tags}
          onFilter={(path) => {
            setTagFilterRequest({ path });
            setView("library");
          }}
          onRefresh={() => {
            refreshLibrary();
            setRefreshToken((n) => n + 1);
          }}
          onClose={() => {
            setView("library");
          }}
        />
      ) : null}

      {askVisible && askGroups.length > 0 ? (
        <AskIndexToast
          groups={askGroups}
          onRespond={respondAsk}
          onDismiss={() => {
            setAskVisible(false);
          }}
        />
      ) : null}

      <ErrorToast />

      {updater.showPrompt ? <UpdateAvailableDialog updater={updater} /> : null}

      {showRecovery ? (
        <LibraryRecoveryDialog
          backupPath={liveStats.library_backup_path ?? ""}
          migrateError={liveStats.library_open_error ?? ""}
          onContinue={() => {
            setRecoveryDismissed(true);
          }}
        />
      ) : null}

      {overlap != null ? (
        <OverlapFolderDialog
          reason={overlap.reason}
          newLabel={overlap.newLabel}
          existingLabel={overlap.existingLabel}
          onClose={() => {
            setOverlap(null);
          }}
        />
      ) : null}
    </div>
  );
}
