import { writable } from "svelte/store";

export type ViewId = "chat" | "models" | "video" | "audio" | "settings";

export const activeView = writable<ViewId>("chat");
