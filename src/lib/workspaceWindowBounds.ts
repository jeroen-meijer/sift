export const WINDOW_LIMITS = {
  full: { minWidth: 900, minHeight: 620, maxWidth: 2560, maxHeight: 1600 },
  compact: { minWidth: 440, minHeight: 420, maxWidth: 550, maxHeight: 1050 },
};

interface Size { width: number; height: number }

export function fitWindowBounds(size: Size, compact: boolean, available?: Size) {
  const limits = WINDOW_LIMITS[compact ? "compact" : "full"];
  const maxWidth = Math.min(limits.maxWidth, available?.width ?? limits.maxWidth);
  const maxHeight = Math.min(limits.maxHeight, available?.height ?? limits.maxHeight);
  const minWidth = Math.min(limits.minWidth, maxWidth);
  const minHeight = Math.min(limits.minHeight, maxHeight);
  return {
    width: Math.min(maxWidth, Math.max(minWidth, size.width)),
    height: Math.min(maxHeight, Math.max(minHeight, size.height)),
    limits: { minWidth, minHeight, maxWidth, maxHeight },
  };
}
