import { writable } from "svelte/store";

export type ViewId = "chat" | "models" | "image" | "video" | "audio" | "agent" | "settings";

export const activeView = writable<ViewId>("chat");
