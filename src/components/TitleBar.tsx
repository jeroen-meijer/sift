import {
  ArrowsInIcon,
  ArrowsOutIcon,
  CopySimpleIcon,
  DotsThreeIcon,
  FolderPlusIcon,
  SidebarSimpleIcon,
  GearIcon,
  MinusIcon,
  SquareIcon,
  TagIcon,
  XIcon,
} from "@phosphor-icons/react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { isWindowsPlatform } from "../lib/bindings";
import { Menu } from "../ui/Menu";
import { ChromeButton } from "../ui/ChromeButton";

interface Props {
  onSettings: () => void;
  onTags: () => void;
  onAddFolder: () => void;
  inLibrary: boolean;
  inspectorOpen: boolean;
  onToggleInspector: () => void;
  compact: boolean;
  resizing: boolean;
  onToggleCompact: () => Promise<void>;
}

function beginDrag(e: React.MouseEvent, canMaximize: boolean) {
  if (e.button !== 0) return;
  // Buttons and other controls keep normal clicks.
  if ((e.target as HTMLElement).closest("button, a, input, select, textarea")) return;
  e.preventDefault();
  const win = getCurrentWindow();
  if (e.detail === 2) {
    if (canMaximize) void win.toggleMaximize();
    return;
  }
  void win.startDragging();
}

function WindowCaptionButtons({ compact }: { compact: boolean }) {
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
        disabled={compact}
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

export function TitleBar({ onSettings, onTags, onAddFolder, inLibrary, inspectorOpen, onToggleInspector, compact, resizing, onToggleCompact }: Props) {
  const { t } = useTranslation("common");
  const { t: tl } = useTranslation("library");
  const windowsChrome = isWindowsPlatform();
  const [actions, setActions] = useState<{ x: number; y: number } | null>(null);
  const actionRef = useRef<HTMLButtonElement>(null);

  const viewLabel = t(compact ? "chrome.fullView" : "chrome.compactView");
  const inspectorLabel = t(inspectorOpen ? "chrome.hideDetails" : "chrome.showDetails");
  return (
    <header
      className={`titlebar${windowsChrome ? " titlebar--windows" : ""}${inLibrary ? " titlebar--library" : ""}`}
      data-tauri-drag-region
      onMouseDown={(event) => { beginDrag(event, !compact && !resizing); }}
    >
      {!windowsChrome ? <div className="titlebar-spacer" aria-hidden data-tauri-drag-region /> : null}
      <div className="titlebar-title" data-tauri-drag-region>{t("appName")}</div>
      <ChromeButton layout="label" className="titlebar-settings" onClick={onSettings}>
        <GearIcon size={16} />{t("chrome.settings")}
      </ChromeButton>
      <div className="titlebar-actions">
        {inLibrary ? (
          <>
            <ChromeButton className="titlebar-library-actions" ref={actionRef}
              aria-label={t("chrome.libraryActions")} title={t("chrome.libraryActions")}
              aria-haspopup="menu" aria-expanded={actions != null}
              onClick={(event) => {
                const bounds = event.currentTarget.getBoundingClientRect();
                setActions(actions ? null : { x: bounds.right - 220, y: bounds.bottom });
              }}>
              <DotsThreeIcon size={18} />
            </ChromeButton>
            <ChromeButton layout="label"
              disabled={resizing} onClick={() => { void onToggleCompact(); }}>
              {compact ? <ArrowsOutIcon size={15} /> : <ArrowsInIcon size={15} />}{viewLabel}
            </ChromeButton>
            <ChromeButton className="titlebar-inspector" title={inspectorLabel}
              aria-label={inspectorLabel} aria-pressed={inspectorOpen} onClick={onToggleInspector}>
              <SidebarSimpleIcon size={18} weight={inspectorOpen ? "fill" : "regular"} />
            </ChromeButton>
          </>
        ) : null}
        {windowsChrome ? <WindowCaptionButtons compact={compact || resizing} /> : null}
      </div>
      {actions ? (
        <Menu {...actions} label={t("chrome.libraryActions")}
          entries={[
            { kind: "item", id: "add", label: tl("sidebar.addRoot"), icon: <FolderPlusIcon size={15} /> },
            { kind: "item", id: "tags", label: tl("sidebar.manageTags"), icon: <TagIcon size={15} /> },
            { kind: "item", id: "settings", label: t("chrome.settings"), icon: <GearIcon size={15} /> },
          ]}
          onClose={() => {
            setActions(null);
            actionRef.current?.focus();
          }}
          onSelect={(id) => {
            if (id === "add") onAddFolder();
            else if (id === "tags") onTags();
            else onSettings();
          }}
        />
      ) : null}
    </header>
  );
}
