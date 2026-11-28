export interface ModelInfo {
  id: string;
  name: string;
  filename: string;
  size: number;
  quantization: string;
  format: "gguf" | "safetensors";
  family: string;
  parameters: string;
  downloaded: boolean;
  path?: string;
  hfRepoId?: string;
}

export interface ModelDownloadProgress {
  modelId: string;
  downloaded: number;
  total: number;
  speed: number;
  status: "pending" | "downloading" | "verifying" | "done" | "error";
  error?: string;
}

export interface InferenceConfig {
  modelId: string;
  gpuLayers: number;
  contextLength: number;
  temperature: number;
  topP: number;
  threads: number;
}

export interface EngineStatus {
  running: boolean;
  model?: string;
  port: number;
  gpuLayers: number;
  memoryUsed?: number;
}
