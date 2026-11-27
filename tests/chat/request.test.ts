// Run: node --experimental-strip-types --test tests/chat/
import { test } from "node:test";
import assert from "node:assert/strict";
import { buildChatRequest } from "../../src/lib/chat/request.ts";

const MESSAGES = [
  { role: "user", content: "你好" },
  { role: "assistant", content: "你好！" },
  { role: "user", content: "請提取這段文字的重點" },
];

test("chat requests turn on DRY with the documented values", () => {
  const body = buildChatRequest(MESSAGES);
  // llama.cpp b12777 defaults dry_multiplier to 0 (off); 1.75 / 2 are its
  // defaults for base and allowed length, sent explicitly so a different
  // server default can't change behaviour.
  assert.equal(body.dry_multiplier, 0.8);
  assert.equal(body.dry_base, 1.75);
  assert.equal(body.dry_allowed_length, 2);
});

test("existing chat settings are unchanged", () => {
  const body = buildChatRequest(MESSAGES);
  assert.equal(body.stream, true);
  assert.equal(body.temperature, 0.7);
  assert.equal(body.max_tokens, 2048);
  assert.deepEqual(body.messages, MESSAGES);
});

test("no other repetition penalties are switched on", () => {
  const body = buildChatRequest(MESSAGES) as Record<string, unknown>;
  for (const key of ["repeat_penalty", "presence_penalty", "frequency_penalty"]) {
    assert.equal(key in body, false, `${key} should be left to the server`);
  }
});

test("the body is plain JSON", () => {
  const body = buildChatRequest(MESSAGES);
  assert.deepEqual(JSON.parse(JSON.stringify(body)), body);
});
