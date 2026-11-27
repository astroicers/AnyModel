// Run: node --experimental-strip-types --test tests/chat/
import { test } from "node:test";
import assert from "node:assert/strict";
import { LoopGuard, findLoop, trimLoop } from "../../src/lib/chat/repetition.ts";

/** Feeds `text` to a fresh guard in small chunks, like a token stream.
 *  Returns how many characters had been fed when it fired, or -1. */
function streamUntilHit(text: string, chunk = 2): number {
  const guard = new LoopGuard();
  for (let i = 0; i < text.length; i += chunk) {
    if (guard.push(text.slice(i, i + chunk))) return Math.min(i + chunk, text.length);
  }
  return -1;
}

// The reply from the user's screenshot (MiniCPM5-1B, 1840 tokens).
const PREAMBLE = "好的，以下是從這段文字中提取出的重點：\n\n";
const SCREENSHOT = PREAMBLE + "提取信息：".repeat(700) + "提取信息";

test("fires within 400 characters of the screenshot loop starting", () => {
  const firedAt = streamUntilHit(SCREENSHOT);
  assert.notEqual(firedAt, -1, "never fired");
  assert.ok(firedAt - PREAMBLE.length <= 400, `fired ${firedAt - PREAMBLE.length} chars into the loop`);
});

test("trimming keeps what came before the loop plus one repetition", () => {
  const text = PREAMBLE + "提取信息：".repeat(120);
  const hit = findLoop(text);
  assert.ok(hit, "no loop found");
  const kept = trimLoop(text, hit);
  assert.ok(kept.startsWith(PREAMBLE), kept.slice(0, 40));
  assert.ok(kept.length <= PREAMBLE.length + 2 * hit.unit.length, `kept ${kept.length} chars`);
  assert.ok(kept.includes("提取信息"), "the repeated phrase should still be visible once");
});

test("fires on a repeated multi-sentence paragraph", () => {
  const para = "這個問題的答案取決於你的使用情境，建議先確認需求再決定要使用哪一種方法。";
  const text = "首先說明背景。\n" + (para + "\n").repeat(30);
  assert.notEqual(streamUntilHit(text), -1);
});

test("fires on a long repeated block (about 150 characters)", () => {
  const block =
    "第一步：打開設定頁面，找到推理引擎區塊。第二步：確認埠號與 GPU 層數。第三步：按下啟動並等待模型載入完成。" +
    "如果失敗，請查看錯誤訊息並回到第一步重新檢查所有設定，必要時重新安裝推理引擎後再試一次。" +
    "完成以上步驟之後，回到對話頁輸入問題，確認模型能正常回覆，再依需要調整上下文長度與執行緒數量。\n";
  assert.ok(block.length > 100);
  assert.notEqual(streamUntilHit(block.repeat(12)), -1);
});

test("fires on a single repeated character", () => {
  assert.notEqual(streamUntilHit("答案是" + "啊".repeat(600)), -1);
});

test("fires on a loop inside English text", () => {
  assert.notEqual(streamUntilHit("Sure. " + "I am sorry, I cannot do that. ".repeat(40)), -1);
});

// Normal replies that legitimately contain repetition must never trigger.
const NORMAL: Record<string, string> = {
  "markdown table": [
    "| 型號 | 顯存 | 推薦量化 |",
    "|---|---|---|",
    ...Array.from({ length: 40 }, (_, i) => `| 模型 ${i + 1} | ${8 + (i % 4) * 4} GB | Q4_K_M |`),
  ].join("\n"),
  "python code": [
    "def build(rows):",
    "    out = []",
    ...Array.from({ length: 30 }, (_, i) => `    out.append(rows[${i}] * ${i + 1})`),
    "    return out",
  ].join("\n"),
  "numbered list": Array.from({ length: 40 }, (_, i) => `${i + 1}. 第 ${i + 1} 項：請檢查設定是否正確。`).join("\n"),
  "separator line": "標題\n" + "=".repeat(80) + "\n內容說明在這裡。\n" + "-".repeat(80) + "\n結尾。",
  "long chinese prose":
    "本地執行大型語言模型時，顯示卡的記憶體通常是最主要的限制。模型越大，需要的顯存越多；" +
    "量化可以把權重壓縮成較少的位元，以些微的品質損失換取更小的體積。一般來說，四位元量化在品質與大小之間取得不錯的平衡，" +
    "而八位元量化則更接近原始模型。除此之外，上下文長度也會影響記憶體用量，因為每個 token 都需要保存鍵值快取。" +
    "如果顯存不足，可以把部分層交給中央處理器計算，雖然速度會變慢，但仍然可以執行。選擇模型時，建議先確認硬體規格，" +
    "再依照用途挑選合適的大小與量化等級，這樣才能在速度與品質之間找到最適合自己的設定。",
  "repeated list prefix": Array.from({ length: 30 }, (_, i) => `- 選項 ${String.fromCharCode(65 + (i % 26))}${i}：可用`).join("\n"),
  "zero array": "data = [" + Array.from({ length: 60 }, () => "0").join(", ") + "]",
  "json array": JSON.stringify(
    Array.from({ length: 25 }, (_, i) => ({ id: i, name: `item-${i}`, enabled: true })),
    null,
    2,
  ),
};

for (const [name, text] of Object.entries(NORMAL)) {
  test(`does not fire on normal content: ${name}`, () => {
    assert.equal(streamUntilHit(text), -1);
    assert.equal(streamUntilHit(text, 37), -1);
  });
}

test("a guard is per reply: a fresh guard starts clean", () => {
  const a = new LoopGuard();
  let fired = false;
  for (const ch of "提取信息：".repeat(200)) fired = a.push(ch) !== null || fired;
  assert.ok(fired);
  const b = new LoopGuard();
  assert.equal(b.push("正常的開頭。"), null);
});
