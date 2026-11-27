import { derived, get, writable } from "svelte/store";
import { listen } from "@tauri-apps/api/event";
import * as api from "../api";

// Ablation + GGUF conversion can take a long time. Its state lives here, not
// in ModelsView, so switching pages and coming back still shows the progress
// and the final result (including why a conversion failed).

export type AblationStatus =
  | "idle"
  | "checking"
  | "installing"
  | "ablating"
  | "converting"
  | "done"
  | "warning"
  | "error";

const RUNNING: AblationStatus[] = ["checking", "installing", "ablating", "converting"];

export interface AblationState {
  /** Path of the model card the panel belongs to. */
  targetPath: string | null;
  status: AblationStatus;
  message: string;
  error: string;
}

const initial: AblationState = { targetPath: null, status: "idle", message: "", error: "" };

export const ablation = writable<AblationState>(initial);
export const ablationRunning = derived(ablation, (s) => RUNNING.includes(s.status));

let listening = false;

function ensureProgressListener() {
  if (listening) return;
  listening = true;
  listen<{ status: string; message: string }>("ablation-progress", (e) => {
    const status = e.payload.status as AblationStatus;
    // Only progress while running. The final state comes from the command's
    // result, so a late "done" event can't replace a warning or error.
    if (!RUNNING.includes(status)) return;
    ablation.update((s) => (RUNNING.includes(s.status) ? { ...s, status, message: e.payload.message } : s));
  }).catch(() => {
    listening = false;
  });
}

export function openAblationPanel(targetPath: string) {
  if (get(ablationRunning)) return;
  ablation.set({ ...initial, targetPath });
}

export function closeAblationPanel() {
  if (get(ablationRunning)) return;
  ablation.set(initial);
}

/** Runs ablation for the panel's model. `onConverted` runs after a GGUF was added. */
export async function startAblation(hfId: string, onConverted: () => Promise<void> | void) {
  const state = get(ablation);
  if (!state.targetPath || !hfId || get(ablationRunning)) return;
  ensureProgressListener();
  ablation.set({ ...state, status: "checking", message: "準備中...", error: "" });

  try {
    const result = await api.ablateModel(hfId);
    if (result.gguf_path) {
      ablation.update((s) => ({
        ...s,
        status: "done",
        message: `去審查完成，已轉成 GGUF 並加入模型列表：${result.gguf_path!.split(/[\\/]/).pop()}`,
      }));
      try {
        await onConverted();
      } catch {}
    } else {
      ablation.update((s) => ({
        ...s,
        status: "warning",
        message: `去審查完成，但轉成 GGUF 失敗，原始模型（safetensors）保留在：${result.output_dir}\n${result.convert_error ?? ""}`,
      }));
    }
  } catch (e) {
    ablation.update((s) => ({ ...s, status: "error", error: String(e) }));
  }
}
