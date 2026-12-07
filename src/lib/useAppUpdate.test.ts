import { act, renderHook, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { useAppUpdate } from "./useAppUpdate";

describe("useAppUpdate", () => {
  it("keeps the release in About when Later dismisses the launch prompt", async () => {
    const release = { version: "2.0.0", notes: "Release notes", install: vi.fn<() => Promise<void>>() };
    const check = vi.fn(() => Promise.resolve({ kind: "available" as const, available: release }));
    const { result, rerender } = renderHook(({ ready }) => useAppUpdate(ready, check), { initialProps: { ready: false } });
    expect(check).not.toHaveBeenCalled();
    rerender({ ready: true });
    await waitFor(() => { expect(result.current.showPrompt).toBe(true); });
    act(() => { result.current.dismiss(); });
    expect(result.current.showPrompt).toBe(false);
    expect(result.current.state).toEqual({ kind: "available", release });
    rerender({ ready: true });
    expect(check).toHaveBeenCalledTimes(1);
  });

  it("serializes install attempts and retries the same release after a failure", async () => {
    const install = vi.fn<() => Promise<void>>().mockRejectedValueOnce(new Error("offline")).mockResolvedValueOnce(undefined);
    const release = { version: "2.0.0", notes: null, install };
    const check = vi.fn(() => Promise.resolve({ kind: "available" as const, available: release }));
    const { result } = renderHook(() => useAppUpdate(true, check));
    await waitFor(() => { expect(result.current.state.kind).toBe("available"); });
    act(() => { result.current.install(); result.current.install(); });
    await waitFor(() => { expect(result.current.state).toEqual({ kind: "installError", release, message: "offline" }); });
    expect(install).toHaveBeenCalledTimes(1);
    act(() => { result.current.install(); });
    expect(install).toHaveBeenCalledTimes(2);
    expect(result.current.state.kind).toBe("installing");
  });
});
