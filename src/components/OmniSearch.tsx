import {
  CaretDownIcon,
  CaretRightIcon,
  FolderIcon,
  MetronomeIcon,
  MusicNotesIcon,
  ShapesIcon,
  SlidersHorizontalIcon,
  MagnifyingGlassIcon,
  StarIcon,
  TagIcon,
  XIcon,
  XCircleIcon,
} from "@phosphor-icons/react";
import {
  memo,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { useTranslation } from "react-i18next";
import { keys, matchesBinding } from "../lib/bindings";
import {
  chipKindsPresent,
  cloneOmniState,
  syncChipOrder,
  type ChipKind,
} from "../lib/chipOrder";
import { flattenTags, type FolderNode, type TagNode } from "../lib/ipc";
import {
  EMPTY_OMNI,
  folderChipLabel,
  omniHasBpm,
  omniHasQuery,
  omniHasTags,
  type OmniKey,
  type OmniState,
} from "../lib/omni";
import {
  pendingChipFromSession,
  triggerEditorMode,
  type OmniEditorSession,
} from "../lib/omniEditorSession";
import { formatOmniKey } from "../lib/omniKey";
import { SEARCH_INPUT_ATTRS } from "../lib/searchInputAttrs";
import {
  detectTrigger,
  loadRecentFilters,
  parseOmniQuery,
  pushRecentFilter,
  serializeOmniQuery,
  splitTrailingWord,
  triggerCompletions,
  type OmniTriggerKind,
} from "../lib/omniQuery";
import { tagPalette } from "../lib/tagColors";
import { Popover } from "../ui/Popover";
import { ChromeButton } from "../ui/ChromeButton";
import { BpmEditor } from "./omni/BpmEditor";
import { KeyEditor } from "./omni/KeyEditor";
import { OmniChip } from "./omni/OmniChip";
import { OmniEditorAnchor } from "./omni/OmniEditorAnchor";
import { SuggestionDropdown, type SuggestionRow } from "./omni/SuggestionDropdown";
import { TagEditor } from "./omni/TagEditor";
import { TypeEditor } from "./omni/TypeEditor";

type EditorKind = OmniTriggerKind | null;

const filterKinds = [
  { kind: "bpm", Icon: MetronomeIcon },
  { kind: "key", Icon: MusicNotesIcon },
  { kind: "type", Icon: ShapesIcon },
  { kind: "tag", Icon: TagIcon },
] as const;

interface Props {
  value: OmniState;
  onChange: (next: OmniState) => void;
  folders: FolderNode[];
  tags: TagNode[];
  halfDouble: boolean;
  relativeKey: boolean;
  onToggleHalfDouble: (draft: boolean) => void;
  onToggleRelativeKey: (draft: boolean) => void;
  onFinishOptions?: (commit: boolean) => void;
  favoritesOnly: boolean;
  onToggleFavoritesOnly: () => void;
  /** Samples for facet counts (other filters on, the open editor's dimension left out). */
  facetBpms: number[];
  facetRootCounts: number[];
  facetTagCounts: Map<string, number>;
  onEditorKindChange: (kind: EditorKind) => void;
  results?: ReactNode;
  inputRef?: React.RefObject<HTMLInputElement | null>;
}

export const OmniSearch = memo(function OmniSearch({
  value,
  onChange,
  folders,
  tags,
  halfDouble,
  relativeKey,
  onToggleHalfDouble,
  onToggleRelativeKey,
  onFinishOptions,
  favoritesOnly,
  onToggleFavoritesOnly,
  facetBpms,
  facetRootCounts,
  facetTagCounts,
  onEditorKindChange,
  inputRef: externalInputRef,
  results,
}: Props) {
  const { t } = useTranslation("common");
  const { t: tl } = useTranslation("library");
  const [filtersOpen, setFiltersOpen] = useState(false);
  const [scopeOpen, setScopeOpen] = useState(false);
  const toolbarRef = useRef<HTMLDivElement>(null);
  const filtersRef = useRef<HTMLButtonElement>(null);
  const editorFromFilters = useRef(false);
  const [session, setSession] = useState<OmniEditorSession | null>(null);
  const [selectedChip, setSelectedChip] = useState<ChipKind | null>(null);
  const [suggestOpen, setSuggestOpen] = useState(false);
  const [suggestHi, setSuggestHi] = useState(0);
  const [recent, setRecent] = useState(loadRecentFilters);
  const [chipOrder, setChipOrder] = useState<ChipKind[]>(() =>
    syncChipOrder([], chipKindsPresent(value, null)),
  );
  const localInputRef = useRef<HTMLInputElement>(null);
  const inputRef = externalInputRef ?? localInputRef;
  const fieldRef = useRef<HTMLDivElement>(null);
  const suppressSuggest = useRef(false);
  const suggestBlurTimer = useRef(0);

  useEffect(() => () => { window.clearTimeout(suggestBlurTimer.current); }, []);

  const editor = session?.kind ?? null;
  const pendingChip = pendingChipFromSession(session);
  const hasQuery = omniHasQuery({ ...value, folder: null });
  const roots = folders.filter((node) => node.is_root);
  const tagColors = useMemo(() => new Map(flattenTags(tags).map(({ node, effectiveColor }) => [node.path, effectiveColor])), [tags]);

  const applyOmni = useCallback(
    (
      next: OmniState,
      opts?: { appendOrder?: readonly ChipKind[]; pending?: ChipKind | null },
    ) => {
      const pending = opts?.pending !== undefined ? opts.pending : pendingChip;
      setChipOrder((prev) =>
        syncChipOrder(prev, chipKindsPresent(next, pending), opts?.appendOrder),
      );
      onChange(next);
    },
    [onChange, pendingChip],
  );

  const closeSession = useCallback(
    (nextValue: OmniState = value) => {
      setSession(null);
      setChipOrder((prev) => syncChipOrder(prev, chipKindsPresent(nextValue, null)));
      onEditorKindChange(null);
      suppressSuggest.current = true;
      requestAnimationFrame(() => {
        inputRef.current?.focus();
      });
    },
    [inputRef, onEditorKindChange, value],
  );

  const openSession = useCallback(
    (
      kind: OmniTriggerKind,
      mode: OmniEditorSession["mode"],
      snapshot: OmniState = value,
    ) => {
      setSession({ kind, mode, snapshot: cloneOmniState(snapshot) });
      setSuggestOpen(false);
      setSelectedChip(null);
      onEditorKindChange(kind);
    },
    [onEditorKindChange, value],
  );

  const commitEditor = useCallback((next: OmniState) => {
    const s = serializeOmniQuery(next);
    if (
      s &&
      (omniHasBpm(next) || next.key || omniHasTags(next) || next.sampleType !== "all")
    ) {
      setRecent(pushRecentFilter(s));
    }
    onFinishOptions?.(true);
    closeSession(next);
  }, [closeSession, onFinishOptions]);
  const confirmEditor = useCallback(() => { commitEditor(value); }, [commitEditor, value]);

  /** Open that chip's editor, or confirm if it is already open. */
  const toggleChipEditor = useCallback(
    (kind: OmniTriggerKind) => {
      if (session?.kind === kind) {
        confirmEditor();
        return;
      }
      editorFromFilters.current = filtersOpen;
      setFiltersOpen(false);
      openSession(kind, "edit");
    },
    [confirmEditor, filtersOpen, openSession, session?.kind],
  );

  const cancelEditor = useCallback(() => {
    if (!session) {
      closeSession();
      return;
    }
    onFinishOptions?.(false);
    const restored = session.snapshot;
    applyOmni(restored, { pending: null });
    closeSession(restored);
  }, [applyOmni, closeSession, onFinishOptions, session]);

  const fireTrigger = useCallback(
    (kind: OmniTriggerKind, textWithout: string) => {
      const snapshot = cloneOmniState(value);
      editorFromFilters.current = false;
      const mode = triggerEditorMode(kind, value);
      const next = { ...value, text: textWithout };
      applyOmni(next, { pending: mode === "create" ? kind : null });
      openSession(kind, mode, snapshot);
    },
    [applyOmni, openSession, value],
  );

  const pickSuggestion = useCallback(
    (row: SuggestionRow) => {
      const { stem } = splitTrailingWord(value.text);
      if (row.kind === "trigger") {
        const without = value.text.trim() === "" ? "" : stem;
        fireTrigger(row.trigger, without);
        return;
      }
      if (row.kind === "recent") {
        const parsed = parseOmniQuery(row.recent, EMPTY_OMNI);
        applyOmni(parsed.state, { appendOrder: parsed.chipKinds, pending: null });
        setSuggestOpen(false);
        return;
      }
      const path = row.tagPath;
      const without = value.text.trim() === "" ? "" : stem;
      applyOmni({
        ...value,
        text: without,
        tagsInclude: value.tagsInclude.includes(path)
          ? value.tagsInclude
          : [...value.tagsInclude, path],
        tagsExclude: value.tagsExclude.filter((p) => p !== path),
      });
      setSuggestOpen(false);
    },
    [applyOmni, fireTrigger, value],
  );

  useEffect(() => {
    if (!session) return;
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node | null;
      if (toolbarRef.current?.contains(target) && (target as Element | null)?.closest(".omni-editor-anchor, .omni-chip, .omni-field, .filter-trigger")) return;
      confirmEditor();
    };
    const timer = window.setTimeout(() => {
      window.addEventListener("pointerdown", onPointerDown);
    }, 0);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener("pointerdown", onPointerDown);
    };
  }, [session, confirmEditor]);

  /* Keep order in sync when LibraryView changes omni (sidebar, Find similar). */
  useEffect(() => {
    setChipOrder((prev) => syncChipOrder(prev, chipKindsPresent(value, pendingChip)));
  }, [value, pendingChip]);

  const removeChip = (kind: ChipKind) => {
    const next =
      kind === "type"
        ? { ...value, sampleType: "all" as const }
        : kind === "tag"
          ? { ...value, tagsInclude: [], tagsExclude: [] }
          : kind === "bpm"
            ? { ...value, bpmMin: null, bpmMax: null }
            : { ...value, key: null };
    applyOmni(next, { pending: null });
    setSelectedChip(null);
    if (session?.kind === kind) closeSession(next);
  };

  const { word: lastWord } = splitTrailingWord(value.text);

  const suggestRows: SuggestionRow[] = useMemo(() => {
    if (session) return [];
    if (!value.text.trim()) {
      const rows: SuggestionRow[] = [
        { id: "tr-tag", kind: "trigger", label: t("omni.suggest.tag"), hint: "#", trigger: "tag" },
        { id: "tr-bpm", kind: "trigger", label: t("omni.suggest.bpm"), hint: "b:", trigger: "bpm" },
        { id: "tr-key", kind: "trigger", label: t("omni.suggest.key"), hint: "k:", trigger: "key" },
      ];
      for (const r of recent) {
        rows.push({ id: `recent:${r}`, kind: "recent", label: r, recent: r });
      }
      return rows;
    }
    const rows: SuggestionRow[] = [];
    for (const c of triggerCompletions(lastWord)) {
      rows.push({
        id: `tr-${c.kind}`,
        kind: "trigger",
        label: t(`omni.suggest.${c.kind}`),
        hint: c.insert,
        trigger: c.kind,
      });
    }
    if (lastWord.length >= 2) {
      const q = lastWord.toLowerCase();
      const flat = tags.flatMap(function walk(n: TagNode): TagNode[] {
        return [n, ...n.children.flatMap(walk)];
      });
      for (const tag of flat) {
        if (
          tag.path
            .toLowerCase()
            .split("/")
            .some((seg) => seg.startsWith(q))
        ) {
          rows.push({
            id: `tag:${tag.path}`,
            kind: "tag",
            label: t("omni.suggest.addTag", { path: tag.path }),
            tagPath: tag.path,
          });
          if (rows.filter((r) => r.kind === "tag").length >= 4) break;
        }
      }
    }
    return rows;
  }, [lastWord, recent, session, t, tags, value.text]);

  useEffect(() => {
    setSuggestHi(0);
  }, [suggestRows]);

  const tagParts: ReactNode[] = [];
  for (const path of value.tagsInclude) {
    if (tagParts.length) tagParts.push(<span key={`sep-${path}`} className="omni-tag-join">+</span>);
    tagParts.push(
      <span key={`in-${path}`} className="omni-tag-part">
        <span className="omni-chip-dot" style={{ background: tagPalette(path, tagColors.get(path)).dot }} />
        {path}
      </span>,
    );
  }
  for (const path of value.tagsExclude) {
    if (tagParts.length) tagParts.push(<span key={`sep-x-${path}`} className="omni-tag-join">+</span>);
    tagParts.push(
      <span key={`ex-${path}`} className="omni-tag-part excl">
        <span className="omni-tag-not-pre">{t("omni.chip.not")}</span>
        <span className="omni-chip-dot" style={{ background: tagPalette(path, tagColors.get(path)).dot }} />
        {path}
      </span>,
    );
  }
  if (pendingChip === "tag" && tagParts.length === 0) {
    tagParts.push(<span key="pend">…</span>);
  }

  const bpmLabel = omniHasBpm(value)
    ? `${String(value.bpmMax == null && value.bpmMin != null ? value.bpmMin - 2 : value.bpmMin ?? "…")} to ${String(value.bpmMax ?? (value.bpmMin == null ? "…" : value.bpmMin + 2))} BPM`
    : null;
  const typeLabel = value.sampleType === "all" ? null : t(value.sampleType === "loop" ? "omni.type.loops" : "omni.type.oneShots");
  const keyLabel = value.key ? formatOmniKey(value.key) : null;
  const filterSummaries: Record<OmniTriggerKind, ReactNode> = {
    bpm: bpmLabel && [bpmLabel, halfDouble ? t("omni.halfDouble") : null].filter(Boolean).join(", "),
    key: keyLabel && [keyLabel, relativeKey && value.key?.mode !== "either" ? t("omni.relative") : null].filter(Boolean).join(", "),
    type: typeLabel,
    tag: omniHasTags(value) ? tagParts : null,
  };

  const renderChip = (kind: ChipKind) => {
    if (kind === "type") {
      return (
        <OmniChip key="type" prefix={t("omni.chip.type")} selected={selectedChip === "type" || editor === "type"}
          pending={value.sampleType === "all"} onSelect={() => { toggleChipEditor("type"); }}
          removeLabel={t("action.clear")} onRemove={() => { removeChip("type"); }}>
          {typeLabel ?? "…"}
        </OmniChip>
      );
    }
    if (kind === "tag") {
      return (
        <OmniChip
          key="tag"
          prefix={t("omni.chip.tag")}
          selected={selectedChip === "tag" || editor === "tag"}
          pending={pendingChip === "tag" && !omniHasTags(value)}
          onSelect={() => {
            toggleChipEditor("tag");
          }}
          removeLabel={t("action.clear")}
          onRemove={() => {
            removeChip("tag");
          }}
        >
          <span className="omni-tag-chip-inner">{tagParts}</span>
        </OmniChip>
      );
    }
    if (kind === "bpm") {
      return (
        <OmniChip
          key="bpm"
          prefix={t("omni.chip.bpm")}
          selected={selectedChip === "bpm" || editor === "bpm"}
          pending={pendingChip === "bpm" && !omniHasBpm(value)}
          toggle={{
            label: t("omni.halfDouble"),
            on: halfDouble,
            onToggle: () => { onToggleHalfDouble(editor === "bpm"); },
          }}
          onSelect={() => {
            toggleChipEditor("bpm");
          }}
          removeLabel={t("action.clear")}
          onRemove={() => {
            removeChip("bpm");
          }}
        >
          {bpmLabel ?? "…"}
        </OmniChip>
      );
    }
    return (
      <OmniChip
        key="key"
        prefix={t("omni.chip.key")}
        selected={selectedChip === "key" || editor === "key"}
        pending={pendingChip === "key" && value.key == null}
        toggle={
          value.key && value.key.mode !== "either"
            ? {
                label: t("omni.relative"),
                on: relativeKey,
                onToggle: () => { onToggleRelativeKey(editor === "key"); },
              }
            : undefined
        }
        onSelect={() => {
          toggleChipEditor("key");
        }}
        removeLabel={t("action.clear")}
        onRemove={() => {
          removeChip("key");
        }}
      >
        {keyLabel ?? "…"}
      </OmniChip>
    );
  };

  const resolveEditorAnchor = () => {
    if (editorFromFilters.current) return filtersRef.current;
    const chip = [...toolbarRef.current?.querySelectorAll<HTMLElement>(".omni-chip.selected") ?? []].find((item) => item.getBoundingClientRect().width > 0);
    return chip && chip.getBoundingClientRect().width > 0 ? chip : inputRef.current;
  };

  return (
    <div ref={toolbarRef} className="omni-toolbar">
    <div className="omni-bar">
      <div className="omni-scope">
        <button type="button" className="btn btn-secondary scope-button" aria-expanded={scopeOpen}
          aria-label={t("omni.folderScope")} title={value.folder ?? tl("sidebar.allSamples")}
          onClick={() => { setScopeOpen((open) => !open); setFiltersOpen(false); }}>
          <FolderIcon size={15} />
          <span>{value.folder == null ? tl("sidebar.allSamples") : folderChipLabel(value.folder, roots)}</span>
          <CaretDownIcon size={13} />
        </button>
        {scopeOpen ? (
          <Popover label={t("omni.folderScope")} align="left" onClose={() => { setScopeOpen(false); }}>
            <button type="button" aria-pressed={value.folder == null} onClick={() => {
              applyOmni({ ...value, folder: null }); setScopeOpen(false);
            }}>{tl("sidebar.allSamples")}</button>
            {folders.map((folder) => (
              <button type="button" key={folder.path} title={folder.path} aria-pressed={value.folder === folder.path}
                style={{ paddingInlineStart: 10 + Math.min(folder.depth, 6) * 12 }}
                onClick={() => { applyOmni({ ...value, folder: folder.path }); setScopeOpen(false); }}>
                <FolderIcon size={14} />{folder.name}
              </button>
            ))}
          </Popover>
        ) : null}
      </div>
      <div
        ref={fieldRef}
        className="omni-field field-surface"
        onClick={() => {
          if (session) {
            confirmEditor();
            return;
          }
          inputRef.current?.focus();
        }}
      >
        <MagnifyingGlassIcon size={14} className="omni-icon" />
        <div className="omni-chips">
          <div className="omni-chip-strip">{chipOrder.map(renderChip)}</div>

          <input
            ref={inputRef}
            className="omni-input"
            value={value.text}
            aria-label={t("omni.placeholder")}
            placeholder={t("omni.placeholder")}
            {...SEARCH_INPUT_ATTRS}
            onFocus={() => {
              window.clearTimeout(suggestBlurTimer.current);
              if (!suppressSuggest.current && !session) setSuggestOpen(true);
              suppressSuggest.current = false;
            }}
            onBlur={() => {
              window.clearTimeout(suggestBlurTimer.current);
              suggestBlurTimer.current = window.setTimeout(() => {
                setSuggestOpen(false);
              }, 150);
            }}
            onChange={(e) => {
              const text = e.target.value;
              const trig = detectTrigger(text);
              if (trig) {
                fireTrigger(trig.kind, trig.textWithoutTrigger);
                return;
              }
              applyOmni({ ...value, text });
              setSelectedChip(null);
              if (!session) setSuggestOpen(true);
            }}
            onPaste={(e) => {
              const pasted = e.clipboardData.getData("text");
              if (!pasted.trim()) return;
              e.preventDefault();
              const parsed = parseOmniQuery(
                value.text ? `${value.text} ${pasted}` : pasted,
                value,
              );
              applyOmni(parsed.state, { appendOrder: parsed.chipKinds, pending: null });
              const s = serializeOmniQuery(parsed.state);
              if (s) setRecent(pushRecentFilter(s));
            }}
            onKeyDown={(e) => {
              if (session) return;

              if (suggestOpen && suggestRows.length > 0) {
                if (e.key === "ArrowDown") {
                  e.preventDefault();
                  setSuggestHi((i) => Math.min(suggestRows.length - 1, i + 1));
                  return;
                }
                if (e.key === "ArrowUp") {
                  e.preventDefault();
                  setSuggestHi((i) => Math.max(0, i - 1));
                  return;
                }
                if (e.key === "Enter" && suggestHi >= 0) {
                  const picked = suggestRows[suggestHi];
                  if (picked) {
                    e.preventDefault();
                    pickSuggestion(picked);
                  }
                  return;
                }
                if (e.key === "Tab" && value.text.trim()) {
                  e.preventDefault();
                  const row = suggestRows[suggestHi] ?? suggestRows[0];
                  if (row) pickSuggestion(row);
                  return;
                }
              }

              if (e.key === "Enter") {
                e.preventDefault();
                const parsed = parseOmniQuery(value.text, { ...value, text: "" });
                applyOmni(parsed.state, { appendOrder: parsed.chipKinds, pending: null });
                const s = serializeOmniQuery(parsed.state);
                if (s) setRecent(pushRecentFilter(s));
                return;
              }

              if (e.key === "Escape") {
                setSelectedChip(null);
                setSuggestOpen(false);
                return;
              }

              const atStart =
                e.currentTarget.selectionStart === 0 && e.currentTarget.selectionEnd === 0;
              const empty = value.text === "";

              if (selectedChip) {
                if (e.key === "ArrowLeft") {
                  e.preventDefault();
                  const idx = chipOrder.indexOf(selectedChip);
                  if (idx > 0) setSelectedChip(chipOrder[idx - 1] ?? null);
                  return;
                }
                if (e.key === "ArrowRight") {
                  e.preventDefault();
                  const idx = chipOrder.indexOf(selectedChip);
                  if (idx < chipOrder.length - 1) setSelectedChip(chipOrder[idx + 1] ?? null);
                  else setSelectedChip(null);
                  return;
                }
                if (e.key === "Backspace" || e.key === "Delete") {
                  e.preventDefault();
                  removeChip(selectedChip);
                  return;
                }
                if (e.key === "Enter") {
                  e.preventDefault();
                  editorFromFilters.current = false;
                  openSession(selectedChip, "edit");
                  return;
                }
                if (e.key.length === 1 && !e.metaKey && !e.ctrlKey) {
                  setSelectedChip(null);
                }
                return;
              }

              if ((atStart || empty) && e.key === "ArrowLeft" && chipOrder.length > 0) {
                e.preventDefault();
                setSelectedChip(chipOrder[chipOrder.length - 1] ?? null);
                return;
              }
              if (matchesBinding(e, keys.dropChip) && empty && chipOrder.length > 0) {
                e.preventDefault();
                setSelectedChip(chipOrder[chipOrder.length - 1] ?? null);
              }
            }}
          />
        </div>
        {hasQuery ? (
          <button
            type="button"
            className="omni-clear"
            aria-label={t("action.clear")}
            onClick={() => {
              const next = { ...EMPTY_OMNI, folder: value.folder };
              applyOmni(next, { pending: null });
              onFinishOptions?.(false);
              closeSession(next);
            }}
          >
            <XCircleIcon size={14} />
          </button>
        ) : null}

        {editor === "bpm" ? (
          <OmniEditorAnchor getAnchor={resolveEditorAnchor}>
            <BpmEditor
              value={{ min: value.bpmMin, max: value.bpmMax }}
              halfDouble={halfDouble}
              clearMaxOnMinEdit={session?.mode === "retrigger"}
              bpmValues={facetBpms}
              onChange={(next) => {
                applyOmni({ ...value, bpmMin: next.min, bpmMax: next.max });
              }}
              onToggleHalfDouble={() => { onToggleHalfDouble(true); }}
              onConfirm={confirmEditor}
              onCancel={cancelEditor}
            />
          </OmniEditorAnchor>
        ) : null}
        {editor === "key" ? (
          <OmniEditorAnchor getAnchor={resolveEditorAnchor}>
            <KeyEditor
              value={value.key}
              relative={relativeKey}
              rootCounts={facetRootCounts}
              onChange={(key: OmniKey | null) => {
                applyOmni({ ...value, key });
              }}
              onToggleRelative={() => { onToggleRelativeKey(true); }}
              onConfirm={confirmEditor}
              onCancel={cancelEditor}
            />
          </OmniEditorAnchor>
        ) : null}
        {editor === "tag" ? (
          <OmniEditorAnchor getAnchor={resolveEditorAnchor}>
            <TagEditor
              value={{ include: value.tagsInclude, exclude: value.tagsExclude }}
              tags={tags}
              tagCounts={facetTagCounts}
              onChange={(next) => {
                applyOmni({
                  ...value,
                  tagsInclude: next.include,
                  tagsExclude: next.exclude,
                });
              }}
              onConfirm={(tags) => {
                if (!tags) { confirmEditor(); return; }
                const next = { ...value, tagsInclude: tags.include, tagsExclude: tags.exclude };
                applyOmni(next, { pending: null });
                commitEditor(next);
              }}
              onCancel={cancelEditor}
            />
          </OmniEditorAnchor>
        ) : null}
        {editor === "type" ? (
          <OmniEditorAnchor getAnchor={resolveEditorAnchor}>
            <TypeEditor
              value={value.sampleType}
              onChange={(sampleType) => {
                applyOmni({ ...value, sampleType });
              }}
              onConfirm={confirmEditor}
              onCancel={cancelEditor}
            />
          </OmniEditorAnchor>
        ) : null}

        {suggestOpen && !session ? (
          <SuggestionDropdown
            rows={suggestRows}
            highlight={suggestHi}
            emptyField={!value.text.trim()}
            anchorRef={inputRef}
            onHighlight={setSuggestHi}
            onPick={pickSuggestion}
          />
        ) : null}
      </div>

      <div className="omni-actions">
        <div className="omni-filters">
          <button type="button" ref={filtersRef} className="btn btn-secondary filter-trigger"
            aria-expanded={filtersOpen || (editorFromFilters.current && editor != null)}
            onClick={() => {
              if (editor) confirmEditor();
              setFiltersOpen((open) => !open);
              setScopeOpen(false);
              setSuggestOpen(false);
            }}>
            <SlidersHorizontalIcon size={15} />{t("omni.filters")}
            {chipOrder.length > 0 ? <strong>{chipOrder.length}</strong> : null}
          </button>
          {filtersOpen ? (
            <Popover label={t("omni.filters")} onClose={() => { setFiltersOpen(false); }}>
              <div className="omni-filter-menu">
                <header>
                  <strong>{t("omni.filterBy")}</strong>
                  <button type="button" className="btn-icon" aria-label={t("action.close")}
                    onClick={() => { setFiltersOpen(false); filtersRef.current?.focus(); }}><XIcon size={15} /></button>
                </header>
                {filterKinds.map(({ kind, Icon }) => {
                  const label = t(`omni.filterName.${kind}`);
                  const summary = filterSummaries[kind];
                  return (
                    <div className="omni-filter-row" key={kind}>
                      <ChromeButton layout="row" className="omni-filter-edit" onClick={() => {
                        editorFromFilters.current = true;
                        setFiltersOpen(false);
                        openSession(kind, triggerEditorMode(kind, value));
                      }}>
                        <Icon size={15} />
                        <span className="omni-filter-caption"><span>{label}</span>{summary ? <small>{summary}</small> : null}</span>
                        <CaretRightIcon size={15} />
                      </ChromeButton>
                      {summary ? <button type="button" className="btn-icon omni-filter-clear"
                        aria-label={t("omni.removeFilter", { filter: label })} onClick={() => { removeChip(kind); }}>
                        <XIcon size={15} />
                      </button> : null}
                    </div>
                  );
                })}
              </div>
            </Popover>
          ) : null}
        </div>
        <button
          type="button"
          className={`omni-icon-btn${favoritesOnly ? " on" : ""}`}
          title={t("omni.favoritesOnly")}
          aria-label={t("omni.favoritesOnly")}
          aria-pressed={favoritesOnly}
          onClick={onToggleFavoritesOnly}
        >
          <StarIcon size={15} weight={favoritesOnly ? "fill" : "regular"} />
        </button>
      </div>
    </div>
    <div className="omni-results">
      {results}
      {editor ? <div className="compact-live-filter">{renderChip(editor)}</div> : null}
    </div>
    </div>
  );
});
