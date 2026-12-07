import {
  ArrowCounterClockwiseIcon,
  ArrowsClockwiseIcon,
  PlugChargingIcon,
  DotsThreeIcon,
  StarIcon,
} from "@phosphor-icons/react";
import { memo, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Trans, useTranslation } from "react-i18next";
import { type OutputDevice, type SampleRow, type SnapMode } from "../lib/ipc";
import type { PeakData, WaveformView as WaveformMode } from "../lib/ipc";
import { Popover } from "../ui/Popover";
import { splitFilename } from "../lib/format";
import { readLibraryWorkspace, saveLibraryWorkspace } from "../lib/workspace";
import { TransportBar } from "./TransportBar";
import { WaveformView, type Selection } from "./WaveformView";
import { useRenderTiming } from "../lib/profile";

interface Props {
  sample: SampleRow | null;
  peaks: PeakData | null;
  autoPreview: boolean;
  onAutoPreviewChange: () => void;
  onRestart: () => void;
  snap: SnapMode;
  waveformMode: WaveformMode;
  coloredWaveforms: boolean;
  /** Playhead is on this sample (playing or paused mid-file). */
  playheadActive: boolean;
  playing: boolean;
  selection: Selection | null;
  loopPreview: boolean;
  gainDb: number;
  /** A clip file for the current selection has been written and can be dragged. */
  clipReady: boolean;
  onToggleFavorite: () => void;
  onSeek: (secs: number) => void;
  onSelect: (selection: Selection | null, freeTime?: boolean, commit?: boolean) => void;
  onSelectionCommit: () => void;
  onSaveClip: () => Promise<void>;
  outputDevices: OutputDevice[];
  outputDevice: string;
  onOutputChange: (id: string) => void;
  snapPointer: (secs: number) => number;
  onDragClip: () => void;
  onPlayPause: () => void;
  onSnapChange: (snap: SnapMode) => void;
  onLoopChange: (on: boolean) => void;
  onGainChange: (db: number) => void;
  onRecheckPath: () => void;
  onLocate: () => void;
  onRemoveMissing: () => void;
  /** Right-click the filename: same sample menu as the table. */
  onOpenMenu: (x: number, y: number) => void;
}

/** Truncated filename; when clipped, hover shows the full name in a dark chip. */
function DetailName({
  name,
  onContextMenu,
}: {
  name: string;
  onContextMenu: (e: React.MouseEvent) => void;
}) {
  const clipRef = useRef<HTMLSpanElement>(null);
  const [truncated, setTruncated] = useState(false);

  useLayoutEffect(() => {
    const el = clipRef.current;
    if (!el) return;
    const measure = () => {
      setTruncated(el.scrollWidth > el.clientWidth + 1);
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => {
      ro.disconnect();
    };
  }, [name]);

  const { base, ext } = splitFilename(name);
  return (
    <span
      className={`detail-name${truncated ? " is-truncated" : ""}`}
      onContextMenu={(e) => {
        e.preventDefault();
        e.stopPropagation();
        onContextMenu(e);
      }}
    >
      <span className="detail-name-clip" ref={clipRef}>
        {base}<span className="name-ext">{ext}</span>
      </span>
      {truncated ? (
        <span className="detail-name-flyout" role="tooltip">
          {name}
        </span>
      ) : null}
    </span>
  );
}

export const DetailPane = memo(function DetailPane({
  sample,
  peaks,
  autoPreview,
  onAutoPreviewChange,
  onRestart,
  snap,
  waveformMode,
  coloredWaveforms,
  playheadActive,
  playing,
  selection,
  loopPreview,
  gainDb,
  clipReady,
  onToggleFavorite,
  onSeek,
  onSelect,
  onSelectionCommit,
  onSaveClip,
  outputDevices,
  outputDevice,
  onOutputChange,
  snapPointer,
  onDragClip,
  onPlayPause,
  onSnapChange,
  onLoopChange,
  onGainChange,
  onRecheckPath,
  onLocate,
  onRemoveMissing,
  onOpenMenu,
}: Props) {
  const { t } = useTranslation("library");
  const [height, setHeight] = useState(() => readLibraryWorkspace().previewHeight);
  const [selectionOpen, setSelectionOpen] = useState(false);
  const resize = useRef<{ y: number; height: number } | null>(null);
  const pane = useRef<HTMLDivElement>(null);
  const setPreviewHeight = (next: number) => {
    const height = Math.min(window.innerHeight - 190, Math.max(136, next));
    setHeight(height);
    saveLibraryWorkspace({ previewHeight: height });
  };
  useRenderTiming("DetailPane");
  const durationSecs = useMemo(() => {
    const fromSample = (sample?.duration_ms ?? 0) / 1000;
    const fromPeaks = (peaks?.duration_ms ?? 0) / 1000;
    return fromSample > 0 ? fromSample : fromPeaks;
  }, [sample?.duration_ms, peaks?.duration_ms]);

  const canPlay = sample != null && !sample.missing && sample.availability === "local";

  if (!sample) {
    return (
      <div className="detail-pane">
        <div className="detail-placeholder">{t("detail.selectSample")}</div>
      </div>
    );
  }

  const volume = sample.path.split("/").slice(0, 3).join("/");

  return (
    <div ref={pane} className="detail-pane" style={height == null ? undefined : { height }}>
      <div className="preview-splitter" role="separator" aria-label={t("detail.resizeWave")}
        tabIndex={0} aria-orientation="horizontal"
        onKeyDown={(event) => {
          if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
          event.preventDefault();
          setPreviewHeight((pane.current?.offsetHeight ?? 184) + (event.key === "ArrowUp" ? 12 : -12));
        }}
        onPointerDown={(event) => {
          resize.current = { y: event.clientY, height: pane.current?.offsetHeight ?? 184 };
          event.currentTarget.setPointerCapture(event.pointerId);
        }}
        onPointerMove={(event) => {
          if (resize.current) setPreviewHeight(resize.current.height + resize.current.y - event.clientY);
        }}
        onLostPointerCapture={() => { resize.current = null; }}
      />
      <div className="detail-header">
        <div className="detail-identity">
          <DetailName name={sample.filename} onContextMenu={(event) => { onOpenMenu(event.clientX, event.clientY); }} />
        </div>
        <button type="button" className="btn-icon" aria-label={t("detail.sampleActions")} aria-haspopup="menu" onClick={(event) => {
          const rect = event.currentTarget.getBoundingClientRect();
          onOpenMenu(rect.left, rect.top);
        }}><DotsThreeIcon size={18} /></button>
        <button type="button" className={`btn-icon detail-fav${sample.favorite ? " on" : ""}`}
          aria-label={t("inspector.favorite")} aria-pressed={sample.favorite} onClick={onToggleFavorite}>
          <StarIcon size={16} weight={sample.favorite ? "fill" : "regular"} />
        </button>
        {selection ? (
          <div className="detail-selection">
            <button type="button" className="btn btn-secondary btn-sm" aria-expanded={selectionOpen}
              onClick={() => { setSelectionOpen((value) => !value); }}>
              {t("detail.selection")} <span>{(selection.end - selection.start).toFixed(3)} s</span>
            </button>
            {selectionOpen ? (
              <Popover label={t("detail.selection")} onClose={() => { setSelectionOpen(false); }}>
                <form className="selection-fields" key={`${String(selection.start)}:${String(selection.end)}`}
                  onSubmit={(event) => {
                    event.preventDefault();
                    const values = new FormData(event.currentTarget);
                    const start = Number(values.get("start"));
                    const end = Number(values.get("end"));
                    if (start >= 0 && end > start && end <= durationSecs) {
                      onSelect({ start, end }, true, true);
                      setSelectionOpen(false);
                    }
                  }}>
                  <label>{t("detail.selectionStart")}<input className="input" autoFocus name="start" type="number" step="any" min={0} max={durationSecs} defaultValue={selection.start.toFixed(3)} required /></label>
                  <label>{t("detail.selectionEnd")}<input className="input" name="end" type="number" step="any" min={0} max={durationSecs} defaultValue={selection.end.toFixed(3)} required /></label>
                  <div className="selection-actions">
                    <button className="btn btn-secondary btn-sm" type="button" onClick={() => { onSelect(null); setSelectionOpen(false); }}>{t("detail.clearSelection")}</button>
                    <button className="btn btn-secondary btn-sm" type="button" onClick={() => { void onSaveClip(); }}>{t("detail.saveClip")}</button>
                    <button className="btn btn-primary btn-sm" type="submit">{t("detail.applySelection")}</button>
                  </div>
                </form>
              </Popover>
            ) : null}
          </div>
        ) : null}
      </div>

      {sample.missing ? (
        <div className="detail-missing">
          <PlugChargingIcon size={26} />
          <div>
            <div className="detail-missing-title">{t("detail.missing.title")}</div>
            <p className="detail-missing-body">
              <Trans
                t={t}
                i18nKey="detail.missing.body"
                values={{ volume }}
                components={[<span className="mono detail-missing-volume" key="volume" />]}
              />
            </p>
            <div className="detail-missing-actions">
              <button type="button" className="btn btn-secondary btn-sm" onClick={onLocate}>
                <ArrowsClockwiseIcon size={13} />
                {t("detail.locate")}
              </button>
              <button type="button" className="btn btn-secondary btn-sm" onClick={onRecheckPath}>
                <ArrowCounterClockwiseIcon size={13} />
                {t("detail.recheckPath")}
              </button>
              <button type="button" className="btn btn-ghost btn-sm" onClick={onRemoveMissing}>
                {t("detail.removeFromLibrary")}
              </button>
            </div>
          </div>
        </div>
      ) : (
        <>
          <div className="detail-wave">
            <WaveformView
              peaks={peaks}
              bpm={sample.bpm}
              snap={snap}
              mode={waveformMode}
              colored={coloredWaveforms}
              playheadActive={playheadActive}
              selection={selection}
              clipReady={clipReady}
              snapPointer={snapPointer}
              onSeek={onSeek}
              onSelect={onSelect}
              onSelectionCommit={onSelectionCommit}
              onDragClip={onDragClip}
            />
          </div>
          <TransportBar
            durationSecs={durationSecs}
            outputDevices={outputDevices}
            outputDevice={outputDevice}
            onOutputChange={onOutputChange}
            autoPreview={autoPreview}
            onAutoPreviewChange={onAutoPreviewChange}
            onRestart={onRestart}
            playing={playing}
            canPlay={canPlay}
            playheadActive={playheadActive}
            onPlayPause={onPlayPause}
            snap={snap}
            onSnapChange={onSnapChange}
            loopPreview={loopPreview}
            onLoopChange={onLoopChange}
            gainDb={gainDb}
            onGainChange={onGainChange}
          />
        </>
      )}
    </div>
  );
});
