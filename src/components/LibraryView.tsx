import { save } from "@tauri-apps/plugin-dialog";
import { readLibraryWorkspace, saveLibraryWorkspace } from "../lib/workspace";
import { openPath, revealItemInDir } from "@tauri-apps/plugin-opener";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { keys, matchesBinding, primaryModHeld, shiftHeld as isShiftHeld } from "../lib/bindings";
import { bpmFromBeats } from "../lib/bpm";
import { mergeColumnWidths, type ColumnWidths, type TableColumn } from "../lib/columnWidths";
import { mergeColumnOrder } from "../lib/columnOrder";
import { matchesHotkey } from "../lib/hotkey";
import {
  flattenTags, ipc, parseInvokeError, showAppError,
  type AppSettings,
  type CustomAnalysisOpts,
  type DbStats,
  type FolderNode,
  type PeakData,
  type OutputDevice,
  type SampleRow,
  type SortColumn,
  type TagNode,
} from "../lib/ipc";
import { playheadStore, rowChangesStore } from "../lib/liveStores";
import { patchRows } from "../lib/patchRows";
import { initialPlayheadPoll, reducePlayheadPoll } from "../lib/playheadPoll";
import { getRowPeaks } from "../lib/rowPeaks";
import { bootMark, isProfileOn, profileEvent, profileMark, useRenderTiming } from "../lib/profile";
import { useStableCallback } from "../lib/useStableCallback";
import { DetailPane } from "./DetailPane";
import { FolderSidebar } from "./FolderSidebar";
import { EMPTY_OMNI, OPTIONAL_COLUMNS, omniHasQuery, type OmniState, type OptionalColumn } from "../lib/omni";
import { storedKeyToOmni } from "../lib/omniKey";
import { omniToSampleQuery } from "../lib/omniToQuery";
import { useFacetCache } from "../lib/useFacetCache";
import { OmniSearch } from "./OmniSearch";
import { SampleInspector } from "./SampleInspector";
import { SampleMenu, type SampleAction } from "./SampleMenu";
import { type FolderAction } from "./FolderMenu";
import { SampleTable, type SampleTableScrollApi } from "./SampleTable";
import { SelectionBar } from "./SelectionBar";
import { StatusBar } from "./StatusBar";
import { CustomAnalysisDialog } from "./dialogs/CustomAnalysisDialog";
import { RemoveMissingDialog } from "./dialogs/RemoveMissingDialog";
import { RemoveRootDialog } from "./dialogs/RemoveRootDialog";
import { TagPickerDialog } from "./dialogs/TagPickerDialog";
import type { Selection } from "./WaveformView";
import { isDialogOpen } from "../ui/dialogStack";

const PLAYHEAD_POLL_MS = 50;
/** Cap for unscoped / broad list_samples. Covers a 20k library; D3 windows later. */
const LIST_SAMPLES_LIMIT = 25_000;
/** Wait for the selection to settle before writing a clip for it. */
const CLIP_RENDER_DEBOUNCE_MS = 250;
const MIN_CLIP_SECS = 0.01;
/** Neighbors longer than this are not decoded ahead of time. */
const PREFETCH_MAX_DURATION_MS = 30_000;

/** First successful list_samples after process start (boot profile mark). */
let firstListBootLogged = false;

type Dialog =
  | { kind: "removeRoot"; node: FolderNode }
  | { kind: "removeMissing"; sample: SampleRow }
  | { kind: "customAnalysis"; targets: SampleRow[] }
  | { kind: "tags"; targets: SampleRow[] };

interface Props {
  settings: AppSettings;
  onSettingChange: <K extends keyof AppSettings>(key: K, value: AppSettings[K]) => void;
  stats: DbStats;
  folders: FolderNode[];
  tags: TagNode[];
  /** Bumped by the shell whenever the library changed underneath us. */
  refreshToken: number;
  onRefreshLibrary: () => void;
  onAddRoot: () => void;
  waitingFiles: number;
  onReviewFiles: () => void;
  onManageTags: () => void;
  onSettings: () => void;
  inspectorOpen: boolean;
  outputDevices: OutputDevice[];
  tagFilterRequest: { path: string } | null;
}

export function LibraryView({
  settings,
  onSettingChange,
  stats,
  folders,
  tags,
  refreshToken,
  onRefreshLibrary,
  onAddRoot,
  waitingFiles,
  onReviewFiles,
  onManageTags,
  onSettings,
  inspectorOpen,
  outputDevices,
  tagFilterRequest,
}: Props) {
  const { t } = useTranslation("library");
  useRenderTiming("LibraryView");
  const [savedWorkspace] = useState(readLibraryWorkspace);
  const [omni, setOmni] = useState<OmniState>(savedWorkspace.search);
  const lastTags = useRef(tags);
  useEffect(() => {
    const old = lastTags.current;
    lastTags.current = tags;
    if (old === tags || old.length === 0) return;
    const updated = new Map(flattenTags(tags).map(({ node }) => [node.id, node.path]));
    const moved = new Map(flattenTags(old).map(({ node }) => [node.path, updated.get(node.id) ?? null]));
    const remap = (paths: string[]) => paths.flatMap((path) => moved.has(path) ? moved.get(path) ?? [] : path);
    setOmni((current) => ({ ...current, tagsInclude: remap(current.tagsInclude), tagsExclude: remap(current.tagsExclude) }));
  }, [tags]);
  useEffect(() => {
    if (!tagFilterRequest) return;
    const { path } = tagFilterRequest;
    setOmni((current) => ({
      ...current,
      tagsInclude: [...new Set([...current.tagsInclude, path])],
      tagsExclude: current.tagsExclude.filter((tag) => tag !== path),
    }));
  }, [tagFilterRequest]);
  const [samples, setSamples] = useState<SampleRow[]>([]);
  const [samplesLoading, setSamplesLoading] = useState(true);
  const [editorKind, setEditorKind] = useState<"tag" | "bpm" | "key" | "type" | null>(null);
  const omniInputRef = useRef<HTMLInputElement>(null);
  const [selectedIds, setSelectedIds] = useState<Set<number>>(() => new Set());
  const [focusedId, setFocusedId] = useState<number | null>(null);
  const [draftFilterOptions, setDraftFilterOptions] = useState<{ halfDouble: boolean; relativeKey: boolean } | null>(null);
  const halfDouble = draftFilterOptions?.halfDouble ?? settings.half_double_bpm;
  const relativeKey = draftFilterOptions?.relativeKey ?? settings.relative_key;
  const [favoritesOnly, setFavoritesOnly] = useState(savedWorkspace.favoritesOnly);
  useEffect(() => {
    if (editorKind == null) saveLibraryWorkspace({ search: omni, favoritesOnly });
    else saveLibraryWorkspace({ favoritesOnly });
  }, [omni, favoritesOnly, editorKind]);
  const hiddenColumns = useMemo(() => {
    const hidden = new Set(OPTIONAL_COLUMNS.filter((column) => column !== "wave" && settings.hidden_columns.includes(column)));
    if (!settings.row_waveforms) hidden.add("wave");
    return hidden;
  }, [settings.hidden_columns, settings.row_waveforms]);
  const [peaks, setPeaks] = useState<PeakData | null>(null);
  const [selection, setSelection] = useState<Selection | null>(null);
  const clipGeneration = useRef(0);
  const [playingId, setPlayingId] = useState<number | null>(null);
  const [previewPlaying, setPreviewPlaying] = useState(false);
  const [clipPath, setClipPath] = useState<string | null>(null);
  /** Scrubbing a row wave must not be overwritten by play-on-select from 0. */
  const skipPlayOnSelect = useRef(false);
  const [menu, setMenu] = useState<{
    x: number;
    y: number;
    sample: SampleRow;
    openPanel?: "key" | "bpm";
    single?: boolean;
  } | null>(null);
  const [dialog, setDialog] = useState<Dialog | null>(null);
  const shiftHeld = useRef(false);
  const samplesRef = useRef<SampleRow[]>([]);
  const listGen = useRef(0);
  const selectedAtLaunch = useRef(false);
  const peaksGen = useRef(0);
  const listApplyAt = useRef<{ at: number; n: number } | null>(null);
  /** Folder whose cloud rows were last re-statted (availability check). */
  const availCheckedFolder = useRef<string | null>(null);
  const tableScrollRef = useRef<SampleTableScrollApi | null>(null);
  /** After showParent (or similar), scroll this id into view once the list loads. */
  const pendingScrollId = useRef<number | null>(null);
  /** With `omni.folder`, lets the sidebar expand/scroll again for the same path. */
  const [folderReveal, setFolderReveal] = useState(0);
  const [hoverPreviewHeld, setHoverPreviewHeld] = useState(false);

  /*
   * The detail pane follows the sample you picked, not the current list: a
   * search or folder change that filters it out must not clear the pane (or
   * stop showing what is playing). `focusedRow` keeps the last known row; it
   * changes when you pick another sample, when the row changes (for example
   * it goes missing), or when the sample is deleted.
   */
  const [focusedRow, setFocusedRow] = useState<SampleRow | null>(null);
  const inList = useMemo(
    () => (focusedId == null ? null : (samples.find((s) => s.id === focusedId) ?? null)),
    [samples, focusedId],
  );
  const focused = inList ?? (focusedRow?.id === focusedId ? focusedRow : null);
  const filtered = omniHasQuery(omni) || favoritesOnly;

  useEffect(() => {
    samplesRef.current = samples;
  }, [samples]);

  /* Keep the detail row fresh while it is in the list; when it is not (search,
   * folder change), ask the backend once: deleted clears it, anything else
   * (including "missing") updates it. */
  useEffect(() => {
    if (focusedId == null) {
      setFocusedRow(null);
      return;
    }
    if (inList) {
      setFocusedRow(inList);
      return;
    }
    let alive = true;
    void ipc
      .getSamples([focusedId])
      .then(([row]) => {
        if (!alive) return;
        if (row) setFocusedRow(row);
        else setFocusedId(null);
      })
      .catch(console.error);
    return () => {
      alive = false;
    };
    /* refreshToken: a structural change (deleted, gone missing) re-checks it. */
  }, [focusedId, inList, refreshToken]);

  /* ── data ──────────────────────────────────────────────────────────── */

  const refreshSamples = useCallback(async () => {
    /* Keep showing rows while a filter refreshes; only spin when the list is empty. */
    if (samplesRef.current.length === 0) setSamplesLoading(true);
    const gen = ++listGen.current;
    try {
      const t0 = performance.now();
      const rows = await ipc.listSamples(
        omniToSampleQuery(omni, {
          favoritesOnly,
          halfDouble,
          relativeKey,
          sortColumn: settings.sort_column,
          sortDirection: settings.sort_direction,
          limit: LIST_SAMPLES_LIMIT,
        }),
      );
      if (gen !== listGen.current) return;
      const applyAt = performance.now();
      setSamples(rows);
      if (!selectedAtLaunch.current && rows[0]) {
        selectedAtLaunch.current = true;
        const id = rows[0].id;
        setFocusedId(id);
        setSelectedIds(new Set([id]));
      }
      if (!firstListBootLogged) {
        firstListBootLogged = true;
        bootMark("fe.first_list", `n=${String(rows.length)} ipc_ms=${(applyAt - t0).toFixed(1)}`);
      }
      if (isProfileOn()) {
        /* Round trip of the list IPC (Rust time is `ipc.list_samples`). */
        profileMark(
          "fe.list_ipc",
          applyAt - t0,
          `n=${String(rows.length)} folder=${omni.folder ?? ""}`,
        );
        listApplyAt.current = { at: applyAt, n: rows.length };
      }
      /* Re-stat cloud rows once per folder open, not on every refresh. */
      const folderKey = omni.folder ?? "";
      if (availCheckedFolder.current === folderKey) return;
      availCheckedFolder.current = folderKey;
      const cloudPaths = rows
        .filter((r) => r.availability === "cloud" || r.availability === "unknown")
        .map((r) => r.path)
        .slice(0, 200);
      if (cloudPaths.length > 0) {
        if (isProfileOn()) {
          profileEvent("fe.avail_refresh_start", `n=${String(cloudPaths.length)}`);
        }
        const refreshAt = performance.now();
        void ipc
          .refreshSampleAvailability(cloudPaths)
          .then((changed) => {
            if (isProfileOn()) {
              profileMark(
                "fe.avail_refresh",
                performance.now() - refreshAt,
                `paths=${String(cloudPaths.length)} changed=${String(changed)}`,
              );
            }
          })
          .catch(() => {
            /* ignore */
          });
      }
    } finally {
      setSamplesLoading(false);
    }
  }, [
    omni,
    favoritesOnly,
    halfDouble,
    relativeKey,
    settings.sort_column,
    settings.sort_direction,
  ]);

  useEffect(() => {
    void refreshSamples().catch(console.error);
  }, [refreshSamples, refreshToken]);

  /* Facet counts for open editors: same filters minus that dimension. */
  const facetRows = useFacetCache({
    omni,
    editorKind,
    favoritesOnly,
    halfDouble,
    relativeKey,
    libraryEpoch: refreshToken,
    limit: LIST_SAMPLES_LIMIT,
  });

  const facetBpms = useMemo(
    () => facetRows.map((r) => r.bpm).filter((b): b is number => b != null && b > 0),
    [facetRows],
  );
  const facetRootCounts = useMemo(() => {
    const counts = Array.from({ length: 12 }, () => 0);
    for (const row of facetRows) {
      if (!row.key_name) continue;
      const key = storedKeyToOmni(row.key_name);
      if (!key) continue;
      counts[key.pitchClass] = (counts[key.pitchClass] ?? 0) + 1;
    }
    return counts;
  }, [facetRows]);
  const facetTagCounts = useMemo(() => {
    const map = new Map<string, number>();
    for (const row of facetRows) {
      for (const tag of row.tags) {
        map.set(tag.path, (map.get(tag.path) ?? 0) + 1);
        /* Also credit ancestors so Drums counts Kick samples. */
        const parts = tag.path.split("/");
        for (let i = 1; i < parts.length; i++) {
          const ancestor = parts.slice(0, i).join("/");
          map.set(ancestor, (map.get(ancestor) ?? 0) + 1);
        }
      }
    }
    return map;
  }, [facetRows]);

  /* fe.list_commit: from setSamples to the table committed (profile builds). */
  useLayoutEffect(() => {
    const pending = listApplyAt.current;
    if (!pending) return;
    listApplyAt.current = null;
    profileMark("fe.list_commit", performance.now() - pending.at, `n=${String(pending.n)}`);
  }, [samples]);

  /* Keep showParent (and similar) selection on screen once the list contains it. */
  useLayoutEffect(() => {
    const id = pendingScrollId.current;
    if (id == null) return;
    const idx = samples.findIndex((s) => s.id === id);
    if (idx < 0) return;
    pendingScrollId.current = null;
    tableScrollRef.current?.scrollToIndex(idx);
  }, [samples]);

  /** Full refresh: list, tree, stats and tags. For structural changes only. */
  const reload = useCallback(() => {
    void refreshSamples().catch(console.error);
    onRefreshLibrary();
  }, [refreshSamples, onRefreshLibrary]);

  /** Refetch these rows and swap them in place; the rest of the list is untouched. */
  const patchFromServer = useCallback((ids: number[]) => {
    if (ids.length === 0) return;
    void ipc
      .getSamples(ids)
      .then((rows) => {
        setSamples((prev) => patchRows(prev, rows));
      })
      .catch(console.error);
  }, []);

  /* Analysis results / availability flips from the backend: patch visible rows,
   * and reload the detail waveform when the focused sample was just analyzed. */
  const focusedIdRef = useRef<number | null>(null);
  useEffect(() => {
    focusedIdRef.current = focusedId;
  }, [focusedId]);
  useEffect(
    () =>
      rowChangesStore.subscribe(() => {
        const { ids } = rowChangesStore.get();
        const present = new Set(samplesRef.current.map((s) => s.id));
        const hit = ids.filter((id) => present.has(id));
        patchFromServer(hit);
        const focusId = focusedIdRef.current;
        if (focusId != null && ids.includes(focusId) && !present.has(focusId)) {
          /* The detail row is filtered out of the list: refresh it directly. */
          void ipc
            .getSamples([focusId])
            .then(([row]) => {
              if (row && focusedIdRef.current === focusId) setFocusedRow(row);
            })
            .catch(console.error);
        }
        if (focusId != null && ids.includes(focusId)) {
          void ipc
            .getPeaks(focusId)
            .then((data) => {
              if (focusedIdRef.current === focusId && data.bucket_count > 0) setPeaks(data);
            })
            .catch(() => undefined);
        }
      }),
    [patchFromServer],
  );

  /* ── preview ───────────────────────────────────────────────────────── */

  const play = useCallback(
    (
      sampleId: number,
      startSecs: number | null,
      region?: { start: number; end: number } | null,
    ) => {
      const row = samplesRef.current.find((s) => s.id === sampleId);
      if (row && (row.missing || row.availability !== "local")) return;
      setPlayingId(sampleId);
      void ipc.play(sampleId, startSecs, region).catch((err: unknown) => {
        console.error(err);
        /* Play never started on the engine. Clear the optimistic playingId. */
        setPlayingId((current) => (current === sampleId ? null : current));
      });
    },
    [],
  );

  /** Region to loop, only when the focused sample is a loop with a selection. */
  const loopRegion = useCallback(
    (sample: SampleRow | null | undefined, sel: Selection | null) => {
      if (sample?.sample_type !== "loop" || !sel) return null;
      if (sel.end - sel.start < MIN_CLIP_SECS) return null;
      return sel;
    },
    [],
  );

  useEffect(() => {
    if (focusedId == null) {
      setPeaks(null);
      setSelection(null);
      return;
    }
    setSelection(null);
    const focusedRow = samplesRef.current.find((s) => s.id === focusedId);
    if (!focusedRow || focusedRow.missing || focusedRow.availability !== "local") {
      setPeaks(null);
      return;
    }
    /* Warm only the next row, and only short files: a full decode of a long
     * file on every selection change cost memory and CPU for a guess. */
    const idx = samplesRef.current.findIndex((s) => s.id === focusedId);
    const warmIds: number[] = [];
    const next = samplesRef.current[idx + 1];
    if (
      next &&
      !next.missing &&
      next.availability === "local" &&
      next.duration_ms != null &&
      next.duration_ms <= PREFETCH_MAX_DURATION_MS
    ) {
      warmIds.push(next.id);
    }
    void ipc.prefetchDecode(warmIds).catch(() => {
      /* best-effort */
    });
    /* Waits for analysis when the sample has no peakfile yet (front of the queue). */
    const gen = ++peaksGen.current;
    void ipc
      .getPeaks(focusedId, true)
      .then((data) => {
        if (gen !== peaksGen.current) return;
        setPeaks(data);
      })
      .catch(() => {
        if (gen !== peaksGen.current) return;
        setPeaks(null);
      });
    if (skipPlayOnSelect.current) {
      skipPlayOnSelect.current = false;
      return;
    }
    if (settings.play_on_select) play(focusedId, null, null);
  }, [focusedId, settings.play_on_select, play]);

  /* Poll the engine for a truth sample, then interpolate between ticks with
   * rAF so the playhead stays smooth on high-refresh displays. */
  useEffect(() => {
    if (playingId == null) {
      playheadStore.set(null);
      setPreviewPlaying(false);
      return;
    }
    let pollTimer = 0;
    let raf = 0;
    let alive = true;
    let anchorSecs = 0;
    let anchorAt = performance.now();
    let moving = false;
    let poll = initialPlayheadPoll();

    const paint = (now: number) => {
      if (!alive) return;
      const secs = moving ? anchorSecs + (now - anchorAt) / 1000 : anchorSecs;
      /* Store write, not React state: only the playhead elements move. */
      playheadStore.set(secs);
      raf = window.requestAnimationFrame(paint);
    };

    const tick = () => {
      void ipc
        .playbackState()
        .then((state) => {
          if (!alive) return;
          poll = reducePlayheadPoll(poll, state);
          anchorSecs = poll.positionSecs;
          anchorAt = performance.now();
          moving = poll.playing;
          setPreviewPlaying((prev) => (prev === poll.playing ? prev : poll.playing));
          if (poll.clearPlayingId) setPlayingId(null);
        })
        .catch(() => undefined);
      pollTimer = window.setTimeout(tick, PLAYHEAD_POLL_MS);
    };

    tick();
    raf = window.requestAnimationFrame(paint);
    return () => {
      alive = false;
      window.clearTimeout(pollTimer);
      window.cancelAnimationFrame(raf);
    };
  }, [playingId]);

  const snapSecs = useCallback(
    (secs: number) => {
      const bpm = focused?.bpm;
      if (shiftHeld.current || settings.snap === "None" || settings.snap === "ZeroCrossing" || bpm == null || bpm <= 0) return secs;
      const divisor = settings.snap === "1/4" ? 1 : settings.snap === "1/8" ? 2 : 4;
      const grid = 60 / bpm / divisor;
      return Math.round(secs / grid) * grid;
    },
    [focused, settings.snap],
  );

  /* ── selection ─────────────────────────────────────────────────────── */

  const selectRow = useCallback(
    (id: number, e: React.MouseEvent | React.KeyboardEvent) => {
      const mod = "metaKey" in e && primaryModHeld(e);
      const shift = "shiftKey" in e && isShiftHeld(e);
      /* Context menu selects the row but must not kick play-on-select. */
      const fromContextMenu = "type" in e && e.type === "contextmenu";
      /* Re-clicking the focused row restarts preview (Enter-equivalent). */
      if (id === focusedId && !mod && !shift && !fromContextMenu) {
        const row = samples.find((s) => s.id === id) ?? null;
        const region = loopRegion(row, selection);
        play(id, region?.start ?? null, region);
      }
      if (fromContextMenu) skipPlayOnSelect.current = true;
      setFocusedId(id);
      setSelectedIds((prev) => {
        if (mod) {
          const next = new Set(prev);
          if (!next.delete(id)) next.add(id);
          return next;
        }
        if (shift && focusedId != null) {
          const from = samples.findIndex((s) => s.id === focusedId);
          const to = samples.findIndex((s) => s.id === id);
          if (from >= 0 && to >= 0) {
            const next = new Set(prev);
            for (let i = Math.min(from, to); i <= Math.max(from, to); i++) {
              const row = samples[i];
              if (row) next.add(row.id);
            }
            return next;
          }
        }
        return new Set([id]);
      });
    },
    [focusedId, samples, selection, play, loopRegion],
  );

  const selectedSamples = useMemo(
    () => samples.filter((s) => selectedIds.has(s.id)),
    [samples, selectedIds],
  );

  const targetSamples = useCallback(
    (sample: SampleRow) => (selectedIds.has(sample.id) ? selectedSamples : [sample]),
    [selectedIds, selectedSamples],
  );

  /* ── drag ──────────────────────────────────────────────────────────── */

  const dragSelected = useCallback(() => {
    const paths = selectedSamples.filter((s) => !s.missing).map((s) => s.path);
    if (paths.length > 0) void ipc.startDrag(paths).catch(console.error);
  }, [selectedSamples]);

  /*
   * Render the clip once the selection settles. Decoding inside dragstart is
   * too late: macOS drops the drag session before the decode finishes.
   */
  useEffect(() => {
    setClipPath(null);
    if (focusedId == null || !selection || selection.end - selection.start < MIN_CLIP_SECS) return;
    let alive = true;
    const timer = window.setTimeout(() => {
      void ipc
        .renderClip(focusedId, selection.start, selection.end)
        .then((path) => {
          if (alive) setClipPath(path);
        })
        .catch(console.error);
    }, CLIP_RENDER_DEBOUNCE_MS);
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [focusedId, selection]);

  const dragClip = useCallback(() => {
    if (clipPath) void ipc.startDrag([clipPath]).catch(console.error);
  }, [clipPath]);

  /* ── actions ───────────────────────────────────────────────────────── */

  const analyze = useCallback(
    (ids: number[], custom: CustomAnalysisOpts | null) => {
      if (ids.length === 0) return;
      void ipc.analyze(ids, custom).catch(console.error);
    },
    [],
  );

  const toggleFavorite = useCallback(
    (id: number, favorite: boolean) => {
      /* Flip the star right away, then reconcile with the stored row. */
      setSamples((prev) => prev.map((s) => (s.id === id ? { ...s, favorite } : s)));
      void ipc
        .setFavorite(id, favorite)
        .then(() => {
          patchFromServer([id]);
        })
        .catch(console.error);
    },
    [patchFromServer],
  );

  const runAction = useCallback(
    (action: SampleAction, sample: SampleRow, single = false) => {
      const targets = single ? [sample] : targetSamples(sample);
      switch (action) {
        case "open":
          void openPath(sample.path).catch(console.error);
          break;
        case "favorite": {
          const next = !sample.favorite;
          const ids = targets.map((s) => s.id);
          void Promise.all(ids.map((id) => ipc.setFavorite(id, next)))
            .then(() => {
              patchFromServer(ids);
            })
            .catch(console.error);
          break;
        }
        case "tags":
          setDialog({ kind: "tags", targets });
          break;
        case "type:loop":
        case "type:one-shot":
        case "type:none": {
          const value = action === "type:none" ? null : action.slice("type:".length);
          const ids = targets.map((s) => s.id);
          void Promise.all(ids.map((id) => ipc.setType(id, value)))
            .then(() => {
              patchFromServer(ids);
            })
            .catch(console.error);
          break;
        }
        case "showParent":
          pendingScrollId.current = sample.id;
          setFocusedId(sample.id);
          setSelectedIds(new Set([sample.id]));
          setFavoritesOnly(false);
          setOmni({ ...EMPTY_OMNI, folder: sample.parent_path });
          setFolderReveal((n) => n + 1);
          break;
        case "findSimilar":
          setOmni((prev) => {
            let next = { ...prev };
            if (sample.bpm != null && sample.bpm > 0) {
              const rounded = Math.round(sample.bpm);
              next = { ...next, bpmMin: rounded - 3, bpmMax: rounded + 3 };
            }
            if (sample.key_name) {
              const key = storedKeyToOmni(sample.key_name);
              if (key) next = { ...next, key };
            }
            return next;
          });
          break;
        case "reveal":
          void revealItemInDir(sample.path).catch(console.error);
          break;
        case "copyPath":
          void navigator.clipboard.writeText(targets.map((s) => s.path).join("\n"));
          break;
        case "copyFilename":
          void navigator.clipboard.writeText(targets.map((s) => s.filename).join("\n"));
          break;
        case "reanalyze":
          analyze(
            targets.filter((s) => !s.missing).map((s) => s.id),
            null,
          );
          break;
        case "customAnalysis":
          setDialog({ kind: "customAnalysis", targets: targets.filter((sample) => sample.availability === "local" && !sample.missing) });
          break;
        case "removeMissing":
          setDialog({ kind: "removeMissing", sample });
          break;
      }
    },
    [analyze, patchFromServer, targetSamples],
  );

  const menuTargets = useMemo(
    () => (menu ? menu.single ? [menu.sample] : targetSamples(menu.sample) : []),
    [menu, targetSamples],
  );

  const setBpmOn = useCallback(
    (rows: SampleRow[], bpm: number | null) => {
      if (rows.length === 0) return;
      void Promise.all(rows.map((row) => ipc.setBpm(row.id, bpm)))
        .then(() => {
          patchFromServer(rows.map((row) => row.id));
        })
        .catch(console.error);
    },
    [patchFromServer],
  );

  /** Each row gets the BPM its own length implies, so a mixed selection works. */
  const setBpmFromBeats = useCallback(
    (rows: SampleRow[], beats: number) => {
      const edits = rows
        .map((row) => ({ id: row.id, bpm: bpmFromBeats(row.duration_ms, beats, settings.bpm_round_whole) }))
        .filter((edit): edit is { id: number; bpm: number } => edit.bpm != null);
      if (edits.length === 0) return;
      void Promise.all(edits.map((edit) => ipc.setBpm(edit.id, edit.bpm)))
        .then(() => {
          patchFromServer(edits.map((edit) => edit.id));
        })
        .catch(console.error);
    },
    [patchFromServer, settings.bpm_round_whole],
  );

  /* ── keyboard ──────────────────────────────────────────────────────── */

  const resolveSelection = useStableCallback((force = false, bounds: Selection | null = selection) => {
    if (focusedId == null || !bounds || (!force && (settings.snap !== "ZeroCrossing" || shiftHeld.current))) return;
    const generation = ++clipGeneration.current;
    const currentPeaks = peaksGen.current;
    void ipc.snapZeroCrossings(focusedId, [bounds.start, bounds.end]).then(([start, end]) => {
      if (generation !== clipGeneration.current || currentPeaks !== peaksGen.current || start == null || end == null || end <= start) return;
      setSelection((current) => current === bounds ? { start, end } : current);
      if (playingId === focusedId && settings.loop_preview) void ipc.setPlayRegion({ start, end }).catch(console.error);
    }).catch((error: unknown) => { showAppError(parseInvokeError(error)); });
  });

  useEffect(() => {
    const isTyping = (target: EventTarget | null) =>
      target instanceof HTMLInputElement ||
      target instanceof HTMLTextAreaElement ||
      target instanceof HTMLSelectElement;

    const onKeyDown = (e: KeyboardEvent) => {
      shiftHeld.current = isShiftHeld(e);
      if (matchesHotkey(e, settings.hold_hover_hotkey)) {
        e.preventDefault();
        setHoverPreviewHeld(true);
        return;
      }
      if (isTyping(e.target)) return;

      /* Undo/redo stay available while a dialog is open (unless typing). */
      if (matchesBinding(e, keys.redo)) {
        e.preventDefault();
        void ipc.redo().then((ok) => {
          if (ok) void refreshSamples().catch(console.error);
        });
        return;
      }
      if (matchesBinding(e, keys.undo)) {
        e.preventDefault();
        void ipc.undo().then((ok) => {
          if (ok) void refreshSamples().catch(console.error);
        });
        return;
      }

      if (isDialogOpen() || menu != null) return;

      if (matchesBinding(e, keys.open) && focused) {
        e.preventDefault();
        void openPath(focused.path).catch(console.error);
        return;
      }
      if (matchesBinding(e, keys.reveal) && focused) {
        e.preventDefault();
        void revealItemInDir(focused.path).catch(console.error);
        return;
      }
      if (matchesBinding(e, keys.copyPath) && selectedSamples.length > 0) {
        e.preventDefault();
        void navigator.clipboard.writeText(selectedSamples.map((s) => s.path).join("\n"));
        return;
      }
      if (matchesBinding(e, keys.copyFilename) && selectedSamples.length > 0) {
        e.preventDefault();
        void navigator.clipboard.writeText(selectedSamples.map((s) => s.filename).join("\n"));
        return;
      }
      if (primaryModHeld(e)) return;

      if (e.key === "/" && !e.shiftKey) {
        e.preventDefault();
        omniInputRef.current?.focus();
        return;
      }

      if (matchesBinding(e, keys.favorite) && focused) {
        e.preventDefault();
        e.stopPropagation();
        runAction("favorite", focused);
        return;
      }
      if (matchesBinding(e, keys.tags) && focused) {
        e.preventDefault();
        e.stopPropagation();
        runAction("tags", focused);
        return;
      }
      if (matchesBinding(e, keys.cycleType) && focused) {
        e.preventDefault();
        e.stopPropagation();
        const order = [null, "loop", "one-shot"] as const;
        const idx = order.findIndex((value) => value === focused.sample_type);
        const next = order[(idx < 0 ? 0 : idx + 1) % order.length] ?? null;
        const action =
          next == null ? "type:none" : next === "loop" ? "type:loop" : "type:one-shot";
        runAction(action, focused);
        return;
      }
      if ((matchesBinding(e, keys.setKey) || matchesBinding(e, keys.setBpm)) && focused) {
        e.preventDefault();
        e.stopPropagation();
        const el = document.querySelector(`[data-sample-id="${String(focused.id)}"]`);
        const rect = el instanceof HTMLElement ? el.getBoundingClientRect() : null;
        setMenu({
          x: rect ? rect.left + 48 : Math.round(window.innerWidth / 2 - 100),
          y: rect ? rect.bottom - 2 : Math.round(window.innerHeight / 3),
          sample: focused,
          openPanel: matchesBinding(e, keys.setKey) ? "key" : "bpm",
        });
        return;
      }
      if (matchesBinding(e, keys.zeroCrossing)) {
        e.preventDefault();
        resolveSelection(true);
        return;
      }
      if (matchesBinding(e, keys.play) && focusedId != null) {
        e.preventDefault();
        const region = loopRegion(focused, selection);
        play(focusedId, region?.start ?? 0, region);
        return;
      }
      if (matchesBinding(e, keys.pause)) {
        e.preventDefault();
        void ipc
          .playbackState()
          .then((state) => (state.playing ? ipc.pause() : ipc.resume()))
          .catch(console.error);
        return;
      }
      if (matchesBinding(e, keys.selectDown) || matchesBinding(e, keys.selectUp)) {
        e.preventDefault();
        if (samples.length === 0) return;
        const current = focusedId == null ? -1 : samples.findIndex((s) => s.id === focusedId);
        const next = matchesBinding(e, keys.selectDown)
          ? Math.min(samples.length - 1, current + 1)
          : Math.max(0, (current < 0 ? 0 : current) - 1);
        const row = samples[next];
        if (!row) return;
        setFocusedId(row.id);
        setSelectedIds(new Set([row.id]));
        tableScrollRef.current?.scrollToIndex(next);
      }
    };

    const onKeyUp = (e: KeyboardEvent) => {
      shiftHeld.current = isShiftHeld(e);
      if (matchesHotkey(e, settings.hold_hover_hotkey)) setHoverPreviewHeld(false);
    };

    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("keyup", onKeyUp, true);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("keyup", onKeyUp, true);
    };
  }, [
    focused,
    focusedId,
    loopRegion,
    menu,
    play,
    refreshSamples,
    runAction,
    resolveSelection,
    samples,
    selectedSamples,
    selection,
    settings.hold_hover_hotkey,
    snapSecs,
  ]);

  /* ── render ────────────────────────────────────────────────────────── */

  const selectedBytes = selectedSamples.reduce((sum, s) => sum + (s.size_bytes ?? 0), 0);
  /* ── stable props for memoized children ──────────────────────────────
   * FolderSidebar, SampleTable, DetailPane, OmniSearch and StatusBar are
   * memoized. Inline arrows would give them new props on every render, so
   * every handler below keeps one identity for the life of the view. */

  /* Changing folder or tag clears the multi-selection but keeps the detail
   * pane on the sample you picked (it may keep playing). */
  const onSelectFolder = useStableCallback((path: string | null) => {
    setOmni((prev) => ({ ...prev, folder: path }));
    setSelectedIds(new Set());
  });
  const onEditorKindChange = useStableCallback(
    (kind: "tag" | "bpm" | "key" | "type" | null) => {
      setEditorKind(kind);
    },
  );
  const onRemoveRoot = useStableCallback((node: FolderNode) => {
    setDialog({ kind: "removeRoot", node });
  });
  const onFolderAction = useStableCallback((action: FolderAction, folder: FolderNode) => {
    switch (action) {
      case "reveal":
        void revealItemInDir(folder.path).catch(console.error);
        break;
      case "copyPath":
        void navigator.clipboard.writeText(folder.path);
        break;
      case "copyName":
        void navigator.clipboard.writeText(folder.name);
        break;
      case "favorite":
        void ipc
          .setFolderFavorite(folder.path, !folder.favorite)
          .then(() => {
            onRefreshLibrary();
          })
          .catch(console.error);
        break;
      case "reindex":
        void ipc.reindexRoot(folder.root_id).catch(console.error);
        break;
      case "expand":
      case "collapse":
      case "expandAll":
      case "collapseAll":
      case "removeRoot":
        break;
    }
  });
  const onToggleHalfDouble = useStableCallback(() => {
    onSettingChange("half_double_bpm", !settings.half_double_bpm);
  });
  const onToggleRelativeKey = useStableCallback(() => {
    onSettingChange("relative_key", !settings.relative_key);
  });
  const onToggleFavoritesOnly = useStableCallback(() => {
    setFavoritesOnly((on) => !on);
  });
  const onToggleColumn = useStableCallback((column: OptionalColumn) => {
    if (column === "wave") {
      onSettingChange("row_waveforms", !settings.row_waveforms);
    } else {
      const next = new Set(settings.hidden_columns);
      if (!next.delete(column)) next.add(column);
      onSettingChange("hidden_columns", [...next]);
    }
  });
  const columnWidths = useMemo(
    () => mergeColumnWidths(settings.column_widths),
    [settings.column_widths],
  );
  const columnOrder = useMemo(
    () => mergeColumnOrder(settings.column_order),
    [settings.column_order],
  );
  const onSelectRow = useStableCallback(selectRow);
  const onHoverPreview = useStableCallback((id: number) => {
    skipPlayOnSelect.current = true;
    setFocusedId(id);
    play(id, 0, null);
  });
  const onToggleFavoriteRow = useStableCallback(toggleFavorite);
  const onSort = useStableCallback((column: SortColumn) => {
    if (settings.sort_column === column) {
      if (settings.sort_direction === "asc") {
        onSettingChange("sort_direction", "desc");
      } else {
        /* Third click: drop column sort and return to name ascending. */
        onSettingChange("sort_column", "name");
        onSettingChange("sort_direction", "asc");
      }
    } else {
      onSettingChange("sort_column", column);
      onSettingChange("sort_direction", "asc");
    }
  });
  const onColumnWidthsChange = useStableCallback((widths: ColumnWidths) => {
    onSettingChange("column_widths", widths);
  });
  const onColumnOrderChange = useStableCallback((order: TableColumn[]) => {
    onSettingChange("column_order", order);
  });
  const onOpenMenu = useStableCallback((x: number, y: number, sample: SampleRow) => {
    setMenu({ x, y, sample });
  });
  const onDragSelected = useStableCallback(dragSelected);
  const onScrubRow = useStableCallback((sample: SampleRow, fraction: number) => {
    const fromSample = (sample.duration_ms ?? 0) / 1000;
    const fromPeaks = (getRowPeaks(sample.id)?.duration_ms ?? 0) / 1000;
    const duration = fromSample > 0 ? fromSample : fromPeaks;
    const start = duration > 0 ? fraction * duration : 0;
    skipPlayOnSelect.current = true;
    setFocusedId(sample.id);
    setSelectedIds(new Set([sample.id]));
    playheadStore.set(start);
    play(sample.id, start, null);
  });

  const onDetailToggleFavorite = useStableCallback(() => {
    if (focused) toggleFavorite(focused.id, !focused.favorite);
  });
  const onDetailAddTag = useStableCallback((tagId: number) => {
    if (!focused) return;
    const id = focused.id;
    void ipc
      .editSampleTags([id], [{ tagId, included: true }])
      .then(() => {
        patchFromServer([id]);
      })
      .catch(console.error);
  });
  const onDetailRemoveTag = useStableCallback((tagId: number) => {
    if (!focused) return;
    const id = focused.id;
    void ipc
      .editSampleTags([id], [{ tagId, included: false }])
      .then(() => {
        patchFromServer([id]);
      })
      .catch(console.error);
  });
  const onDetailSeek = useStableCallback((secs: number) => {
    if (focusedId == null) return;
    const snapped = snapSecs(secs);
    const region = loopRegion(focused, selection);
    play(focusedId, snapped, region);
    playheadStore.set(snapped);
  });
  const onSaveClip = useStableCallback(async () => {
    if (focused?.availability !== "local" || !selection) return;
    try {
      const file = await save({
        title: t("detail.saveClip"),
        filters: [{ name: "WAV", extensions: ["wav"] }],
        defaultPath: focused.filename.replace(/\.[^.]+$/, "") + "-clip.wav",
      });
      if (file) await ipc.saveSampleClip(focused.id, selection.start, selection.end, file);
    } catch (error) {
      showAppError(parseInvokeError(error));
    }
  });
  const onDetailSnapPointer = useStableCallback(snapSecs);
  const onDetailSelect = useStableCallback((next: Selection | null, freeTime = false, commit = false) => {
    clipGeneration.current += 1;
    const duration = Math.max(focused?.duration_ms ?? 0, peaks?.duration_ms ?? 0) / 1000;
    const edge = (seconds: number) => Math.min(duration, Math.max(0, freeTime ? seconds : snapSecs(seconds)));
    const snapped = next ? { start: edge(next.start), end: edge(next.end) } : null;
    setSelection(snapped);
    if (commit && snapped) resolveSelection(false, snapped);
    if (focusedId == null || !focused || focused.missing) return;
    const region = loopRegion(focused, snapped);
    if (region) {
      if (playingId === focusedId) {
        void ipc.setPlayRegion(region).catch(console.error);
      } else {
        play(focusedId, region.start, region);
      }
    } else if (!snapped && playingId === focusedId) {
      void ipc.setPlayRegion(null).catch(console.error);
    }
  });
  const onDetailDragClip = useStableCallback(dragClip);
  const onPlayPause = useStableCallback(() => {
    if (focusedId == null || !focused || focused.missing || focused.availability !== "local") {
      return;
    }
    if (playingId === focusedId) {
      void ipc
        .playbackState()
        .then((state) => {
          if (state.playing) {
            void ipc.pause().catch(console.error);
            return;
          }
          if (state.position_secs > 0) {
            void ipc.resume().catch(console.error);
            return;
          }
          const region = loopRegion(focused, selection);
          play(focusedId, region?.start ?? 0, region);
        })
        .catch(console.error);
      return;
    }
    const region = loopRegion(focused, selection);
    play(focusedId, region?.start ?? 0, region);
  });
  const onSnapChange = useStableCallback((snap: AppSettings["snap"]) => {
    onSettingChange("snap", snap);
  });
  const onLoopChange = useStableCallback((on: boolean) => {
    onSettingChange("loop_preview", on);
  });
  const onGainChange = useStableCallback((db: number) => {
    onSettingChange("preview_gain_db", db);
  });
  const onRecheckPath = useStableCallback(reload);
  const onLocate = useStableCallback(() => {
    if (focused) void revealItemInDir(focused.parent_path).catch(console.error);
  });
  const onRemoveMissing = useStableCallback(() => {
    if (focused) setDialog({ kind: "removeMissing", sample: focused });
  });

  const rootsForPath = useMemo(
    () => folders.filter((n) => n.is_root).map((n) => ({ path: n.path, name: n.name })),
    [folders],
  );
  const folderSelection = useMemo(
    () => (omni.folder == null ? null : { path: omni.folder, reveal: folderReveal }),
    [omni.folder, folderReveal],
  );

  const bpmFilter = useMemo(
    () => ({
      min: omni.bpmMin,
      max: omni.bpmMax,
      halfDouble,
    }),
    [omni.bpmMin, omni.bpmMax, halfDouble],
  );
  const keyFilter = useMemo(
    () => ({
      key: omni.key,
      relative: relativeKey,
    }),
    [omni.key, relativeKey],
  );

  return (
    <>
      <div className="library-layout">
        <FolderSidebar
          folders={folders}
          fileCount={stats.samples}
          waiting={waitingFiles}
          folderSelection={folderSelection}
          onSelectFolder={onSelectFolder}
          onSettings={onSettings}
          onAddRoot={onAddRoot}
          onRemoveRoot={onRemoveRoot}
          onManageTags={onManageTags}
          onFolderAction={onFolderAction}
        />

        <main className="library-main">
          <OmniSearch
            value={omni}
            onChange={setOmni}
            folders={folders}
            tags={tags}
            halfDouble={halfDouble}
            relativeKey={relativeKey}
            onToggleHalfDouble={(draft) => {
              if (draft) setDraftFilterOptions({ halfDouble: !halfDouble, relativeKey });
              else onToggleHalfDouble();
            }}
            onToggleRelativeKey={(draft) => {
              if (draft) setDraftFilterOptions({ halfDouble, relativeKey: !relativeKey });
              else onToggleRelativeKey();
            }}
            onFinishOptions={(commit) => {
              if (commit && draftFilterOptions) {
                if (halfDouble !== settings.half_double_bpm) onSettingChange("half_double_bpm", halfDouble);
                if (relativeKey !== settings.relative_key) onSettingChange("relative_key", relativeKey);
              }
              setDraftFilterOptions(null);
            }}
            favoritesOnly={favoritesOnly}
            onToggleFavoritesOnly={onToggleFavoritesOnly}
            facetBpms={facetBpms}
            facetRootCounts={facetRootCounts}
            facetTagCounts={facetTagCounts}
            onEditorKindChange={onEditorKindChange}
            inputRef={omniInputRef}
            results={<div className="results-toolbar">
            <span>{t(filtered ? "results.matches" : "results.samples", { count: samples.length })}</span>
            <StatusBar fileCount={stats.samples} waiting={waitingFiles} compact />
            {waitingFiles > 0 ? <button className="btn btn-secondary btn-sm review-index" type="button" onClick={onReviewFiles}>{t("results.reviewFiles")}</button> : null}
          </div>}
          />

          <SampleTable
            samples={samples}
            indexedCount={stats.samples}
            loading={samplesLoading}
            selectedIds={selectedIds}
            playingId={playingId}
            previewPlaying={previewPlaying}
            coloredWaveforms={settings.colored_waveforms}
            hiddenColumns={hiddenColumns}
            onToggleColumn={onToggleColumn}
            columnWidths={columnWidths}
            columnOrder={columnOrder}
            sortColumn={settings.sort_column}
            sortDirection={settings.sort_direction}
            highlightText={omni.text}
            bpmFilter={bpmFilter}
            keyFilter={keyFilter}
            hoverPreviewHeld={hoverPreviewHeld}
            scrollApiRef={tableScrollRef}
            onSelect={onSelectRow}
            onHoverPreview={onHoverPreview}
            onToggleFavorite={onToggleFavoriteRow}
            onSort={onSort}
            onColumnWidthsChange={onColumnWidthsChange}
            onColumnOrderChange={onColumnOrderChange}
            onOpenMenu={onOpenMenu}
            onDragSelected={onDragSelected}
            onScrubRow={onScrubRow}
            onPlayRow={(sample) => {
              if (sample.id === focusedId && sample.id === playingId) {
                onPlayPause();
                return;
              }
              play(sample.id, 0, null);
              setFocusedId(sample.id);
              setSelectedIds(new Set([sample.id]));
            }}
          />

          {selectedIds.size > 1 ? (
            <SelectionBar count={selectedIds.size} bytes={selectedBytes} />
          ) : null}

          <DetailPane
            sample={focused}
            peaks={peaks}
            onRestart={() => {
              if (focused?.availability === "local") play(focused.id, 0, loopRegion(focused, selection));
            }}
            autoPreview={settings.play_on_select}
            onAutoPreviewChange={() => { onSettingChange('play_on_select', !settings.play_on_select); }}
            snap={settings.snap}
            waveformMode={settings.waveform_view}
            coloredWaveforms={settings.colored_waveforms}
            playheadActive={playingId != null && playingId === focusedId}
            playing={previewPlaying && playingId === focusedId}
            selection={selection}
            loopPreview={settings.loop_preview}
            gainDb={settings.preview_gain_db}
            onToggleFavorite={onDetailToggleFavorite}
            onSeek={onDetailSeek}
            snapPointer={onDetailSnapPointer}
            onSelect={onDetailSelect}
            onSelectionCommit={resolveSelection}
            onSaveClip={onSaveClip}
            outputDevices={outputDevices}
            outputDevice={settings.output_device}
            onOutputChange={(id) => { onSettingChange("output_device", id); }}
            clipReady={clipPath != null}
            onDragClip={onDetailDragClip}
            onPlayPause={onPlayPause}
            onSnapChange={onSnapChange}
            onLoopChange={onLoopChange}
            onGainChange={onGainChange}
            onRecheckPath={onRecheckPath}
            onLocate={onLocate}
            onRemoveMissing={onRemoveMissing}
            onOpenMenu={(x, y) => {
              if (!focused) return;
              setMenu({ x, y, sample: focused, single: true });
            }}
          />
        </main>
        {inspectorOpen && focused ? (
          <SampleInspector
            key={focused.id}
            sample={focused}
            allTags={tags}
            roots={rootsForPath}
            onToggleFavorite={onDetailToggleFavorite}
            onAddTag={onDetailAddTag}
            onRemoveTag={onDetailRemoveTag}
            onSetType={(type) => { runAction(type === "loop" ? "type:loop" : type === "one-shot" ? "type:one-shot" : "type:none", focused, true); }}
            onEdit={(openPanel, x, y) => { setMenu({ sample: focused, openPanel, x, y, single: true }); }}
          />
        ) : null}
      </div>

      {menu ? (
        <SampleMenu
          x={menu.x}
          y={menu.y}
          sample={menu.sample}
          targets={menuTargets}
          bpmMin={settings.bpm_range_min}
          bpmMax={settings.bpm_range_max}
          roundBpm={settings.bpm_round_whole}
          {...(menu.openPanel != null ? { openPanel: menu.openPanel } : {})}
          onRoundBpmChange={(round) => {
            onSettingChange("bpm_round_whole", round);
          }}
          onSetBpm={(bpm) => {
            setBpmOn(menuTargets, bpm);
          }}
          onSetBpmFromBeats={(beats) => {
            setBpmFromBeats(menuTargets, beats);
          }}
          onSetKey={(key) => {
            if (menuTargets.length === 0) return;
            const ids = menuTargets.map((row) => row.id);
            void Promise.all(ids.map((id) => ipc.setKey(id, key)))
              .then(() => {
                patchFromServer(ids);
              })
              .catch(console.error);
          }}
          onSelect={(action, sample) => { runAction(action, sample, menu.single); }}
          onClose={() => {
            setMenu(null);
          }}
        />
      ) : null}

      {dialog?.kind === "removeRoot" ? (
        <RemoveRootDialog
          path={dialog.node.path}
          sampleCount={dialog.node.sample_count}
          onCancel={() => {
            setDialog(null);
          }}
          onConfirm={() => {
            const rootId = dialog.node.root_id;
            void ipc.removeRoot(rootId).then(reload).catch(console.error);
          }}
        />
      ) : null}

      {dialog?.kind === "removeMissing" ? (
        <RemoveMissingDialog
          sample={dialog.sample}
          otherMissing={Math.max(0, stats.missing - 1)}
          onCancel={() => {
            setDialog(null);
          }}
          onConfirm={() => {
            const id = dialog.sample.id;
            setFocusedId(null);
            setSelectedIds(new Set());
            void ipc.removeSample(id).then(reload).catch(console.error);
          }}
          onRemoveAll={() => {
            setFocusedId(null);
            setSelectedIds(new Set());
            void ipc.purgeMissing().then(reload).catch(console.error);
          }}
        />
      ) : null}

      {dialog?.kind === "customAnalysis" ? (
        <CustomAnalysisDialog
          count={dialog.targets.length}
          bpmMin={settings.bpm_range_min}
          bpmMax={settings.bpm_range_max}
          onCancel={() => { setDialog(null); }}
          onRun={(options) => { analyze(dialog.targets.map((sample) => sample.id), options); }}
        />
      ) : null}

      {dialog?.kind === "tags" ? (
        <TagPickerDialog
          tags={tags}
          targets={dialog.targets}
          onApply={async (ids, edits) => {
            await ipc.editSampleTags(ids, edits);
            patchFromServer(ids);
            onRefreshLibrary();
            setDialog(null);
          }}
          onClose={() => {
            setDialog(null);
          }}
        />
      ) : null}
    </>
  );
}
