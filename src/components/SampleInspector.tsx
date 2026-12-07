import { PlusIcon, StarIcon, XIcon } from "@phosphor-icons/react";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { formatTime, splitFilename } from "../lib/format";
import { flattenTags, type SampleRow, type TagNode } from "../lib/ipc";
import { folderChipLabel } from "../lib/omni";
import { SEARCH_INPUT_ATTRS } from "../lib/searchInputAttrs";
import { tagPalette } from "../lib/tagColors";
import { CopyableText } from "../ui/CopyableText";
import { ChromeButton } from "../ui/ChromeButton";
import { Popover } from "../ui/Popover";
import { PillSelect } from "../ui/PillSelect";
import { TagPill } from "../ui/TagPill";

interface Props {
  sample: SampleRow;
  allTags: TagNode[];
  roots: readonly { path: string; name: string }[];
  onToggleFavorite: () => void;
  onAddTag: (tagId: number) => void;
  onRemoveTag: (tagId: number) => void;
  onSetType: (type: string) => void;
  onEdit: (panel: "bpm" | "key", x: number, y: number) => void;
}

export function SampleInspector({ sample, allTags, roots, onToggleFavorite, onAddTag, onRemoveTag, onSetType, onEdit }: Props) {
  const { t } = useTranslation("library");
  const [tagPickerOpen, setTagPickerOpen] = useState(false);
  const [tagFilter, setTagFilter] = useState("");

  const available = useMemo(() => {
    const onSample = new Set(sample.tags.map((tag) => tag.id));
    const needle = tagFilter.trim().toLowerCase();
    return flattenTags(allTags)
      .filter(({ node }) => !onSample.has(node.id))
      .filter(({ node }) => !needle || node.path.toLowerCase().includes(needle));
  }, [allTags, sample, tagFilter]);

  const displayPath = useMemo(
    () => folderChipLabel(sample.path, roots),
    [sample, roots],
  );

  const unknown = t("inspector.unknown");
  const { base, ext } = splitFilename(sample.filename);
  const metadata = [
    [t("inspector.format"), sample.format ?? sample.extension],
    [t("inspector.duration"), sample.duration_ms == null ? unknown : formatTime(sample.duration_ms / 1000)],
    [t("inspector.channels"), sample.channels === 1 ? t("inspector.mono") : sample.channels === 2 ? t("inspector.stereo") : sample.channels ?? unknown],
    [t("inspector.sampleRate"), sample.sample_rate == null ? unknown : t("inspector.hertz", { rate: sample.sample_rate.toLocaleString() })],
    [t("inspector.bitDepth"), sample.bit_depth == null ? unknown : t("inspector.bits", { bits: sample.bit_depth })],
    [t("inspector.added"), sample.date_added_ms == null ? unknown : new Date(sample.date_added_ms).toLocaleDateString()],
    [t("inspector.created"), sample.date_created_ms == null ? unknown : new Date(sample.date_created_ms).toLocaleDateString()],
  ];
  return (
    <aside className="sample-inspector" aria-label={t("inspector.title")}>
      <h2>{t("inspector.title")}</h2>
      <div className="inspector-identity">
        <strong title={sample.filename}>{base}<span className="name-ext">{ext}</span></strong>
        <ChromeButton className="detail-fav" aria-label={t("inspector.favorite")}
          aria-pressed={sample.favorite} onClick={onToggleFavorite}>
          <StarIcon size={16} weight={sample.favorite ? "fill" : "regular"} />
        </ChromeButton>
      </div>
      <CopyableText text={sample.path} display={displayPath} />
      <dl className="inspector-metadata">
        {metadata.map(([label, value]) => <div key={label}><dt>{label}</dt><dd>{value}</dd></div>)}
      </dl>
      <div className="inspector-field">
        <span>{t("table.column.type")}</span>
        <PillSelect variant="input" label={t("table.column.type")} value={sample.sample_type ?? ""} options={[
          { value: "", label: unknown },
          { value: "loop", label: t("table.type.loop") },
          { value: "one-shot", label: t("table.type.oneShot") },
        ]} onChange={onSetType} />
      </div>
      {(["bpm", "key"] as const).map((field) => (
        <div className="inspector-field" key={field}>
          <span>{t(`inspector.${field}`)}</span>
          <button type="button" className="input" aria-label={t(`inspector.${field}`)} onClick={(event) => {
            const rect = event.currentTarget.getBoundingClientRect();
            onEdit(field, rect.left, rect.bottom);
          }}>{(field === "bpm" ? sample.bpm : sample.key_name) ?? unknown}</button>
        </div>
      ))}
      <div className="inspector-field">
        <span>{t("inspector.tags")}</span>
        <div className="inspector-tags">
          {sample.tags.map((tag) => (
              <TagPill key={tag.id} path={tag.path} color={tag.color}>
                <button
                  type="button"
                  className="tag-chip-x"
                  aria-label={t("detail.removeTag")}
                  onClick={() => {
                    onRemoveTag(tag.id);
                  }}
                >
                  <XIcon size={9} />
                </button>
              </TagPill>
          ))}

          <div className="detail-tag-add">
            <button
              type="button"
              className="tag-add-btn"
              title={t("detail.addTag")}
              aria-label={t("detail.addTag")}
              aria-expanded={tagPickerOpen}
              onPointerDown={(e) => {
                if (tagPickerOpen) e.stopPropagation();
              }}
              onClick={() => {
                setTagPickerOpen((open) => !open);
              }}
            >
              <PlusIcon size={11} />
            </button>
            {tagPickerOpen ? (
              <Popover
                label={t("detail.addTag")}
                onClose={() => {
                  setTagPickerOpen(false);
                  setTagFilter("");
                }}
              >
                <input
                  className="input popover-search"
                  value={tagFilter}
                  placeholder={t("detail.tagFilter.placeholder")}
                  aria-label={t("detail.tagFilter.placeholder")}
                  autoFocus
                  {...SEARCH_INPUT_ATTRS}
                  onChange={(e) => {
                    setTagFilter(e.target.value);
                  }}
                  onKeyDown={(e) => {
                    e.stopPropagation();
                  }}
                />
                {available.length === 0 ? (
                  <div className="popover-label">
                    {tagFilter.trim() ? t("detail.tagFilter.empty") : t("detail.noMoreTags")}
                  </div>
                ) : (
                  available.map(({ node, effectiveColor }) => (
                    <button
                      key={node.id}
                      type="button"
                      onClick={() => {
                        onAddTag(node.id);
                        setTagPickerOpen(false);
                        setTagFilter("");
                      }}
                    >
                      <span
                        className="tree-dot"
                        style={{ background: tagPalette(node.path, effectiveColor).dot }}
                      />
                      {node.path}
                    </button>
                  ))
                )}
              </Popover>
            ) : null}
          </div>

        </div>
      </div>
    </aside>
  );
}
