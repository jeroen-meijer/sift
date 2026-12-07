import { useEffect, useRef } from "react";
import { paintWaveLane, syncCanvasSize } from "../lib/drawWaveform";
import { readSpectralBandsFrom } from "../lib/spectralColor";
import { buildThemePreviewLane } from "../lib/themeWavePreviewData";

const PREVIEW = buildThemePreviewLane();

/** Compact spectral strip for a theme picker card (same paint path as detail). */
export function ThemeWavePreview() {
  const canvasRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;

    const styles = getComputedStyle(canvas);
    const bands = readSpectralBandsFrom(styles);
    const ink = styles.getPropertyValue("--color-wave-ink").trim();
    const paint = () => {
      const dpr = window.devicePixelRatio || 1;
      const width = canvas.clientWidth || 160;
      const height = canvas.clientHeight || 28;
      const ctx = syncCanvasSize(canvas, width, height, dpr);
      if (!ctx) return;
      ctx.clearRect(0, 0, width, height);
      paintWaveLane(ctx, PREVIEW, {
        width,
        midY: height / 2,
        ampScale: height * 0.42,
        channelIndex: 0,
        colored: true,
        bands,
        ink,
        style: "gradient",
        maxColorStops: 48,
      });
    };

    paint();
    const observer = new ResizeObserver(paint);
    observer.observe(canvas);
    return () => {
      observer.disconnect();
    };
  }, []);

  return <canvas ref={canvasRef} className="theme-wave-preview" aria-hidden />;
}
