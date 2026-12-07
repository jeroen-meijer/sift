import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { EMPTY_OMNI } from "./omni";
import { readLibraryWorkspace, readWindowWorkspace, saveLibraryWorkspace, saveWindowWorkspace } from "./workspace";

beforeEach(() => {
  const entries = new Map<string, string>();
  vi.stubGlobal("localStorage", {
    getItem: (key: string) => entries.get(key) ?? null,
    setItem: (key: string, value: string) => { entries.set(key, value); },
  });
});
afterEach(() => { vi.unstubAllGlobals(); });

describe("workspace", () => {
  it("restores the search and keeps other fields when a control changes", () => {
    const search = { ...EMPTY_OMNI, folder: "/Samples/Drums", text: "break", bpmMin: 174 };
    saveLibraryWorkspace({ search, favoritesOnly: true });
    saveLibraryWorkspace({ previewHeight: 224 });
    saveLibraryWorkspace({ inspectorOpen: true });
    expect(readLibraryWorkspace()).toEqual({ search, favoritesOnly: true, previewHeight: 224, inspectorOpen: true });
  });

  it("keeps the normal and compact window sizes independently", () => {
    const full = { width: 1200, height: 800, x: -1240, y: 120, maximized: true };
    const small = { width: 510, height: 630, x: 200, y: 100, maximized: false };
    saveWindowWorkspace({ compact: true, full, small });
    expect(readWindowWorkspace()).toEqual({ compact: true, full, small });
  });

  it("falls back to the full window when the saved compact geometry is unusable", () => {
    window.localStorage.setItem("sift.workspace.window", '{"compact":true,"small":{"width":11,"height":700,"x":1,"y":1}}');
    window.localStorage.setItem("sift.workspace.library", '{"search":{"text":"loop","key":{"pitchClass":7,"mode":"invalid"}}}');
    expect(readWindowWorkspace()).toEqual({ compact: false });
    expect(readLibraryWorkspace().search).toEqual({ ...EMPTY_OMNI, text: "loop" });
  });
});
