import { writable, derived } from "svelte/store";
import type { ModelInfo, ModelDownloadProgress } from "../types/model";

export const models = writable<ModelInfo[]>([]);
export const activeModelId = writable<string | null>(null);
export const downloads = writable<Map<string, ModelDownloadProgress>>(new Map());

export const activeModel = derived(
  [models, activeModelId],
  ([$models, $id]) => $models.find((m) => m.id === $id) ?? null,
);

export const downloadedModels = derived(models, ($m) =>
  $m.filter((m) => m.downloaded),
);

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const k = bytes / 1024;
  if (k < 1024) return `${k.toFixed(1)} KB`;
  const m = k / 1024;
  if (m < 1024) return `${m.toFixed(1)} MB`;
  return `${(m / 1024).toFixed(2)} GB`;
}

export { formatBytes };
