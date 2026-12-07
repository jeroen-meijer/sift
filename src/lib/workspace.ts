import { EMPTY_OMNI, type OmniState } from "./omni";
import { WINDOW_LIMITS } from "./workspaceWindowBounds";

export interface WindowBounds {
  width: number;
  height: number;
  x: number;
  y: number;
  maximized: boolean;
}

export interface WindowWorkspace {
  compact: boolean;
  full?: WindowBounds;
  small?: WindowBounds;
}

interface LibraryWorkspace {
  search: OmniState;
  favoritesOnly: boolean;
  previewHeight: number | null;
  inspectorOpen: boolean;
}

function read(key: string): Record<string, unknown> {
  try {
    const stored: unknown = JSON.parse(window.localStorage.getItem(key) ?? "{}");
    if (stored && typeof stored === "object" && !Array.isArray(stored)) return stored as Record<string, unknown>;
  } catch {
    // A profile can have unavailable or malformed local storage.
  }
  return {};
}

function write(key: string, value: object) {
  try { window.localStorage.setItem(key, JSON.stringify(value)); } catch {
    // A storage error must not interrupt window or library interactions.
  }
}

const isNumber = (value: unknown): value is number => typeof value === "number" && Number.isFinite(value);
const paths = (value: unknown): string[] => Array.isArray(value) ? value.filter((item): item is string => typeof item === "string") : [];

export function readLibraryWorkspace(): LibraryWorkspace {
  const saved = read("sift.workspace.library");
  const search = saved.search && typeof saved.search === "object" ? saved.search as Partial<OmniState> : EMPTY_OMNI;
  const key = search.key as { mode?: unknown; pitchClass?: unknown } | null | undefined;
  return {
    search: {
      text: typeof search.text === "string" ? search.text : "",
      folder: typeof search.folder === "string" ? search.folder : null,
      tagsInclude: paths(search.tagsInclude),
      tagsExclude: paths(search.tagsExclude),
      bpmMin: isNumber(search.bpmMin) ? search.bpmMin : null,
      bpmMax: isNumber(search.bpmMax) ? search.bpmMax : null,
      key: key && isNumber(key.pitchClass) && Number.isInteger(key.pitchClass) && key.pitchClass >= 0 && key.pitchClass <= 11 &&
        (key.mode === "maj" || key.mode === "min" || key.mode === "either") ? { mode: key.mode, pitchClass: key.pitchClass } : null,
      sampleType: search.sampleType === "loop" || search.sampleType === "one-shot" ? search.sampleType : "all",
    },
    favoritesOnly: saved.favoritesOnly === true,
    inspectorOpen: saved.inspectorOpen === true,
    previewHeight: isNumber(saved.previewHeight) && saved.previewHeight >= 136 ? saved.previewHeight : null,
  };
}

export function saveLibraryWorkspace(value: Partial<LibraryWorkspace>) {
  write("sift.workspace.library", { ...read("sift.workspace.library"), ...value });
}

function windowBounds(value: unknown): WindowBounds | undefined {
  if (!value || typeof value !== "object") return undefined;
  const { width, height, x, y, maximized } = value as Partial<WindowBounds>;
  if (!isNumber(width) || !isNumber(height) || !isNumber(x) || !isNumber(y) || width < WINDOW_LIMITS.compact.minWidth || height < WINDOW_LIMITS.compact.minHeight) return undefined;
  return { width, height, x, y, maximized: maximized === true };
}

export function readWindowWorkspace(): WindowWorkspace {
  const saved = read("sift.workspace.window");
  const full = windowBounds(saved.full);
  const small = windowBounds(saved.small);
  return { compact: saved.compact === true && small != null, ...(full && { full }), ...(small && { small }) };
}

export function saveWindowWorkspace(value: WindowWorkspace) {
  write("sift.workspace.window", value);
}
