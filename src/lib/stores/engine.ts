import { writable, derived } from "svelte/store";
import type { EngineStatus } from "../types/model";

export const engineStatus = writable<EngineStatus>({
  running: false,
  port: 7860,
  gpuLayers: -1,
});

export const isEngineRunning = derived(engineStatus, ($s) => $s.running);

export const lanMode = writable(false);
export const lanToken = writable("");
export const lanLocalIp = writable("127.0.0.1");
export const thinkingMode = writable(false);
