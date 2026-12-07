import type { ReactNode } from "react";
import { tagPalette } from "../lib/tagColors";

export function TagPill({ path, color, children }: { path: string; color: string | null | undefined; children?: ReactNode }) {
  const palette = tagPalette(path, color);
  return (
    <span className={children ? "tag-chip tag-chip-removable" : "tag-chip"} style={{ background: palette.bg, color: palette.fg }} title={path}>
      <span className="tag-chip-label">{path}</span>
      {children}
    </span>
  );
}
