import { writable } from "svelte/store";
import type { ModelRecommendation, SystemHardware } from "../api";

export interface GpuInfo {
  name: string;
  vendor: string;
  vram_mb: number;
  driver_version: string;
  cuda_available: boolean;
}

export const gpuStore = writable<GpuInfo[]>([]);
export const recommendationsStore = writable<ModelRecommendation[]>([]);
export const systemHardwareStore = writable<SystemHardware | null>(null);
export const hardwareLoading = writable(true);

let initialized = false;

export async function initHardware() {
  if (initialized) return;
  initialized = true;

  const isTauri = typeof window !== "undefined" && !!(window as any).__TAURI_INTERNALS__;
  if (!isTauri) {
    hardwareLoading.set(false);
    return;
  }

  const api = await import("../api");

  const gpuPromise = api.detectGpu().then((gpus) => {
    gpuStore.set(gpus);
  }).catch(() => {});

  const hwPromise = api.detectHardware().then((hw) => {
    systemHardwareStore.set(hw);
  }).catch(() => {});

  const recPromise = api.recommendModels().then((r) => {
    recommendationsStore.set(r);
  }).catch(() => {});

  await Promise.all([gpuPromise, hwPromise, recPromise]);
  hardwareLoading.set(false);
}
