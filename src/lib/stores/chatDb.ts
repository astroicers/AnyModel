import Database from "@tauri-apps/plugin-sql";
import type { ChatMessage, Conversation } from "./chat";

let db: Database | null = null;

async function getDb(): Promise<Database> {
  if (!db) {
    db = await Database.load("sqlite:anymodel.db");
  }
  return db;
}

export async function loadConversations(): Promise<Conversation[]> {
  const d = await getDb();
  const rows = await d.select<
    { id: string; title: string; created_at: number; updated_at: number }[]
  >("SELECT id, title, created_at, updated_at FROM conversations ORDER BY updated_at DESC");

  const convs: Conversation[] = [];
  for (const row of rows) {
    const msgs = await d.select<
      {
        role: string;
        content: string;
        thinking: string | null;
        token_count: number | null;
        tokens_per_sec: number | null;
        duration: number | null;
      }[]
    >(
      "SELECT role, content, thinking, token_count, tokens_per_sec, duration FROM messages WHERE conversation_id = ? ORDER BY seq",
      [row.id],
    );
    convs.push({
      id: row.id,
      title: row.title,
      messages: msgs.map((m) => ({
        role: m.role as "user" | "assistant",
        content: m.content,
        ...(m.thinking ? { thinking: m.thinking } : {}),
        ...(m.token_count != null ? { tokenCount: m.token_count } : {}),
        ...(m.tokens_per_sec != null ? { tokensPerSec: m.tokens_per_sec } : {}),
        ...(m.duration != null ? { duration: m.duration } : {}),
      })),
      createdAt: row.created_at,
      updatedAt: row.updated_at,
    });
  }
  return convs;
}

export async function saveConversation(conv: Conversation): Promise<void> {
  const d = await getDb();
  await d.execute(
    "INSERT OR REPLACE INTO conversations (id, title, created_at, updated_at) VALUES (?, ?, ?, ?)",
    [conv.id, conv.title, conv.createdAt, conv.updatedAt],
  );
}

export async function saveMessage(
  conversationId: string,
  seq: number,
  msg: ChatMessage,
): Promise<void> {
  const d = await getDb();
  await d.execute(
    `INSERT OR REPLACE INTO messages (conversation_id, seq, role, content, thinking, token_count, tokens_per_sec, duration, created_at)
     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)`,
    [
      conversationId,
      seq,
      msg.role,
      msg.content,
      msg.thinking ?? null,
      msg.tokenCount ?? null,
      msg.tokensPerSec ?? null,
      msg.duration ?? null,
      Date.now(),
    ],
  );
}

export async function updateMessage(
  conversationId: string,
  seq: number,
  update: Partial<ChatMessage>,
): Promise<void> {
  const d = await getDb();
  const sets: string[] = [];
  const vals: unknown[] = [];
  if (update.content !== undefined) { sets.push("content = ?"); vals.push(update.content); }
  if (update.thinking !== undefined) { sets.push("thinking = ?"); vals.push(update.thinking); }
  if (update.tokenCount !== undefined) { sets.push("token_count = ?"); vals.push(update.tokenCount); }
  if (update.tokensPerSec !== undefined) { sets.push("tokens_per_sec = ?"); vals.push(update.tokensPerSec); }
  if (update.duration !== undefined) { sets.push("duration = ?"); vals.push(update.duration); }
  if (sets.length === 0) return;
  vals.push(conversationId, seq);
  await d.execute(
    `UPDATE messages SET ${sets.join(", ")} WHERE conversation_id = ? AND seq = ?`,
    vals,
  );
}

export async function deleteConversationDb(id: string): Promise<void> {
  const d = await getDb();
  await d.execute("DELETE FROM messages WHERE conversation_id = ?", [id]);
  await d.execute("DELETE FROM conversations WHERE id = ?", [id]);
}

export async function updateConversationTitle(
  id: string,
  title: string,
  updatedAt: number,
): Promise<void> {
  const d = await getDb();
  await d.execute(
    "UPDATE conversations SET title = ?, updated_at = ? WHERE id = ?",
    [title, updatedAt, id],
  );
}

export async function migrateFromLocalStorage(): Promise<boolean> {
  try {
    const raw = localStorage.getItem("anymodel:conversations");
    if (!raw) return false;
    const convs: Conversation[] = JSON.parse(raw);
    if (!convs.length) return false;

    const d = await getDb();
    const existing = await d.select<{ id: string }[]>(
      "SELECT id FROM conversations LIMIT 1",
    );
    if (existing.length > 0) return false;

    for (const conv of convs) {
      await saveConversation(conv);
      for (let i = 0; i < conv.messages.length; i++) {
        await saveMessage(conv.id, i, conv.messages[i]);
      }
    }

    localStorage.setItem("anymodel:conversations:migrated", "1");
    return true;
  } catch {
    return false;
  }
}
