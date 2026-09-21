import { useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";

// Parameter edits re-preview on every change. Coalescing them keeps a slider
// drag from firing one round trip per pixel of mouse travel, while still
// feeling immediate.
const THROTTLE_MS = 50;

export interface LivePreview {
  /// For every parameter edit: shows up within a frame or two, without
  /// flooding the engine while a slider is moving.
  schedule: (effect: string, params: Record<string, unknown>) => void;
  /// For opening a look or switching effect: there is nothing to coalesce and
  /// waiting would read as lag on the click.
  now: (effect: string, params: Record<string, unknown>) => void;
}

/// Puts whatever is being edited onto the rig as it is edited.
///
/// The engine keeps a preview of the same effect running on its own clock (see
/// `Timeline::preview`), so a moving effect keeps moving while its parameters
/// are tuned rather than restarting on every change.
export function useLivePreview(): LivePreview {
  const timer = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (timer.current !== null) window.clearTimeout(timer.current);
    };
  }, []);

  function cancel() {
    if (timer.current !== null) window.clearTimeout(timer.current);
    timer.current = null;
  }

  return {
    schedule(effect, params) {
      cancel();
      timer.current = window.setTimeout(() => {
        timer.current = null;
        invoke("preview_effect", { name: effect, params });
      }, THROTTLE_MS);
    },
    now(effect, params) {
      cancel();
      invoke("preview_effect", { name: effect, params });
    },
  };
}
