import { invoke } from "@tauri-apps/api/core";
import { currentMonitor, getCurrentWindow, LogicalSize, monitorFromPoint, PhysicalPosition } from "@tauri-apps/api/window";
import { type RefObject, useEffect, useRef, useState } from "react";
import { motionMs, prefersReducedMotion } from "../ui/motion";
import { isApplePlatform, isWindowsPlatform } from "./bindings";
import { parseInvokeError } from "./appError";
import { showAppError } from "./errorToastStore";
import { readWindowWorkspace, saveWindowWorkspace, type WindowBounds } from "./workspace";
import { fitWindowBounds, WINDOW_LIMITS } from "./workspaceWindowBounds";

function readBounds(previous?: WindowBounds): Promise<WindowBounds> {
  const win = getCurrentWindow();
  return Promise.all([win.innerSize(), win.outerPosition(), win.scaleFactor(), win.isMaximized()])
    .then(([size, position, scale, maximized]) => {
      if (maximized && previous) return { ...previous, maximized };
      const { width, height } = size.toLogical(scale);
      return { width, height, x: position.x, y: position.y, maximized };
    });
}

async function applyBounds(bounds: WindowBounds, compact: boolean, animate = false) {
  const win = getCurrentWindow();
  const [monitor, maximized] = await Promise.all([
    monitorFromPoint(bounds.x, bounds.y).then(async (target) => target ?? await currentMonitor()),
    win.isMaximized(),
  ]);
  const area = monitor?.workArea;
  const scale = monitor?.scaleFactor ?? await win.scaleFactor();
  const available = area?.size.toLogical(scale);
  const { width, height, limits } = fitWindowBounds(bounds, compact, available);
  if (maximized) await win.unmaximize();
  await win.setSizeConstraints({
    minWidth: Math.min(WINDOW_LIMITS.compact.minWidth, limits.minWidth),
    minHeight: Math.min(WINDOW_LIMITS.compact.minHeight, limits.minHeight),
    maxWidth: WINDOW_LIMITS.full.maxWidth,
    maxHeight: WINDOW_LIMITS.full.maxHeight,
  });
  if (animate) await invoke("animate_workspace_resize", { width, height });
  else await win.setSize(new LogicalSize(width, height));
  await win.setSizeConstraints(limits);
  if (isApplePlatform() || isWindowsPlatform()) await win.setMaximizable(!compact);
  if (area) {
    const outer = await win.outerSize();
    const { position, size } = area;
    await win.setPosition(new PhysicalPosition(
      Math.max(position.x, Math.min(bounds.x, position.x + size.width - outer.width)),
      Math.max(position.y, Math.min(bounds.y, position.y + size.height - outer.height)),
    ));
  }
  if (bounds.maximized && !compact) await win.maximize();
}

export function useWorkspaceWindow(transitionOverlay: RefObject<HTMLElement | null>) {
  const [saved] = useState(readWindowWorkspace);
  const workspace = useRef(saved);
  const [compact, setCompact] = useState(saved.compact);
  const [ready, setReady] = useState(!saved.full && !saved.small);
  const [resizing, setResizing] = useState(false);
  const switching = useRef(false);
  const sequence = useRef(0);
  const restoration = useRef<Promise<void> | null>(null);

  useEffect(() => {
    const target = saved[saved.compact ? "small" : "full"];
    if (!target) { setReady(true); return; }
    let active = true;
    restoration.current ??= applyBounds(target, saved.compact).catch(console.error);
    void restoration.current.then(() => { if (active) setReady(true); });
    return () => { active = false; };
  }, [saved]);

  useEffect(() => {
    if (!ready) return;
    const win = getCurrentWindow();
    let active = true;
    let timer = 0;
    const onGeometry = () => {
      if (switching.current) return;
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        const revision = ++sequence.current;
        const mode = workspace.current.compact ? "small" : "full";
        void readBounds(workspace.current[mode]).then((bounds) => {
          if (!active || switching.current || revision !== sequence.current) return;
          workspace.current = { ...workspace.current, [mode]: bounds };
          saveWindowWorkspace(workspace.current);
        }).catch(console.error);
      }, 120);
    };
    const listeners = [win.onResized(onGeometry), win.onMoved(onGeometry)];
    for (const listener of listeners) void listener.catch(console.error);
    return () => {
      active = false;
      window.clearTimeout(timer);
      for (const listener of listeners) void listener.then((unlisten) => { unlisten(); }, () => undefined);
    };
  }, [ready]);

  const toggle = async () => {
    if (switching.current) return;
    switching.current = true;
    sequence.current += 1;
    setResizing(true);
    const state = workspace.current;
    const source = state.compact ? "small" : "full";
    const destination = state.compact ? "full" : "small";
    const nextCompact = !state.compact;
    const animate = !prefersReducedMotion();
    const overlay = animate ? transitionOverlay.current : null;
    const outgoing = overlay?.animate(
      { backgroundColor: ["transparent", "color-mix(in srgb, var(--color-results) 26%, transparent)"], backdropFilter: ["blur(0px)", "blur(4px)"] },
      { duration: motionMs("--motion-fast"), easing: "ease-out", fill: "forwards" },
    );
    let before: WindowBounds | undefined;
    try {
      before = await readBounds(state[source]);
      const desired = state[destination];
      const target = desired
        ? { ...desired, x: before.x, y: before.y }
        : { ...before, width: state.compact ? 1440 : 480, height: state.compact ? 900 : 680, maximized: false };
      await applyBounds(target, nextCompact, animate);
      const after = await readBounds(target);
      workspace.current = { compact: nextCompact, [source]: before, [destination]: after };
      saveWindowWorkspace(workspace.current);
      setCompact(nextCompact);
    } catch (error) {
      if (before) await applyBounds(before, state.compact).catch(console.error);
      showAppError(parseInvokeError(error));
    } finally {
      if (outgoing && overlay) {
        const { backgroundColor, backdropFilter } = getComputedStyle(overlay);
        const incoming = overlay.animate(
          { backgroundColor: [backgroundColor, "transparent"], backdropFilter: [backdropFilter, "blur(0px)"] },
          { duration: motionMs("--motion-base"), easing: "ease-out" },
        );
        outgoing.cancel();
        await incoming.finished.catch(() => undefined);
      }
      switching.current = false;
      setResizing(false);
    }
  };

  return { ready, compact, resizing, toggle };
}
