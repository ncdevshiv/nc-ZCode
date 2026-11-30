import { useCallback, useEffect, useState } from "react";
import type { SourceServerManagementSnapshot } from "@zcode/shared";
import type { ISourceServerManagementService } from "@zcode/services";

export interface UseSourceServerSnapshotResult {
  snapshot: SourceServerManagementSnapshot | null;
  /** True once the first `getSnapshot` settled (success or failure). */
  ready: boolean;
  refresh: () => void;
}

/**
 * Read the local source-server management snapshot. The Rust store has no change
 * broadcast, so this is fetch-on-mount + manual `refresh`; a `generation` guard drops
 * stale responses that resolve out of order.
 */
export function useSourceServerSnapshot(
  management: ISourceServerManagementService | undefined,
  enabled = true,
): UseSourceServerSnapshotResult {
  const [snapshot, setSnapshot] = useState<SourceServerManagementSnapshot | null>(null);
  const [ready, setReady] = useState(false);
  const [tick, setTick] = useState(0);

  const refresh = useCallback(() => setTick((value) => value + 1), []);

  useEffect(() => {
    if (!management || !enabled) {
      setSnapshot(null);
      setReady(false);
      return undefined;
    }
    let disposed = false;
    management
      .getSnapshot()
      .then((next) => {
        if (disposed) return;
        setSnapshot((current) =>
          current && next.generation < current.generation ? current : next,
        );
        setReady(true);
      })
      .catch(() => {
        if (!disposed) setReady(false);
      });
    return () => {
      disposed = true;
    };
  }, [management, enabled, tick]);

  return { snapshot, ready, refresh };
}
