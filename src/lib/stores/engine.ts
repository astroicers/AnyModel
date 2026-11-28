import { writable, derived, get } from "svelte/store";
import { persistedWritable } from "./persist";
import type { EngineStatus } from "../types/model";

export const engineStatus = writable<EngineStatus>({
  running: false,
  port: 7860,
  gpuLayers: -1,
});

export const isEngineRunning = derived(engineStatus, ($s) => $s.running);

export const runningModelId = writable<string | null>(null);

/** Why the engine last stopped on its own; empty while it is healthy. */
export const engineFailure = writable("");

let watching = false;

/** Polls the backend so a crashed engine turns the status light off. */
export function watchEngine(intervalMs = 3000) {
  if (watching || typeof window === "undefined" || !(window as any).__TAURI_INTERNALS__) return;
  watching = true;
  setInterval(async () => {
    if (!get(engineStatus).running) return;
    try {
      const api = await import("../api");
      const s = await api.engineStatus();
      if (!s.running) {
        engineStatus.update((v) => ({ ...v, running: false }));
        runningModelId.set(null);
        engineFailure.set(s.last_error ?? "引擎已停止");
      }
    } catch {}
  }, intervalMs);
}

export const lanMode = persistedWritable("anymodel:lanMode", false);
export const lanToken = persistedWritable("anymodel:lanToken", "");
export const lanLocalIp = persistedWritable("anymodel:lanLocalIp", "127.0.0.1");
export const thinkingMode = persistedWritable("anymodel:thinkingMode", false);
