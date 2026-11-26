import { invoke } from "@tauri-apps/api/core";
import type { ModelInfo } from "./types/model";

export async function detectGpu() {
  return invoke<
    { name: string; vendor: string; vram_mb: number; driver_version: string; cuda_available: boolean }[]
  >("detect_gpu");
}

export async function getAppVersion(): Promise<string> {
  return invoke<string>("get_app_version");
}

export async function scanModels() {
  return invoke<{ models_dir: string; models: ModelInfo[] }>("scan_models");
}

export async function setModelsDir(path: string) {
  return invoke<void>("set_models_dir", { path });
}

export async function addModel(path: string) {
  return invoke<ModelInfo>("add_model", { path });
}

export async function startEngine(modelPath: string, gpuLayers: number, port: number) {
  return invoke<string>("start_engine", { modelPath, gpuLayers, port });
}

export async function stopEngine() {
  return invoke<void>("stop_engine");
}

export async function engineStatus() {
  return invoke<{ running: boolean; api_base: string }>("engine_status");
}
