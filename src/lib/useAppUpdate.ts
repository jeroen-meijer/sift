import { useCallback, useEffect, useRef, useState } from "react";
import { checkForAppUpdate, type AvailableUpdate, type CheckOutcome } from "./updates";

export type UpdateState =
  | { kind: "idle" | "checking" | "skipped" | "upToDate" }
  | { kind: "available"; release: AvailableUpdate }
  | { kind: "installing"; release: AvailableUpdate }
  | { kind: "installError"; release: AvailableUpdate; message: string }
  | { kind: "checkError"; message: string };

export function useAppUpdate(ready: boolean, check: () => Promise<CheckOutcome> = checkForAppUpdate) {
  const [state, setState] = useState<UpdateState>({ kind: "idle" });
  const [showPrompt, setShowPrompt] = useState(false);
  const started = useRef(false);
  const inFlight = useRef(false);

  const runCheck = useCallback(async (launch = false) => {
    if (inFlight.current) return;
    inFlight.current = true;
    setState({ kind: "checking" });
    try {
      const result = await check();
      if (result.kind === "available") {
        setState({ kind: "available", release: result.available });
        if (launch) setShowPrompt(true);
      } else if (result.kind === "error") {
        setState({ kind: "checkError", message: result.message });
      } else {
        setState({ kind: result.kind });
      }
    } catch (error) {
      setState({ kind: "checkError", message: error instanceof Error ? error.message : String(error) });
    } finally {
      inFlight.current = false;
    }
  }, [check]);

  useEffect(() => {
    if (!ready || started.current) return;
    started.current = true;
    void runCheck(true);
  }, [ready, runCheck]);

  const install = async () => {
    if (inFlight.current || (state.kind !== "available" && state.kind !== "installError")) return;
    const { release } = state;
    inFlight.current = true;
    setState({ kind: "installing", release });
    try {
      await release.install();
    } catch (error) {
      setState({ kind: "installError", release, message: error instanceof Error ? error.message : String(error) });
      inFlight.current = false;
    }
  };

  return {
    state, showPrompt,
    check: () => { void runCheck(); },
    install: () => { void install(); },
    dismiss: () => { if (!inFlight.current) setShowPrompt(false); },
  };
}

export type AppUpdate = ReturnType<typeof useAppUpdate>;
