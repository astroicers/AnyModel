// Request body for the chat page. No imports: tests run this file under Node.

export interface ChatMessage {
  role: string;
  content: string;
}

/**
 * DRY ("Don't Repeat Yourself") sampling penalises tokens that would extend a
 * sequence already repeated in the recent output. llama.cpp b12777 ships it
 * off (dry_multiplier 0); 0.8 is the commonly recommended strength, and
 * 1.75 / 2 are llama.cpp's own defaults, sent so a server default can't drift.
 */
export const DRY_SAMPLING = {
  dry_multiplier: 0.8,
  dry_base: 1.75,
  dry_allowed_length: 2,
};

export function buildChatRequest(messages: ChatMessage[]) {
  return {
    messages,
    stream: true,
    temperature: 0.7,
    max_tokens: 2048,
    ...DRY_SAMPLING,
  };
}
