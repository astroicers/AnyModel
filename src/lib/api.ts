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

export async function deleteModel(path: string) {
  return invoke<void>("delete_model", { path });
}

export async function startEngine(
  modelPath: string, gpuLayers: number, port: number,
  host?: string, apiKey?: string,
  contextLength?: number, threads?: number,
) {
  return invoke<string>("start_engine", {
    modelPath, gpuLayers, port,
    host: host ?? null, apiKey: apiKey ?? null,
    contextLength: contextLength ?? null, threads: threads ?? null,
  });
}

export async function stopEngine() {
  return invoke<void>("stop_engine");
}

export async function engineStatus() {
  return invoke<{ running: boolean; api_base: string; last_error: string | null }>("engine_status");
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

export async function cancelDownload() {
  return invoke<void>("cancel_download");
}

// --- Hardware & Engine ---

export interface TensorCoreInfo {
  generation: number;
  generation_name: string;
  available: boolean;
  throttled: boolean;
  throttle_note: string;
}

export interface GpuInfoDetail {
  name: string;
  vendor: string;
  vram_mb: number;
  driver_version: string;
  cuda_available: boolean;
  cuda_compute: string | null;
  tensor_cores: TensorCoreInfo | null;
}

export interface SystemHardware {
  gpus: GpuInfoDetail[];
  ram_total_mb: number;
  ram_available_mb: number;
  disk_free_gb: number;
  cpu_name: string;
  cpu_cores: number;
}

export interface ModelRecommendation {
  category: string;
  description: string;
  min_vram_mb: number;
  recommended_quant: string;
  examples: string[];
  hf_queries: string[];
  origins: string[];
}

export interface EngineInfo {
  installed: boolean;
  path: string;
  version: string;
  variant: string;
  /** CUDA engine present but its runtime DLLs are missing (it would run on the CPU). */
  cuda_runtime_missing: boolean;
}

export async function detectHardware() {
  return invoke<SystemHardware>("detect_hardware");
}

export async function recommendModels() {
  return invoke<ModelRecommendation[]>("recommend_models_for_hardware");
}

export async function checkEngine() {
  return invoke<EngineInfo>("check_engine");
}

export async function installEngine() {
  return invoke<string>("install_engine");
}

export async function calculateGpuLayers(modelSize: number) {
  return invoke<number>("calculate_gpu_layers", { modelSize });
}

export async function generateLanToken() {
  return invoke<string>("generate_lan_token");
}

// --- Data paths ---

export interface DataPaths {
  data_root: string;
  models_dir: string;
  engines_dir: string;
  python_env_dir: string;
}

export async function getDataPaths() {
  return invoke<DataPaths>("get_data_paths");
}

export async function setDataRoot(path: string) {
  return invoke<string>("set_data_root", { path });
}

export async function getLocalIp() {
  return invoke<string>("get_local_ip");
}

// --- OS prerequisites ---

export interface PrereqIssue {
  id: string;
  title: string;
  detail: string;
  url: string;
}

export async function checkPrerequisites() {
  return invoke<PrereqIssue[]>("check_prerequisites");
}

export async function openPrereqLink(id: string) {
  return invoke<void>("open_prereq_link", { id });
}

// --- Model Ablation (heretic) ---

export interface AblationResult {
  output_dir: string;
  gguf_path: string | null;
  convert_error: string | null;
}

/** The backend decides the output folder (inside the models folder). */
export async function ablateModel(modelPath: string, rank?: number) {
  return invoke<AblationResult>("ablate_model", { modelPath, rank: rank ?? null });
}

// --- Image Generation ---

export async function runImageGenerate(
  prompt: string, outputPath: string, width: number, height: number,
  steps: number, seed: number, negativePrompt: string, model: string, count: number,
) {
  return invoke<Record<string, unknown>>("run_image_generate", {
    prompt, outputPath, width, height, steps, seed, negativePrompt, model, count,
  });
}

export async function readImageBase64(path: string): Promise<string> {
  return invoke<string>("read_image_base64", { path });
}

// --- Agent ---

export async function agentReadFile(path: string) {
  return invoke<string>("agent_read_file", { path });
}

export async function agentWriteFile(path: string, content: string) {
  return invoke<void>("agent_write_file", { path, content });
}

export async function agentListDir(path: string) {
  return invoke<{ name: string; is_dir: boolean; size: number }[]>("agent_list_dir", { path });
}

export async function agentRunScript(workingDir: string, scriptContent: string, language: string) {
  return invoke<{ success: boolean; stdout: string; stderr: string; exit_code: number | null }>(
    "agent_run_script", { workingDir, scriptContent, language },
  );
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
  model: string,
) {
  return invoke<Record<string, unknown>>("run_wan_generate", {
    prompt, outputPath, steps, width, height, numFrames, negativePrompt, model,
  });
}
