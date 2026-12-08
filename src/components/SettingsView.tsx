import {
  CheckIcon,
  FoldersIcon,
  InfoIcon,
  KeyboardIcon,
  PaintBucketIcon,
  PlayCircleIcon,
  PlusIcon,
  PulseIcon,
  XIcon,
} from "@phosphor-icons/react";
import { getVersion } from "@tauri-apps/api/app";
import { useCallback, useEffect, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { keys, SHORTCUT_ROWS, matchesBinding, primaryModSymbol } from "../lib/bindings";
import { formatBytes, formatCount } from "../lib/format";
import { hotkeyId, hotkeyLabel } from "../lib/hotkey";
import {
  ipc,
  type AppSettings,
  type DbStats,
  type NewFileMode,
  type OutputDevice,
  type SpliceCatalogStatus,
  type WaveformView as WaveformMode,
} from "../lib/ipc";
import type { AppUpdate } from "../lib/useAppUpdate";
import { UpdateActions, UpdateReleaseNotes } from "./dialogs/UpdateAvailableDialog";
import {
  THEMES,
  DEFAULT_THEME,
  normalizeThemeId,
} from "../theme";
import { Dialog, DialogDismissButton } from "../ui/Dialog";
import { PillSelect } from "../ui/PillSelect";
import { Segmented } from "../ui/Segmented";
import { ShortcutHint } from "../ui/ShortcutHint";
import { Switch } from "../ui/Switch";
import { BpmRangePicker } from "./BpmRangePicker";
import { ReanalyzeLibraryDialog } from "./dialogs/ReanalyzeLibraryDialog";
import { ThemeWavePreview } from "./ThemeWavePreview";

type SectionId = "appearance" | "playback" | "library" | "analysis" | "shortcuts" | "about";



function Row({
  title,
  hint,
  children,
}: {
  title: string;
  hint?: string;
  children: ReactNode;
}) {
  return (
    <div className="settings-row">
      <div className="settings-row-text">
        <div className="settings-row-title">{title}</div>
        {hint ? <div className="settings-row-hint">{hint}</div> : null}
      </div>
      {children}
    </div>
  );
}

interface Props {
  settings: AppSettings;
  onChange: <K extends keyof AppSettings>(key: K, value: AppSettings[K]) => void;
  outputDevices: OutputDevice[];
  updater: AppUpdate;
  onAnalysisRangeChange: (min: number, max: number) => void;
  stats: DbStats;
  onClose: () => void;
  onClearCache: () => void;
  onChangeCacheDir: () => void;
  onPurgeMissing: () => void;
}

export function SettingsView({
  settings,
  onChange,
  outputDevices,
  updater,
  onAnalysisRangeChange,
  stats,
  onClose,
  onClearCache,
  onChangeCacheDir,
  onPurgeMissing,
}: Props) {
  const { t } = useTranslation("settings");
  const { t: tc } = useTranslation("common");
  const [active, setActive] = useState<SectionId>("appearance");
  const [recording, setRecording] = useState(false);
  const [newPattern, setNewPattern] = useState("");
  const [spliceStatus, setSpliceStatus] = useState<SpliceCatalogStatus | null>(null);
  const [confirmReanalyze, setConfirmReanalyze] = useState(false);
  const [refreshingMeta, setRefreshingMeta] = useState(false);
  const [appVersion, setAppVersion] = useState<string | null>(null);
  const currentTheme = normalizeThemeId(settings.theme);

  const loadSpliceStatus = useCallback(() => {
    void ipc
      .spliceCatalogStatus()
      .then(setSpliceStatus)
      .catch((err: unknown) => {
        console.error(err);
        setSpliceStatus({
          path: null,
          row_count: null,
          ok: false,
          error: err instanceof Error ? err.message : String(err),
          splice_folder: null,
        });
      });
  }, []);

  useEffect(() => {
    loadSpliceStatus();
  }, [loadSpliceStatus, settings.splice_enabled]);

  useEffect(() => {
    void getVersion()
      .then(setAppVersion)
      .catch((err: unknown) => {
        console.error(err);
        setAppVersion(null);
      });
  }, []);

  useEffect(() => {
    if (!recording) return;
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      const id = hotkeyId(e);
      if (!id) return;
      onChange("hold_hover_hotkey", id);
      setRecording(false);
    };
    window.addEventListener("keydown", onKey, true);
    return () => {
      window.removeEventListener("keydown", onKey, true);
    };
  }, [recording, onChange]);

  /*
   * Highlight the last section whose top crossed near the top of the pane.
   * At the bottom of the scroll, always highlight the last section: Shortcuts
   * is shorter than the pane, so Analysis would otherwise stay selected while
   * Shortcuts is on screen.
   */
  const nav: { id: SectionId; label: string; icon: ReactNode }[] = [
    { id: "appearance", label: t("nav.appearance"), icon: <PaintBucketIcon size={15} /> },
    { id: "playback", label: t("nav.playback"), icon: <PlayCircleIcon size={15} weight="fill" /> },
    { id: "library", label: t("nav.library"), icon: <FoldersIcon size={15} /> },
    { id: "analysis", label: t("nav.analysis"), icon: <PulseIcon size={15} /> },
    { id: "shortcuts", label: t("nav.shortcuts"), icon: <KeyboardIcon size={15} /> },
    { id: "about", label: t("nav.about"), icon: <InfoIcon size={15} /> },
  ];

  const addPattern = () => {
    const pattern = newPattern.trim();
    if (!pattern || settings.ignore_list.includes(pattern)) return;
    onChange("ignore_list", [...settings.ignore_list, pattern]);
    setNewPattern("");
  };

  return (
    <Dialog width={790} onClose={onClose} label={t("title")} bare className="settings-dialog">
      <div className="settings-modal">
        <header className="settings-heading">
          <h1>{t("title")}</h1>
          <DialogDismissButton className="btn-icon" aria-label={tc("action.close")}><XIcon size={17} /></DialogDismissButton>
        </header>
        <nav className="settings-nav" aria-label={t("nav.label")}>
          {nav.map((item) => (
            <button
              key={item.id}
              type="button"
              aria-current={active === item.id ? "page" : undefined}
              className={`settings-nav-item${active === item.id ? " on" : ""}`}
              onClick={() => {
                setActive(item.id);
              }}
            >
              {item.icon}
              {item.label}
            </button>
          ))}
        </nav>

        <div className="full-view-main">
          <div className="settings-body" key={active}>
            <div className="settings-sections">
              {active === "appearance" ? (
              <section id="settings-appearance">
                <h2>{t("nav.appearance")}</h2>
                <div className="theme-grid" role="listbox" aria-label={t("appearance.themes.label")}>
                  {THEMES.map((id) => {
                    const selected = currentTheme === id;
                    return (
                      <button
                        key={id}
                        type="button"
                        role="option"
                        aria-selected={selected}
                        className={`theme-card${selected ? " on" : ""}`}
                        onClick={() => {
                          onChange("theme", id);
                        }}
                      >
                        <div className="theme-card-preview" data-theme={id}>
                          <div className="theme-card-lines" aria-hidden><i /><i /><i /></div>
                          <ThemeWavePreview />
                        </div>
                        <span className="theme-card-name">
                          {t(`appearance.themes.${id}.name`)}
                          {id === DEFAULT_THEME ? <small>{t("appearance.themes.default")}</small> : null}
                        </span>
                        {selected ? <CheckIcon size={15} aria-hidden /> : null}
                      </button>
                    );
                  })}
                </div>
              </section>
              ) : null}

              {active === "playback" ? (
              <section id="settings-playback">
                <h2>{t("nav.playback")}</h2>

                <Row title={t("playback.playOnSelect.label")} hint={t("playback.playOnSelect.hint")}>
                  <Switch
                    label={t("playback.playOnSelect.label")}
                    checked={settings.play_on_select}
                    onChange={(v) => {
                      onChange("play_on_select", v);
                    }}
                  />
                </Row>
                <Row title={t("playback.loopPreview.label")} hint={t("playback.loopPreview.hint")}>
                  <Switch
                    label={t("playback.loopPreview.label")}
                    checked={settings.loop_preview}
                    onChange={(v) => {
                      onChange("loop_preview", v);
                    }}
                  />
                </Row>
                <Row title={t("playback.waveformView.label")} hint={t("playback.waveformView.hint")}>
                  <Segmented<WaveformMode>
                    label={t("playback.waveformView.label")}
                    value={settings.waveform_view}
                    options={[
                      { value: "stereo", label: t("playback.waveformView.stereo") },
                      { value: "mono", label: t("playback.waveformView.mono") },
                    ]}
                    onChange={(v) => {
                      onChange("waveform_view", v);
                    }}
                  />
                </Row>
                <Row title={t("playback.coloredWaveforms.label")} hint={t("playback.coloredWaveforms.hint")}>
                  <Segmented<"on" | "off">
                    label={t("playback.coloredWaveforms.label")}
                    value={settings.colored_waveforms ? "on" : "off"}
                    options={[
                      { value: "on", label: t("playback.coloredWaveforms.on") },
                      { value: "off", label: t("playback.coloredWaveforms.off") },
                    ]}
                    onChange={(v) => {
                      onChange("colored_waveforms", v === "on");
                    }}
                  />
                </Row>
                <Row title={t("playback.outputDevice.label")} hint={t("playback.outputDevice.hint")}>
                  <PillSelect
                    label={t("playback.outputDevice.label")}
                    variant="input"
                    width={248}
                    value={settings.output_device}
                    options={outputDevices.map((d) => ({ value: d.id, label: d.name }))}
                    onChange={(v) => {
                      onChange("output_device", v);
                    }}
                  />
                </Row>
              </section>
              ) : null}

              {active === "library" ? (
              <section id="settings-library">
                <h2>{t("nav.library")}</h2>

                <Row title={t("library.newFiles.label")} hint={t("library.newFiles.hint")}>
                  <Segmented<NewFileMode>
                    label={t("library.newFiles.label")}
                    value={settings.new_file_mode}
                    options={[
                      { value: "auto", label: t("library.newFiles.autoIndex") },
                      { value: "ask", label: t("library.newFiles.askFirst") },
                    ]}
                    onChange={(v) => {
                      onChange("new_file_mode", v);
                    }}
                  />
                </Row>
                <Row title={t("library.notifyAutoIndex.label")}>
                  <Switch
                    label={t("library.notifyAutoIndex.label")}
                    checked={settings.notify_auto_index}
                    onChange={(v) => {
                      onChange("notify_auto_index", v);
                    }}
                  />
                </Row>

                <div className="settings-stack">
                  <div className="settings-row-title">{t("library.ignoreList.label")}</div>
                  <div className="settings-row-hint">{t("library.ignoreList.hint")}</div>
                  <div className="ignore-box">
                    {settings.ignore_list.map((pattern) => (
                      <div key={pattern} className="ignore-row mono">
                        {pattern}
                        <button
                          type="button"
                          aria-label={t("library.ignoreList.removePattern")}
                          onClick={() => {
                            onChange(
                              "ignore_list",
                              settings.ignore_list.filter((p) => p !== pattern),
                            );
                          }}
                        >
                          <XIcon size={11} />
                        </button>
                      </div>
                    ))}
                    <div className="ignore-add">
                      <PlusIcon size={11} />
                      <input
                        value={newPattern}
                        placeholder={t("library.ignoreList.patternPlaceholder")}
                        aria-label={t("library.ignoreList.addPattern")}
                        onChange={(e) => {
                          setNewPattern(e.target.value);
                        }}
                        onKeyDown={(e) => {
                          if (matchesBinding(e, keys.confirm)) addPattern();
                        }}
                        onBlur={addPattern}
                      />
                    </div>
                  </div>
                </div>

                <div className="settings-stack">
                  <div className="settings-row-title">{t("library.onlineOnly.label")}</div>
                  <div className="settings-row-hint">{t("library.onlineOnly.hint")}</div>
                </div>

                <Row
                  title={t("library.missingSamples.label")}
                  hint={t("library.missingSamples.hint", { count: stats.missing })}
                >
                  <button
                    type="button"
                    className="btn btn-secondary btn-sm"
                    disabled={stats.missing === 0}
                    onClick={onPurgeMissing}
                  >
                    {t("library.missingSamples.purge")}
                  </button>
                </Row>
              </section>
              ) : null}

              {active === "analysis" ? (
              <section id="settings-analysis">
                <h2>{t("nav.analysis")}</h2>

                <div className="settings-stack">
                  <div className="settings-row-title">{t("analysis.bpmRange.label")}</div>
                  <div className="settings-row-hint">{t("analysis.bpmRange.hint")}</div>
                  <BpmRangePicker
                    min={settings.bpm_range_min}
                    max={settings.bpm_range_max}
                    showDefaultNote
                    onChange={onAnalysisRangeChange}
                  />
                </div>

                <Row title={t("analysis.splice.label")} hint={t("analysis.splice.hint")}>
                  <Switch
                    label={t("analysis.splice.label")}
                    checked={settings.splice_enabled}
                    onChange={(v) => {
                      onChange("splice_enabled", v);
                    }}
                  />
                </Row>
                <div className="settings-stack settings-status-line">
                  <div className="settings-row-hint mono">
                    {spliceStatus == null
                      ? t("analysis.splice.status.loading")
                      : spliceStatus.ok
                        ? t("analysis.splice.status.ok", {
                            path: spliceStatus.path ?? "",
                            count: formatCount(spliceStatus.row_count ?? 0),
                          })
                        : spliceStatus.error
                          ? t("analysis.splice.status.error", { error: spliceStatus.error })
                          : t("analysis.splice.status.missing")}
                  </div>
                </div>

                <Row title={t("analysis.refreshMetadata.label")} hint={t("analysis.refreshMetadata.hint")}>
                  <button
                    type="button"
                    className="btn btn-secondary btn-sm"
                    disabled={!settings.splice_enabled || refreshingMeta}
                    onClick={() => {
                      setRefreshingMeta(true);
                      void ipc
                        .refreshMetadata()
                        .then(() => {
                          loadSpliceStatus();
                        })
                        .catch(console.error)
                        .finally(() => {
                          setRefreshingMeta(false);
                        });
                    }}
                  >
                    {t("analysis.refreshMetadata.label")}
                  </button>
                </Row>

                <Row title={t("analysis.reanalyze.label")} hint={t("analysis.reanalyze.hint")}>
                  <button
                    type="button"
                    className="btn btn-danger btn-sm"
                    onClick={() => {
                      setConfirmReanalyze(true);
                    }}
                  >
                    {t("analysis.reanalyze.label")}
                  </button>
                </Row>

                <Row title={t("analysis.jitCache.label")} hint={`${stats.clips_dir} (${formatBytes(stats.clips_bytes)})`}>
                  <div className="settings-button-pair">
                    <button type="button" className="btn btn-secondary btn-sm" onClick={onChangeCacheDir}>
                      {t("analysis.jitCache.change")}
                    </button>
                    <button type="button" className="btn btn-secondary btn-sm" onClick={onClearCache}>
                      {t("analysis.jitCache.clear")}
                    </button>
                  </div>
                </Row>
              </section>
              ) : null}

              {active === "shortcuts" ? (
              <section id="settings-shortcuts">
                <h2>{t("nav.shortcuts")}</h2>

                <Row title={t("shortcuts.holdHover.label")} hint={t("shortcuts.holdHover.hint")}>
                  <div className="settings-button-pair">
                    {recording ? <span>{t("shortcuts.holdHover.recording")}</span> :
                      settings.hold_hover_hotkey ? <ShortcutHint variant="caps" hint={hotkeyLabel(settings.hold_hover_hotkey) ?? ""} /> :
                        <span className="shortcut-unbound">{t("shortcuts.holdHover.unbound")}</span>}
                    <button
                      type="button"
                      className="btn btn-secondary btn-sm"
                      onClick={() => {
                        setRecording(true);
                      }}
                    >
                      {t("shortcuts.holdHover.record")}
                    </button>
                    {settings.hold_hover_hotkey ? (
                      <button
                        type="button"
                        className="btn btn-secondary btn-sm"
                        onClick={() => {
                          onChange("hold_hover_hotkey", null);
                        }}
                      >
                        {t("shortcuts.holdHover.clear")}
                      </button>
                    ) : null}
                  </div>
                </Row>

                <div className="shortcut-panel">
                  <h3>{t("shortcuts.browsing")}</h3>
                  <dl className="shortcut-grid">
                    {SHORTCUT_ROWS.filter((row) => row.binding === "play" || row.binding === "pause" || row.binding === "selectUp").map((row) => (
                      <div key={row.binding} className="shortcut-item">
                        <dt>{t(row.descriptionKey)}</dt>
                        <dd><ShortcutHint variant="caps" hint={row.binding === "selectUp" ? [keys.selectUp.hint, keys.selectDown.hint] : keys[row.binding].hint} /></dd>
                      </div>
                    ))}
                    <div className="shortcut-item"><dt>{t("shortcuts.key.extend")}</dt><dd><ShortcutHint variant="caps" hint={keys.freeTime.hint} gesture="click" /></dd></div>
                    <div className="shortcut-item"><dt>{t("shortcuts.key.toggle")}</dt><dd><ShortcutHint variant="caps" hint={primaryModSymbol()} gesture="click" /></dd></div>
                  </dl>
                </div>
                <div className="shortcut-panel">
                  <h3>{t("shortcuts.commands")}</h3>
                  <dl className="shortcut-grid">
                    <div className="shortcut-item"><dt>{t("shortcuts.key.freeTime")}</dt><dd><ShortcutHint variant="caps" hint={keys.freeTime.hint} gesture="drag" /></dd></div>
                    <div className="shortcut-item"><dt>{t("shortcuts.key.zeroFree")}</dt><dd><ShortcutHint variant="caps" hint={`${keys.freeTime.hint}${keys.zeroCrossing.hint}`} /></dd></div>
                    {SHORTCUT_ROWS.filter((row) => row.binding !== "play" && row.binding !== "pause" && row.binding !== "selectUp").map((row) => (
                      <div key={row.binding} className="shortcut-item">
                        <dt>{t(row.descriptionKey)}</dt>
                        <dd><ShortcutHint variant="caps" hint={keys[row.binding].hint} /></dd>
                      </div>
                    ))}
                    <div className="shortcut-item"><dt>{t("shortcuts.key.redo")}</dt><dd><ShortcutHint variant="caps" hint={keys.redo.hint} /></dd></div>
                  </dl>
                </div>
              </section>
              ) : null}

              {active === "about" ? (
              <section id="settings-about">
                <h2>{t("nav.about")}</h2>

                <Row title={t("about.version.label")} hint={t("about.version.hint")}>
                  <span className="mono settings-about-version">
                    {appVersion ?? "…"}
                  </span>
                </Row>
                <UpdateActions updater={updater} />
                {"release" in updater.state ? <UpdateReleaseNotes release={updater.state.release} /> : null}
              </section>
              ) : null}
            </div>
          </div>
        </div>
      </div>

      {confirmReanalyze ? (
        <ReanalyzeLibraryDialog
          onCancel={() => {
            setConfirmReanalyze(false);
          }}
          onConfirm={() => {
            void ipc.reanalyzeEntireLibrary().catch(console.error);
          }}
        />
      ) : null}
    </Dialog>
  );
}
