import { writable, derived, get } from "svelte/store";
import { persistedWritable } from "./persist";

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

export const conversations = persistedWritable<Conversation[]>("anymodel:conversations", []);
export const activeConversationId = persistedWritable<string>("anymodel:activeConvId", "");

export const activeConversation = derived(
  [conversations, activeConversationId],
  ([$convs, $id]) => $convs.find((c) => c.id === $id) ?? null,
);

export function ensureConversation() {
  const convs = get(conversations);
  const id = get(activeConversationId);
  if (!convs.length || !convs.find((c) => c.id === id)) {
    const conv = newConversation();
    conversations.set([conv, ...convs]);
    activeConversationId.set(conv.id);
  }
}

export function createConversation() {
  const conv = newConversation();
  conversations.update((list) => [conv, ...list]);
  activeConversationId.set(conv.id);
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
      return { ...c, messages: msgs, title, updatedAt: Date.now() };
    }),
  );
}

export function updateLastMessage(update: Partial<ChatMessage>) {
  const id = get(activeConversationId);
  conversations.update((list) =>
    list.map((c) => {
      if (c.id !== id || c.messages.length === 0) return c;
      const msgs = [...c.messages];
      msgs[msgs.length - 1] = { ...msgs[msgs.length - 1], ...update };
      return { ...c, messages: msgs, updatedAt: Date.now() };
    }),
  );
}
