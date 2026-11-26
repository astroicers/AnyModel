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

// --- Python environment ---

export interface PythonEnvStatus {
  python_found: boolean;
  python_path: string;
  python_version: string;
  venv_exists: boolean;
  venv_path: string;
  installed_packages: string[];
}

export async function checkPythonEnv() {
  return invoke<PythonEnvStatus>("check_python_env");
}

export async function setupPythonEnv() {
  return invoke<string>("setup_python_env");
}

export async function installPythonPackage(pkg: string) {
  return invoke<string>("install_python_package", { package: pkg });
}

// --- HuggingFace ---

export interface HfGgufFile {
  filename: string;
  size: number;
  download_url: string;
}

export interface HfSearchResult {
  repo_id: string;
  author: string;
  downloads: number;
  likes: number;
  files: HfGgufFile[];
}

export async function searchHfModels(query: string) {
  return invoke<HfSearchResult[]>("search_hf_models", { query });
}

export async function downloadHfModel(url: string, filename: string) {
  return invoke<string>("download_hf_model", { url, filename });
}

// --- Pipelines ---

export async function runDemucs(inputFile: string, outputDir: string, stems: string[]) {
  return invoke<Record<string, unknown>>("run_demucs", { inputFile, outputDir, stems });
}

export async function runTranscribe(audioFile: string, modelSize: string) {
  return invoke<Record<string, unknown>>("run_transcribe", { audioFile, modelSize });
}

export async function runWanGenerate(
  prompt: string,
  outputPath: string,
  steps: number,
  width: number,
  height: number,
  numFrames: number,
  negativePrompt: string,
) {
  return invoke<Record<string, unknown>>("run_wan_generate", {
    prompt, outputPath, steps, width, height, numFrames, negativePrompt,
  });
}
