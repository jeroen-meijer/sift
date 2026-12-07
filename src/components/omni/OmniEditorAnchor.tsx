import { useLayoutEffect, useRef, type ReactNode } from "react";
import { suggestMenuPlacement } from "../../lib/suggestPlacement";
import { PopupSurface } from "../../ui/PopupSurface";

export function OmniEditorAnchor({ children, getAnchor }: { children: ReactNode; getAnchor: () => HTMLElement | null }) {
  const panel = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const place = () => {
      const anchor = getAnchor()?.getBoundingClientRect();
      const el = panel.current;
      if (!el || !anchor) return;
      const { left, top } = suggestMenuPlacement({
        anchorLeft: anchor.left, anchorBottom: anchor.bottom, viewportWidth: window.innerWidth,
        preferredWidth: el.offsetWidth,
      });
      el.style.left = `${String(left)}px`;
      el.style.top = `${String(top)}px`;
      el.style.maxHeight = `${String(Math.max(100, window.innerHeight - top - 8))}px`;
    };
    place();
    window.addEventListener("resize", place);
    window.addEventListener("scroll", place, true);
    return () => {
      window.removeEventListener("resize", place);
      window.removeEventListener("scroll", place, true);
    };
  }, [getAnchor]);
  return <PopupSurface ref={panel} className="omni-editor-anchor" onClick={(event) => { event.stopPropagation(); }}>{children}</PopupSurface>;
}
