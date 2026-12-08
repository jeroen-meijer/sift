export const THEMES = ["cobalt", "cobalt-oled", "nocturne", "ink", "graphite", "snow"] as const;
export type ThemeId = (typeof THEMES)[number];

export const DEFAULT_THEME: ThemeId = "cobalt";

/** Older installs stored `dark-default` (Nocturne). Unknown ids get the default. */
export function normalizeThemeId(raw: string | null | undefined): ThemeId {
  if (raw === "dark-default" || raw === "nocturne") return "nocturne";
  if (raw != null && (THEMES as readonly string[]).includes(raw)) {
    return raw as ThemeId;
  }
  return DEFAULT_THEME;
}

let lerpArmed = false;

/**
 * Apply a theme. The first call snaps (startup); later calls lerp via
 * registered `@property` color tokens on `html.theme-lerp`.
 */
export function applyTheme(theme: string = DEFAULT_THEME) {
  const id = normalizeThemeId(theme);
  const root = document.documentElement;
  if (lerpArmed && root.dataset.theme !== id) {
    root.classList.add("theme-lerp");
  } else {
    root.classList.remove("theme-lerp");
  }
  root.dataset.theme = id;
  if (!lerpArmed) {
    requestAnimationFrame(() => {
      lerpArmed = true;
    });
  }
}
