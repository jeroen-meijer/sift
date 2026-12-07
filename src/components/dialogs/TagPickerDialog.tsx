import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { flattenTags, type SampleRow, type TagNode } from "../../lib/ipc";
import { tagPalette } from "../../lib/tagColors";
import { Checkbox } from "../../ui/Checkbox";
import { Dialog, DialogDismissButton } from "../../ui/Dialog";

interface Props {
  tags: TagNode[];
  targets: SampleRow[];
  onApply: (ids: number[], edits: { tagId: number; included: boolean }[]) => Promise<void>;
  onClose: () => void;
}

export function TagPickerDialog({ tags, targets, onApply, onClose }: Props) {
  const { t } = useTranslation("library");
  const { t: tc } = useTranslation("common");
  const [filter, setFilter] = useState("");
  const [edits, setEdits] = useState(new Map<number, boolean>());
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const assigned = useMemo(() => {
    const counts = new Map<number, number>();
    for (const sample of targets) {
      for (const tag of sample.tags) counts.set(tag.id, (counts.get(tag.id) ?? 0) + 1);
    }
    return counts;
  }, [targets]);
  const needle = filter.trim().toLowerCase();
  const rows = flattenTags(tags).filter(({ node }) => node.path.toLowerCase().includes(needle));

  const apply = async () => {
    if (edits.size === 0 || saving) return;
    setSaving(true);
    setError(null);
    try {
      await onApply(targets.map(({ id }) => id), [...edits].map(([tagId, included]) => ({ tagId, included })));
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
      setSaving(false);
    }
  };

  return (
    <Dialog width={500} label={t("tagsDialog.title")} onClose={onClose} onBeforeClose={() => !saving}>
      <h2 className="dialog-title">{t("tagsDialog.title")}</h2>
      <p className="dialog-body dialog-body-spaced">{t("tagsDialog.body", { count: targets.length })}</p>
      <input className="input" value={filter} placeholder={t("tagsDialog.filterPlaceholder")}
        aria-label={t("tagsDialog.filterPlaceholder")} autoFocus onChange={(event) => { setFilter(event.target.value); }} />
      <div className="tag-picker-list">
        {rows.map(({ node, depth, effectiveColor }) => {
          const count = assigned.get(node.id) ?? 0;
          const original = count === targets.length ? true : count === 0 ? false : null;
          const value = edits.get(node.id) ?? original;
          return (
            <div key={node.id} style={{ paddingInlineStart: needle ? 0 : depth * 14 }}>
              <Checkbox checked={value === true} mixed={value === null} disabled={saving} onChange={(included) => {
                setEdits((previous) => {
                  const next = new Map(previous);
                  if (included === original) next.delete(node.id); else next.set(node.id, included);
                  return next;
                });
              }}>
                <span className="tree-dot" style={{ background: tagPalette(node.path, effectiveColor).dot }} />
                <span>{needle ? node.path : node.name}</span>
              </Checkbox>
            </div>
          );
        })}
      </div>
      {error ? <p className="error-text" role="alert">{error}</p> : null}
      <div className="dialog-actions">
        <DialogDismissButton className="btn btn-secondary" disabled={saving}>{tc("action.cancel")}</DialogDismissButton>
        <button type="button" className="btn btn-primary" disabled={saving || edits.size === 0} onClick={() => { void apply(); }}>
          {t("tagsDialog.apply")}
        </button>
      </div>
    </Dialog>
  );
}
