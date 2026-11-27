// Detects a reply stuck repeating itself (small models do this: "提取信息：提取信息：…"),
// so the chat can stop it early instead of streaming until max_tokens.
// No imports: tests run this file directly under Node.

/** Shortest repeated stretch that counts as a loop, in characters. */
const MIN_SPAN = 200;
/** The unit must also appear at least this many times in a row. */
const MIN_REPEATS = 4;
/** Longest repeated unit looked for (a paragraph). */
const MAX_UNIT = 200;
/** Only the tail is examined; it is always longer than any span we need. */
const WINDOW = 2000;
/** Re-check after this many new characters. */
const CHECK_EVERY = 16;

export interface LoopHit {
  /** Index in the text where the repeated stretch begins. */
  start: number;
  /** One repetition of the unit, as it first appears at `start`. */
  unit: string;
}

/** Finds a repeated unit at the end of `text`, or null. */
export function findLoop(text: string): LoopHit | null {
  const n = text.length;
  const maxUnit = Math.min(MAX_UNIT, Math.floor(n / MIN_REPEATS));
  for (let u = 1; u <= maxUnit; u++) {
    let run = 0;
    for (let i = n - 1; i >= u && text[i] === text[i - u]; i--) run++;
    const span = run + u;
    if (span >= Math.max(MIN_SPAN, MIN_REPEATS * u)) {
      const start = n - span;
      return { start, unit: text.slice(start, start + u) };
    }
  }
  return null;
}

/** What to keep of a looping reply: everything before the loop and one repetition. */
export function trimLoop(text: string, hit: LoopHit): string {
  return text.slice(0, hit.start + hit.unit.length);
}

/** Watches one streamed reply. Create a new guard per reply. */
export class LoopGuard {
  private text = "";
  private checkedAt = 0;

  /** Adds streamed text; returns the loop once one is found. */
  push(delta: string): LoopHit | null {
    this.text += delta;
    if (this.text.length - this.checkedAt < CHECK_EVERY) return null;
    this.checkedAt = this.text.length;
    const offset = Math.max(0, this.text.length - WINDOW);
    const hit = findLoop(this.text.slice(offset));
    return hit ? { start: hit.start + offset, unit: hit.unit } : null;
  }
}
