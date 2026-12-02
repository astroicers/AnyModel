import { writable, derived, get } from "svelte/store";
import {
  loadConversations,
  saveConversation,
  saveMessage,
  updateMessage,
  deleteConversationDb,
  updateConversationTitle,
  migrateFromLocalStorage,
} from "./chatDb";

export interface ChatMessage {
  role: "user" | "assistant";
  content: string;
  thinking?: string;
  tokenCount?: number;
  tokensPerSec?: number;
  duration?: number;
}

export interface Conversation {
  id: string;
  title: string;
  messages: ChatMessage[];
  createdAt: number;
  updatedAt: number;
}

function genId(): string {
  return Date.now().toString(36) + Math.random().toString(36).slice(2, 8);
}

function newConversation(): Conversation {
  return {
    id: genId(),
    title: "新對話",
    messages: [],
    createdAt: Date.now(),
    updatedAt: Date.now(),
  };
}

export const conversations = writable<Conversation[]>([]);
export const activeConversationId = writable<string>("");
export const chatReady = writable(false);

export const activeConversation = derived(
  [conversations, activeConversationId],
  ([$convs, $id]) => $convs.find((c) => c.id === $id) ?? null,
);

const isTauri = typeof window !== "undefined" && !!(window as any).__TAURI_INTERNALS__;

export async function initChat() {
  if (!isTauri) {
    chatReady.set(true);
    return;
  }
  try {
    await migrateFromLocalStorage();
    const convs = await loadConversations();
    conversations.set(convs);
    if (convs.length) {
      activeConversationId.set(convs[0].id);
    }
  } catch (e) {
    console.error("Failed to load chat from SQLite, falling back to localStorage:", e);
    fallbackFromLocalStorage();
  }
  chatReady.set(true);
}

function fallbackFromLocalStorage() {
  try {
    const raw = localStorage.getItem("anymodel:conversations");
    if (raw) {
      const convs: Conversation[] = JSON.parse(raw);
      conversations.set(convs);
      const idRaw = localStorage.getItem("anymodel:activeConvId");
      if (idRaw) activeConversationId.set(JSON.parse(idRaw));
    }
  } catch {}
}

export function ensureConversation() {
  const convs = get(conversations);
  const id = get(activeConversationId);
  if (!convs.length || !convs.find((c) => c.id === id)) {
    const conv = newConversation();
    conversations.set([conv, ...convs]);
    activeConversationId.set(conv.id);
    if (isTauri) saveConversation(conv).catch(console.error);
  }
}

export function createConversation() {
  const conv = newConversation();
  conversations.update((list) => [conv, ...list]);
  activeConversationId.set(conv.id);
  if (isTauri) saveConversation(conv).catch(console.error);
}

export function switchConversation(id: string) {
  activeConversationId.set(id);
}

export function deleteConversation(id: string) {
  conversations.update((list) => list.filter((c) => c.id !== id));
  const remaining = get(conversations);
  if (remaining.length) {
    activeConversationId.set(remaining[0].id);
  } else {
    createConversation();
  }
  if (isTauri) deleteConversationDb(id).catch(console.error);
}

export function pushMessage(msg: ChatMessage) {
  const id = get(activeConversationId);
  conversations.update((list) =>
    list.map((c) => {
      if (c.id !== id) return c;
      const msgs = [...c.messages, msg];
      const title = c.messages.length === 0 && msg.role === "user"
        ? msg.content.slice(0, 30) + (msg.content.length > 30 ? "..." : "")
        : c.title;
      const updatedAt = Date.now();
      const updated = { ...c, messages: msgs, title, updatedAt };
      if (isTauri) {
        const seq = msgs.length - 1;
        saveMessage(id, seq, msg).catch(console.error);
        if (title !== c.title) {
          updateConversationTitle(id, title, updatedAt).catch(console.error);
        }
      }
      return updated;
    }),
  );
}

export function updateLastMessage(update: Partial<ChatMessage>) {
  const id = get(activeConversationId);
  conversations.update((list) =>
    list.map((c) => {
      if (c.id !== id || c.messages.length === 0) return c;
      const msgs = [...c.messages];
      const seq = msgs.length - 1;
      msgs[seq] = { ...msgs[seq], ...update };
      if (isTauri) {
        updateMessage(id, seq, update).catch(console.error);
      }
      return { ...c, messages: msgs, updatedAt: Date.now() };
    }),
  );
}
