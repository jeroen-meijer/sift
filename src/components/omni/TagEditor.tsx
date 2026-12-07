import { ShortcutHint } from "../../ui/ShortcutHint";
import { CheckSquareIcon, MinusSquareIcon, SquareIcon } from "@phosphor-icons/react";
import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { flattenTags, type TagNode } from "../../lib/ipc";
import { SEARCH_INPUT_ATTRS } from "../../lib/searchInputAttrs";
import { tagPalette } from "../../lib/tagColors";
import { OmniEditorChrome } from "./OmniEditorChrome";

export interface TagEditorValue {
  include: string[];
  exclude: string[];
}

interface Props {
  value: TagEditorValue;
  tags: TagNode[];
  /** Remaining sample count if this tag were added (path → count). */
  tagCounts: Map<string, number>;
  onChange: (next: TagEditorValue) => void;
  onConfirm: (next?: TagEditorValue) => void;
  onCancel: () => void;
}

interface Row {
  path: string;
  name: string;
  depth: number;
  color: string | null;
}

function matchesSegment(path: string, query: string): boolean {
  const q = query.toLowerCase();
  return path
    .toLowerCase()
    .split("/")
    .some((seg) => seg.startsWith(q));
}

export function TagEditor({
  value,
  tags,
  tagCounts,
  onChange,
  onConfirm,
  onCancel,
}: Props) {
  const { t } = useTranslation("common");
  const inputRef = useRef<HTMLInputElement>(null);
  const [q, setQ] = useState("");
  const [hi, setHi] = useState(-1);

  useEffect(() => {
    inputRef.current?.focus();
  }, []);

  const rows: Row[] = useMemo(() => {
    const flat = flattenTags(tags).map(({ node, depth, effectiveColor }) => ({
      path: node.path,
      name: node.name,
      depth,
      color: effectiveColor,
    }));
    if (!q.trim()) return flat;
    return flat
      .filter((r) => matchesSegment(r.path, q.trim()))
      .map((r) => ({ ...r, depth: 0 }));
  }, [tags, q]);

  const search = (text: string) => {
    setQ(text);
    setHi(text.trim() ? 0 : -1);
  };

  const toggled = (path: string, asExclude: boolean): TagEditorValue => {
    if (asExclude) {
      const excluded = value.exclude.includes(path);
      return {
        include: value.include.filter((p) => p !== path),
        exclude: excluded
          ? value.exclude.filter((p) => p !== path)
          : [...value.exclude.filter((p) => p !== path), path],
      };
    }
    return {
      include: value.include.includes(path)
        ? value.include.filter((p) => p !== path)
        : [...value.include, path],
      exclude: value.exclude.filter((p) => p !== path),
    };
  };

  return (
    <OmniEditorChrome title={t("omni.editor.tagTitle")} onConfirm={() => { onConfirm(); }} onCancel={onCancel} hint={<><span><ShortcutHint hint="Enter" variant="inline" /> {t("omni.editor.tagAdds")}</span><span><ShortcutHint hint="⇧Enter" variant="inline" /> {t("omni.editor.tagExcludes")}</span><span><ShortcutHint hint="Tab" variant="inline" /> {t("omni.editor.tagTab")}</span></>}>
      <input
        ref={inputRef}
        className="input omni-tag-search"
        {...SEARCH_INPUT_ATTRS}
        placeholder={t("omni.editor.tagSearch")}
        value={q}
        onChange={(e) => {
          search(e.target.value);
        }}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            e.preventDefault();
            onCancel();
            return;
          }
          if (e.key === "ArrowDown") {
            e.preventDefault();
            setHi((i) => Math.min(rows.length - 1, Math.max(0, i + 1)));
            return;
          }
          if (e.key === "ArrowUp") {
            e.preventDefault();
            setHi((i) => Math.max(0, i - 1));
            return;
          }
          if (e.key === "Backspace" && q === "") {
            e.preventDefault();
            if (value.exclude.length > 0) {
              onChange({ ...value, exclude: value.exclude.slice(0, -1) });
            } else if (value.include.length > 0) {
              onChange({ ...value, include: value.include.slice(0, -1) });
            }
            return;
          }
          const highlighted = hi >= 0 ? rows[hi] : undefined;
          if (e.key === "Enter" && e.shiftKey && highlighted) {
            e.preventDefault();
            onChange(toggled(highlighted.path, true));
            search("");
            return;
          }
          if ((e.key === "Enter" || e.key === ",") && highlighted) {
            e.preventDefault();
            onChange(toggled(highlighted.path, false));
            search("");
            return;
          }
          if (e.key === "Enter" && !highlighted) {
            e.preventDefault();
            onConfirm();
            return;
          }
          if (e.key === "Tab" || (e.key === " " && highlighted && q.trim())) {
            e.preventDefault();
            onConfirm(highlighted && q.trim() ? toggled(highlighted.path, false) : undefined);
          }
        }}
      />
      <div className="omni-tag-list">
        {rows.map((row, i) => {
          const included = value.include.includes(row.path);
          const excluded = value.exclude.includes(row.path);
          const palette = tagPalette(row.path, row.color);
          const count = tagCounts.get(row.path) ?? 0;
          return (
            <div
              key={row.path}
              className={`omni-tag-row${i === hi ? " hi" : ""}`}
              onMouseEnter={() => {
                setHi(i);
              }}
              onMouseDown={(e) => {
                e.preventDefault();
              }}
              onClick={() => {
                onChange(toggled(row.path, false));
                search("");
              }}
            >
              <span style={{ width: row.depth * 12 }} className="omni-tag-pad" />
              {excluded ? (
                <MinusSquareIcon size={14} weight="fill" className="omni-tag-check excl" />
              ) : included ? (
                <CheckSquareIcon size={14} weight="fill" className="omni-tag-check on" />
              ) : (
                <SquareIcon size={14} className="omni-tag-check" />
              )}
              <span className="omni-chip-dot" style={{ background: palette.dot }} />
              <span className="omni-tag-name">{q.trim() ? row.path : row.name}</span>
              <span className="omni-tag-count mono">{count}</span>
              {!excluded ? (
                <button
                  type="button"
                  className="omni-tag-not"
                  title={t("omni.editor.tagNot")}
                  onClick={(e) => {
                    e.stopPropagation();
                    onChange(toggled(row.path, true));
                  }}
                >
                  not
                </button>
              ) : null}
            </div>
          );
        })}
      </div>
    </OmniEditorChrome>
  );
}
