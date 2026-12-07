import {
  ArrowsInIcon,
  ArrowsOutIcon,
  CopySimpleIcon,
  DotsThreeIcon,
  FolderPlusIcon,
  SidebarSimpleIcon,
  WaveformIcon,
  GearIcon,
  MinusIcon,
  SquareIcon,
  TagIcon,
  XIcon,
} from "@phosphor-icons/react";
import { currentMonitor, getCurrentWindow, LogicalSize, PhysicalPosition } from "@tauri-apps/api/window";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { isWindowsPlatform } from "../lib/bindings";
import { parseInvokeError } from "../lib/appError";
import { showAppError } from "../lib/errorToastStore";
import { Menu } from "../ui/Menu";

interface Props {
  onSettings: () => void;
  onTags: () => void;
  onAddFolder: () => void;
  inLibrary: boolean;
  inspectorOpen: boolean;
  onToggleInspector: () => void;
}

function beginDrag(e: React.MouseEvent) {
  if (e.button !== 0) return;
  // Buttons and other controls keep normal clicks.
  if ((e.target as HTMLElement).closest("button, a, input, select, textarea")) return;
  e.preventDefault();
  const win = getCurrentWindow();
  if (e.detail === 2) {
    void win.toggleMaximize();
    return;
  }
  void win.startDragging();
}

function WindowCaptionButtons() {
  const { t } = useTranslation("common");
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    const win = getCurrentWindow();
    let unlisten: (() => void) | undefined;
    let cancelled = false;

    void win.isMaximized().then((value) => {
      if (!cancelled) setMaximized(value);
    });
    void win.onResized(() => {
      void win.isMaximized().then((value) => {
        if (!cancelled) setMaximized(value);
      });
    }).then((fn) => {
      if (cancelled) {
        fn();
        return;
      }
      unlisten = fn;
    });

    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  const win = getCurrentWindow();

  return (
    <div className="titlebar-caption" role="group" aria-label={t("chrome.windowControls")}>
      <button
        type="button"
        className="titlebar-caption-btn"
        title={t("chrome.minimize")}
        aria-label={t("chrome.minimize")}
        onClick={() => {
          void win.minimize();
        }}
      >
        <MinusIcon size={10} weight="bold" />
      </button>
      <button
        type="button"
        className="titlebar-caption-btn"
        title={maximized ? t("chrome.restore") : t("chrome.maximize")}
        aria-label={maximized ? t("chrome.restore") : t("chrome.maximize")}
        onClick={() => {
          void win.toggleMaximize();
        }}
      >
        {maximized ? <CopySimpleIcon size={10} /> : <SquareIcon size={10} weight="bold" />}
      </button>
      <button
        type="button"
        className="titlebar-caption-btn titlebar-caption-close"
        title={t("action.close")}
        aria-label={t("action.close")}
        onClick={() => {
          void win.close();
        }}
      >
        <XIcon size={10} weight="bold" />
      </button>
    </div>
  );
}

interface WindowSize {
  width: number;
  height: number;
  maximized: boolean;
}

export function TitleBar({ onSettings, onTags, onAddFolder, inLibrary, inspectorOpen, onToggleInspector }: Props) {
  const { t } = useTranslation("common");
  const { t: tl } = useTranslation("library");
  const windowsChrome = isWindowsPlatform();
  const [fullSize, setFullSize] = useState<WindowSize | null>(null);
  const [resizing, setResizing] = useState(false);
  const [actions, setActions] = useState<{ x: number; y: number } | null>(null);
  const actionRef = useRef<HTMLButtonElement>(null);

  const switchSize = async () => {
    if (resizing) return;
    setResizing(true);
    const win = getCurrentWindow();
    let before: WindowSize | null = null;
    try {
      const [monitor, scale, maximized, position] = await Promise.all([
        currentMonitor(), win.scaleFactor(), win.isMaximized(), win.outerPosition(),
      ]);
      if (maximized) await win.unmaximize();
      const inner = (await win.innerSize()).toLogical(scale);
      before = { width: inner.width, height: inner.height, maximized };
      const target = fullSize ?? { width: 480, height: 680, maximized: false };
      const bounds = monitor?.workArea;
      const available = bounds?.size.toLogical(scale);
      const width = Math.min(target.width, available?.width ?? target.width);
      const height = Math.min(target.height, available?.height ?? target.height);
      await win.setSize(new LogicalSize(width, height));
      if (bounds) {
        const outer = await win.outerSize();
        const { position: origin, size } = bounds;
        const x = Math.max(origin.x, Math.min(position.x, origin.x + size.width - outer.width));
        const y = Math.max(origin.y, Math.min(position.y, origin.y + size.height - outer.height));
        await win.setPosition(new PhysicalPosition(x, y));
      }
      if (target.maximized) await win.maximize();
      setFullSize(fullSize ? null : before);
    } catch (error) {
      if (before) {
        await win.setSize(new LogicalSize(before.width, before.height)).catch(console.error);
        if (before.maximized) await win.maximize().catch(console.error);
      }
      showAppError(parseInvokeError(error));
    } finally {
      setResizing(false);
    }
  };

  const viewLabel = t(fullSize ? "chrome.fullView" : "chrome.compactView");
  const inspectorLabel = t(inspectorOpen ? "chrome.hideDetails" : "chrome.showDetails");
  return (
    <header
      className={`titlebar${windowsChrome ? " titlebar--windows" : ""}${inLibrary ? " titlebar--library" : ""}`}
      data-tauri-drag-region
      onMouseDown={beginDrag}
    >
      {!windowsChrome ? <div className="titlebar-spacer" aria-hidden data-tauri-drag-region /> : null}
      <div className="titlebar-title" data-tauri-drag-region><WaveformIcon size={16} aria-hidden />{t("appName")}</div>
      <button type="button" className="titlebar-settings btn btn-ghost" onClick={onSettings}>
        <GearIcon size={16} />{t("chrome.settings")}
      </button>
      <div className="titlebar-actions">
        {inLibrary ? (
          <>
            <button type="button" className="titlebar-library-actions btn-icon" ref={actionRef}
              aria-label={t("chrome.libraryActions")} title={t("chrome.libraryActions")}
              aria-haspopup="menu" aria-expanded={actions != null}
              onClick={(event) => {
                const bounds = event.currentTarget.getBoundingClientRect();
                setActions(actions ? null : { x: bounds.right - 220, y: bounds.bottom });
              }}>
              <DotsThreeIcon size={18} />
            </button>
            <button type="button" className={`titlebar-view btn btn-ghost${fullSize ? " on" : ""}`}
              disabled={resizing} onClick={() => { void switchSize(); }}>
              {fullSize ? <ArrowsOutIcon size={15} /> : <ArrowsInIcon size={15} />}{viewLabel}
            </button>
            <button type="button" className="btn-icon titlebar-inspector" title={inspectorLabel}
              aria-label={inspectorLabel} aria-pressed={inspectorOpen} onClick={onToggleInspector}>
              <SidebarSimpleIcon size={18} weight={inspectorOpen ? "fill" : "regular"} />
            </button>
          </>
        ) : null}
        {windowsChrome ? <WindowCaptionButtons /> : null}
      </div>
      {actions ? (
        <Menu {...actions} label={t("chrome.libraryActions")}
          entries={[
            { kind: "item", id: "add", label: tl("sidebar.addRoot"), icon: <FolderPlusIcon size={15} /> },
            { kind: "item", id: "tags", label: tl("sidebar.manageTags"), icon: <TagIcon size={15} /> },
          ]}
          onClose={() => {
            setActions(null);
            actionRef.current?.focus();
          }}
          onSelect={(id) => {
            if (id === "add") onAddFolder();
            else onTags();
          }}
        />
      ) : null}
    </header>
  );
}
