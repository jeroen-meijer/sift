import { ArrowDownIcon, ArrowLeftIcon, ArrowUpIcon, CaretRightIcon, FunnelIcon, PlusIcon, TrashIcon, XIcon } from "@phosphor-icons/react";
import { useMemo, useRef, useState, type DragEvent } from "react";
import { useTranslation } from "react-i18next";
import { TagPill } from "../ui/TagPill";
import { flattenTags, ipc, type TagNode } from "../lib/ipc";
import { tagPalette, tagSwatchChoices } from "../lib/tagColors";
import { Dialog, DialogDismissButton } from "../ui/Dialog";
import { Popover } from "../ui/Popover";
import { TagDeleteDialog } from "./dialogs/TagDeleteDialog";

interface Props {
  tags: TagNode[];
  onRefresh: () => void;
  onClose: () => void;
  onFilter: (path: string) => void;
}

interface TagDraft {
  name: string;
  parentId: number | null;
  color: string | null;
}

type DropPlace = "before" | "inside" | "after";
interface Drop {
  id: number;
  target: number;
  parentId: number | null;
  position: number;
  boundary: number;
  depth: number;
  place: DropPlace;
}

function draftOf(node: TagNode): TagDraft {
  return { name: node.name, parentId: node.parent_id, color: node.color };
}

export function TagManagerView({ tags, onRefresh, onClose, onFilter }: Props) {
  const { t } = useTranslation("tags");
  const { t: tc } = useTranslation("common");
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [compactDetail, setCompactDetail] = useState(false);
  const [filter, setFilter] = useState("");
  const [collapsed, setCollapsed] = useState<Set<number>>(() => new Set());
  const [draft, setDraft] = useState<TagDraft | null>(null);
  const [creating, setCreating] = useState<{ parentId: number | null; name: string } | null>(null);
  const [parentOpen, setParentOpen] = useState(false);
  const [parentFilter, setParentFilter] = useState("");
  const [confirmDelete, setConfirmDelete] = useState<TagNode | null>(null);
  const [discard, setDiscard] = useState<{ proceed: () => void } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [working, setWorking] = useState(false);
  const [drop, setDrop] = useState<Drop | null>(null);
  const dragged = useRef<number | null>(null);

  const flat = useMemo(() => flattenTags(tags), [tags]);
  const rowsById = useMemo(() => new Map(flat.map((row) => [row.node.id, row])), [flat]);
  const selected = selectedId == null ? null : rowsById.get(selectedId)?.node ?? null;
  const edited = draft ?? (selected ? draftOf(selected) : null);
  const parent = edited?.parentId != null ? rowsById.get(edited.parentId) : undefined;
  const dirty = Boolean(draft && selected && (
    draft.name !== selected.name || draft.color !== selected.color || draft.parentId !== selected.parent_id
  ));
  const needle = filter.trim().toLowerCase();
  const visible = flat.filter(({ node }) => {
    if (needle) return node.path.toLowerCase().includes(needle);
    let ancestor = node.parent_id;
    while (ancestor != null) {
      if (collapsed.has(ancestor)) return false;
      ancestor = rowsById.get(ancestor)?.node.parent_id ?? null;
    }
    return true;
  });
  const targets = confirmDelete ? flattenTags([confirmDelete]).map(({ node }) => node) : [];
  const siblingsAt = (parentId: number | null) => parentId == null ? tags : rowsById.get(parentId)?.node.children ?? [];
  const siblings = selected ? siblingsAt(selected.parent_id) : [];
  const selectedPosition = siblings.findIndex(({ id }) => id === selectedId);
  const destinationPath = edited ? [parent?.node.path, edited.name].filter(Boolean).join("/") : "";
  const effectiveColor = edited?.color ?? parent?.effectiveColor;
  const palette = edited ? tagPalette(destinationPath, effectiveColor) : null;

  const run = async (action: () => Promise<unknown>, done?: () => void) => {
    if (working) return;
    setWorking(true);
    setError(null);
    try {
      await action();
      done?.();
      onRefresh();
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setWorking(false);
    }
  };

  const guard = (proceed: () => void) => {
    if (working) return;
    if (dirty) setDiscard({ proceed });
    else proceed();
  };

  const pick = (node: TagNode) => {
    if (selectedId === node.id) { setCompactDetail(true); return; }
    guard(() => {
      setDraft(null);
      setError(null);
      setCreating(null);
      setSelectedId(node.id);
      setCompactDetail(true);
    });
  };

  const beginCreate = (parentId: number | null) => {
    guard(() => {
      setDraft(null);
      setError(null);
      setFilter("");
      if (parentId != null) setCollapsed((previous) => {
        const next = new Set(previous);
        next.delete(parentId);
        return next;
      });
      setCreating({ parentId, name: "" });
      setCompactDetail(false);
    });
  };

  const create = () => {
    if (!creating?.name.trim()) return;
    const prefix = creating.parentId == null ? "" : rowsById.get(creating.parentId)?.node.path ?? "";
    const path = [prefix, creating.name.trim()].filter(Boolean).join("/");
    void run(async () => {
      const node = await ipc.createTag(path, null);
      setSelectedId(node.id);
      setCreating(null);
      setCompactDetail(true);
    });
  };

  const resolveDrop = (source: TagNode, target: TagNode, place: DropPlace, depth: number): Drop | null => {
    if (source.id === target.id || target.path.startsWith(`${source.path}/`)) return null;
    const parentId = place === "inside" ? target.id : target.parent_id;
    const destination = siblingsAt(parentId).filter(({ id }) => id !== source.id);
    if (destination.some(({ name }) => name === source.name)) return null;
    const position = place === "inside" ? destination.length : destination.findIndex(({ id }) => id === target.id) + Number(place === "after");
    const branchEnd = place !== "before" && !needle
      ? visible.filter(({ node }) => node.path.startsWith(`${target.path}/`)).at(-1)?.node.id
      : undefined;
    return {
      id: source.id, target: target.id, parentId, position, boundary: branchEnd ?? target.id,
      depth: needle ? 0 : depth + Number(place === "inside"), place,
    };
  };

  const endDrag = () => { dragged.current = null; setDrop(null); };

  const commitDrop = (event: DragEvent) => {
    event.preventDefault();
    if (drop) {
      const source = rowsById.get(drop.id)?.node;
      if (source) void run(() => ipc.updateTag(source.id, { ...draftOf(source), parentId: drop.parentId, position: drop.position }), () => {
        if (drop.place === "inside") setCollapsed((previous) => {
          const next = new Set(previous);
          next.delete(drop.target);
          return next;
        });
      });
    }
    endDrag();
  };

  const renderGap = (key: number, before: boolean) => drop?.boundary === key && (drop.place === "before") === before ? (
    <div className="tag-drop-gap" aria-hidden style={{ paddingInlineStart: 24 + drop.depth * 12 }}
      onDragOver={(event) => { event.preventDefault(); event.dataTransfer.dropEffect = "move"; }}
      onDrop={commitDrop}><span /></div>
  ) : null;

  const renderCreate = (parentId: number | null, depth: number) => creating?.parentId === parentId ? (
    <form className="tag-inline-create" style={{ paddingInlineStart: 24 + depth * 12 }} onSubmit={(event) => { event.preventDefault(); create(); }}>
      <input className="input" aria-label={t("editor.name.label")} placeholder={t("editor.name.label")}
        value={creating.name} autoFocus disabled={working}
        onChange={(event) => { setCreating({ parentId, name: event.target.value }); }}
        onKeyDown={(event) => {
          if (event.key === "Escape") { event.stopPropagation(); setCreating(null); }
        }} />
    </form>
  ) : null;

  return (
    <>
      <Dialog width={792} label={t("title")} bare className="settings-dialog tag-manager-dialog" onClose={onClose}
        onBeforeClose={() => {
          if (creating) { setCreating(null); return false; }
          if (dirty || working) { guard(onClose); return false; }
          return true;
        }}>
        <div className={`settings-modal tag-manager${compactDetail && selected ? " tag-manager-detail" : ""}`}>
          <header className="settings-heading">
            <h1>{t("title")}</h1>
            <DialogDismissButton className="btn-icon" aria-label={tc("action.close")}><XIcon size={17} /></DialogDismissButton>
          </header>
          <aside className="tag-list" aria-label={t("title")}>
            <div className="tag-list-filter">
              <input className="input" value={filter} placeholder={t("list.filterPlaceholder")}
                aria-label={t("list.filterPlaceholder")} onChange={(event) => { setFilter(event.target.value); }} />
            </div>
            <div className="tag-list-scroll" onDragLeave={(event) => {
              if (event.relatedTarget instanceof Node && event.currentTarget.contains(event.relatedTarget)) return;
              setDrop(null);
            }}>
              {visible.map(({ node, depth, effectiveColor }) => (
                <div key={node.id}>
                  {renderGap(node.id, true)}
                  <div className={`tag-catalog-row${drop?.target === node.id && drop.place === "inside" ? " receiving" : ""}`}
                    style={{ paddingInlineStart: needle ? 5 : 5 + depth * 12 }}
                    draggable={!dirty && !creating && !working}
                    onDragStart={(event) => {
                      dragged.current = node.id;
                      event.dataTransfer.setData("text/plain", String(node.id));
                      event.dataTransfer.effectAllowed = "move";
                    }}
                    onDragEnd={endDrag}
                    onDragOver={(event) => {
                      const source = dragged.current == null ? null : rowsById.get(dragged.current)?.node;
                      if (!source) return;
                      const bounds = event.currentTarget.getBoundingClientRect();
                      const part = (event.clientY - bounds.top) / bounds.height;
                      const next = resolveDrop(source, node, part < .25 ? "before" : part > .75 ? "after" : "inside", depth);
                      setDrop((old) => old?.target === next?.target && old?.place === next?.place ? old : next);
                      if (next) { event.preventDefault(); event.dataTransfer.dropEffect = "move"; }
                    }}
                    onDrop={commitDrop}>
                    {node.children.length > 0 && !needle ? (
                      <button type="button" className="btn-icon tag-tree-caret" aria-expanded={!collapsed.has(node.id)}
                        aria-label={t("list.toggleBranch", { name: node.name })}
                        onClick={() => { setCollapsed((previous) => {
                          const next = new Set(previous);
                          if (next.has(node.id)) next.delete(node.id); else next.add(node.id);
                          return next;
                        }); }}>
                        <CaretRightIcon size={12} className={collapsed.has(node.id) ? "" : "expanded"} />
                      </button>
                    ) : <span className="tag-tree-caret" aria-hidden />}
                    <button className="tag-catalog-name" type="button" aria-pressed={selectedId === node.id}
                      onClick={() => { pick(node); }}>
                      <span className="tree-dot" style={{ background: tagPalette(node.path, effectiveColor).dot }} />
                      <span>{needle ? node.path : node.name}</span><small>{node.sample_count}</small>
                    </button>
                    <button type="button" className="btn-icon tag-child-add" aria-label={t("list.new.inside", { name: node.name })}
                      onClick={() => { beginCreate(node.id); }}><PlusIcon size={14} /></button>
                  </div>
                  {renderCreate(node.id, depth + 1)}
                  {renderGap(node.id, false)}
                </div>
              ))}
              {renderCreate(null, 0) ?? (
                <button type="button" className="sidebar-action tag-root-add" onClick={() => { beginCreate(null); }}>
                  <PlusIcon size={16} />{t("list.new.label")}
                </button>
              )}
              {creating && error ? <p className="error-text tag-create-error" role="alert">{error}</p> : null}
            </div>
          </aside>

          <main className="tag-editor">
            {selected && edited && palette ? (
              <>
                <button type="button" className="tag-compact-back btn"
                  onClick={() => { guard(() => { setDraft(null); setCompactDetail(false); }); }}>
                  <ArrowLeftIcon size={14} />{t("list.back")}
                </button>
                <h2>{selected.path}</h2>
                <div className="tag-editor-summary">
                  <span>{t("editor.samples", { count: selected.sample_count })}</span>
                  <button type="button" className="btn" onClick={() => { guard(() => { onFilter(selected.path); }); }}>
                    <FunnelIcon size={15} />{t("editor.filterLibrary")}
                  </button>
                </div>
                <div className="tag-editor-field field">
                  <label htmlFor="tag-name">{t("editor.name.label")}</label>
                  <input id="tag-name" className="input" value={edited.name}
                    onChange={(event) => { setDraft({ ...edited, name: event.target.value }); }} />
                </div>
                <div className="tag-editor-field tag-parent-field">
                  <label>{t("editor.parent.label")}</label>
                  <button type="button" className="input" aria-expanded={parentOpen} onClick={() => { setParentOpen((open) => !open); }}>
                    {parent?.node.path ?? t("editor.parent.none")}
                    <CaretRightIcon size={13} className="tag-parent-caret" aria-hidden />
                  </button>
                  {parentOpen ? (
                    <Popover label={t("editor.parent.label")} align="left" onClose={() => { setParentOpen(false); }}>
                      <input className="input" autoFocus aria-label={t("editor.parent.search")} placeholder={t("editor.parent.search")}
                        value={parentFilter} onChange={(event) => { setParentFilter(event.target.value); }} />
                      {[null, ...flat.map(({ node }) => node).filter((node) =>
                        node.id !== selected.id && !node.path.startsWith(`${selected.path}/`)
                        && node.path.toLowerCase().includes(parentFilter.trim().toLowerCase()),
                      )].map((node) => (
                        <button type="button" key={node?.id ?? "root"} onClick={() => {
                          setDraft({ ...edited, parentId: node?.id ?? null });
                          setParentOpen(false);
                          setParentFilter("");
                        }}>
                          {node ? <span className="tree-dot" style={{ background: tagPalette(node.path, rowsById.get(node.id)?.effectiveColor).dot }} /> : null}
                          {node?.path ?? t("editor.parent.none")}
                        </button>
                      ))}
                    </Popover>
                  ) : null}
                </div>

                <div className="tag-editor-colors">
                  <div className="tag-editor-colors-label">{t("editor.color.label")}</div>
                  <button type="button" className="tag-swatch-inherit" aria-pressed={edited.color == null}
                    onClick={() => { setDraft({ ...edited, color: null }); }}>
                    <span className="tag-swatch-ghost" style={{ background: palette.dot }} />
                    {parent ? t("editor.color.inheritFrom", { parent: parent.node.name }) : t("editor.color.inheritNone")}
                  </button>
                  <div className="tag-swatch-row">
                    {tagSwatchChoices().map(({ css, storedHex }) => (
                      <button key={css} type="button" className={`tag-swatch-pick${edited.color === (storedHex ?? css) ? " on" : ""}`}
                        style={{ background: css }} aria-label={storedHex ?? css} aria-pressed={edited.color === (storedHex ?? css)}
                        onClick={() => { setDraft({ ...edited, color: storedHex ?? css }); }} />
                    ))}
                  </div>
                </div>
                <div className="tag-editor-preview">
                  {t("editor.color.preview")}
                  <TagPill path={destinationPath} color={effectiveColor} />
                </div>
                <div className="tag-order" aria-label={t("editor.order")}>
                  <span>{t("editor.order")}</span>
                  {([-1, 1] as const).map((direction) => (
                    <button type="button" key={direction} className="btn-icon"
                      aria-label={t(direction < 0 ? "editor.moveUp" : "editor.moveDown")}
                      disabled={working || dirty || selectedPosition + direction < 0 || selectedPosition + direction >= siblings.length}
                      onClick={() => { void run(() => ipc.updateTag(selected.id, { ...draftOf(selected), position: selectedPosition + direction })); }}>
                      {direction < 0 ? <ArrowUpIcon size={15} /> : <ArrowDownIcon size={15} />}
                    </button>
                  ))}
                </div>
                {error && !creating ? <p className="error-text" role="alert">{error}</p> : null}
                <footer className="tag-editor-actions">
                  <button type="button" className="btn btn-secondary" disabled={working}
                    onClick={() => { guard(() => { setConfirmDelete(selected); }); }}>
                    <TrashIcon size={14} />{t("editor.delete.action")}
                  </button>
                  <button type="button" className="btn btn-primary" disabled={working || !dirty || !edited.name.trim()}
                    onClick={() => { void run(() => ipc.updateTag(selected.id, edited), () => { setDraft(null); }); }}>
                    {t("editor.save")}
                  </button>
                </footer>
              </>
            ) : <p className="tag-editor-empty">{t("editor.selectHint")}</p>}
          </main>
        </div>
      </Dialog>
      {confirmDelete ? (
        <TagDeleteDialog tag={confirmDelete} targets={targets} onCancel={() => { setConfirmDelete(null); }}
          onConfirm={() => { void run(() => ipc.deleteTag(confirmDelete.id, true), () => {
            setConfirmDelete(null);
            setSelectedId(null);
            setCompactDetail(false);
          }); }} />
      ) : null}
      {discard ? (
        <Dialog width={410} label={t("discard.title")} onClose={() => { setDiscard(null); }}>
          <h2 className="dialog-title">{t("discard.title")}</h2>
          <div className="dialog-actions">
            <DialogDismissButton className="btn btn-secondary">{tc("action.cancel")}</DialogDismissButton>
            <button type="button" className="btn btn-danger" onClick={() => { setDiscard(null); setDraft(null); discard.proceed(); }}>
              {t("discard.action")}
            </button>
          </div>
        </Dialog>
      ) : null}
    </>
  );
}
