import { persistedWritable } from "./persist";

export const savedPort = persistedWritable("anymodel:port", 7860);
export const savedGpuLayers = persistedWritable("anymodel:gpuLayers", -1);
export const savedContextLength = persistedWritable("anymodel:contextLength", 8192);
export const savedThreads = persistedWritable("anymodel:threads", 0);
export const savedTheme = persistedWritable<"system" | "light" | "dark">("anymodel:theme", "system");
export const savedLanguage = persistedWritable<"zh-TW" | "en">("anymodel:language", "zh-TW");
