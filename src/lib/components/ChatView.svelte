<script lang="ts">
  import { engineStatus, isEngineRunning, thinkingMode, lanMode, lanToken } from "../stores/engine";
  import Icon from "./Icon.svelte";

  interface ChatMessage {
    role: "user" | "assistant";
    content: string;
    thinking?: string;
    tokenCount?: number;
    tokensPerSec?: number;
    duration?: number;
  }

  let showThinking = $state<Record<number, boolean>>({});

  let inputValue = $state("");
  let messages = $state<ChatMessage[]>([]);
  let isStreaming = $state(false);
  let abortController: AbortController | null = null;

  function getApiBase(): string {
    return `http://127.0.0.1:${$engineStatus.port || 7860}/v1`;
  }

  async function handleSubmit(e: Event) {
    e.preventDefault();
    if (!inputValue.trim() || isStreaming) return;

    const userMsg = inputValue.trim();
    messages.push({ role: "user", content: userMsg });
    inputValue = "";

    if (!$isEngineRunning) {
      messages.push({
        role: "assistant",
        content: "引擎尚未啟動。請先在「模型」頁面選擇並啟動一個模型。",
      });
      return;
    }

    messages.push({ role: "assistant", content: "" });
    const assistantIdx = messages.length - 1;
    isStreaming = true;
    abortController = new AbortController();

    const startTime = performance.now();
    let tokenCount = 0;

    try {
      const apiMessages: { role: string; content: string }[] = [];
      if ($thinkingMode) {
        apiMessages.push({
          role: "system",
          content: "Think step by step before answering. Put your reasoning inside <think>...</think> tags, then give your final answer outside the tags.",
        });
      }
      apiMessages.push(
        ...messages.slice(0, -1).map((m) => ({ role: m.role, content: m.content })),
      );

      const headers: Record<string, string> = { "Content-Type": "application/json" };
      if ($lanMode && $lanToken) {
        headers["Authorization"] = `Bearer ${$lanToken}`;
      }

      const res = await fetch(`${getApiBase()}/chat/completions`, {
        method: "POST",
        headers,
        body: JSON.stringify({
          messages: apiMessages,
          stream: true,
          temperature: 0.7,
          max_tokens: 2048,
        }),
        signal: abortController.signal,
      });

      if (!res.ok) {
        messages[assistantIdx].content = `Error: ${res.status} ${res.statusText}`;
        return;
      }

      const reader = res.body?.getReader();
      if (!reader) return;
      const decoder = new TextDecoder();
      let buffer = "";

      while (true) {
        const { done, value } = await reader.read();
        if (done) break;
        buffer += decoder.decode(value, { stream: true });
        const lines = buffer.split("\n");
        buffer = lines.pop() || "";

        for (const line of lines) {
          if (!line.startsWith("data: ")) continue;
          const data = line.slice(6).trim();
          if (data === "[DONE]") break;
          try {
            const chunk = JSON.parse(data);
            const delta = chunk.choices?.[0]?.delta?.content;
            if (delta) {
              tokenCount++;
              messages[assistantIdx] = {
                ...messages[assistantIdx],
                content: messages[assistantIdx].content + delta,
                tokenCount,
              };
            }
          } catch {}
        }
      }

      const duration = (performance.now() - startTime) / 1000;
      const tps = tokenCount / Math.max(duration, 0.001);
      messages[assistantIdx] = {
        ...messages[assistantIdx],
        tokenCount,
        tokensPerSec: Math.round(tps * 10) / 10,
        duration: Math.round(duration * 10) / 10,
      };

      if (!messages[assistantIdx].content) {
        messages[assistantIdx].content = "(模型未產生回覆)";
      }

      const raw = messages[assistantIdx].content;
      const thinkMatch = raw.match(/<think>([\s\S]*?)<\/think>/);
      if (thinkMatch) {
        messages[assistantIdx] = {
          ...messages[assistantIdx],
          thinking: thinkMatch[1].trim(),
          content: raw.replace(/<think>[\s\S]*?<\/think>/, "").trim(),
        };
      }
    } catch (err: unknown) {
      if (err instanceof Error && err.name === "AbortError") {
        messages[assistantIdx].content += "\n\n(已中斷)";
      } else {
        messages[assistantIdx].content = `連線失敗: ${err}`;
      }
    } finally {
      isStreaming = false;
      abortController = null;
    }
  }

  function stopStreaming() {
    abortController?.abort();
  }

  function copyCode(code: string) {
    navigator.clipboard.writeText(code).catch(() => {});
  }

  interface ContentBlock { type: "text" | "code"; content: string; lang: string }

  function parseContent(raw: string): ContentBlock[] {
    const blocks: ContentBlock[] = [];
    const regex = /```(\w*)\n([\s\S]*?)```/g;
    let lastIndex = 0;
    let match;

    while ((match = regex.exec(raw)) !== null) {
      if (match.index > lastIndex) {
        blocks.push({ type: "text", content: raw.slice(lastIndex, match.index), lang: "" });
      }
      blocks.push({ type: "code", content: match[2], lang: match[1] || "code" });
      lastIndex = regex.lastIndex;
    }

    if (lastIndex < raw.length) {
      blocks.push({ type: "text", content: raw.slice(lastIndex), lang: "" });
    }

    return blocks.length > 0 ? blocks : [{ type: "text", content: raw, lang: "" }];
  }
</script>

<div class="chat-container">
  <div class="chat-messages">
    {#if messages.length === 0}
      <div class="empty-state">
        <div class="empty-icon"><Icon name="robot" size={48} /></div>
        <h2>歡迎使用 AnyModel</h2>
        <p>選擇一個本地模型開始對話，你的資料永遠不會離開這台電腦。</p>
        <div class="feature-chips">
          <span class="chip">完全離線</span>
          <span class="chip">零資料回傳</span>
          <span class="chip">開源透明</span>
        </div>
      </div>
    {:else}
      {#each messages as msg, i}
        <div class="message" class:user={msg.role === "user"}>
          <div class="message-bubble">
            {#if msg.role === "assistant" && isStreaming && i === messages.length - 1 && !msg.content}
              <span class="typing-indicator">thinking...</span>
            {:else if msg.role === "assistant"}
              {#if msg.thinking}
                <div class="thinking-block">
                  <button class="thinking-toggle" onclick={() => { showThinking = { ...showThinking, [i]: !showThinking[i] }; }}>
                    <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" style="transform: rotate({showThinking[i] ? '90deg' : '0deg'}); transition: transform 0.2s">
                      <polyline points="9 18 15 12 9 6"/>
                    </svg>
                    思考過程
                  </button>
                  {#if showThinking[i]}
                    <div class="thinking-content">{msg.thinking}</div>
                  {/if}
                </div>
              {/if}
              {#each parseContent(msg.content) as block}
                {#if block.type === "code"}
                  <div class="code-block">
                    <div class="code-header">
                      <span class="code-lang">{block.lang}</span>
                      <button class="copy-btn" onclick={() => copyCode(block.content)}>複製</button>
                    </div>
                    <pre class="code-content"><code>{block.content}</code></pre>
                  </div>
                {:else}
                  <span class="msg-text">{block.content}</span>
                {/if}
              {/each}
            {:else}
              <span class="msg-text">{msg.content}</span>
            {/if}
          </div>
          {#if msg.role === "assistant" && msg.tokensPerSec && !isStreaming}
            <div class="msg-stats">
              {msg.tokenCount} tokens · {msg.tokensPerSec} tok/s · {msg.duration}s
            </div>
          {/if}
        </div>
      {/each}
    {/if}
  </div>

  <form class="chat-input-area" onsubmit={handleSubmit}>
    <div class="chat-toolbar">
      <button
        type="button"
        class="toolbar-btn"
        class:active={$thinkingMode}
        onclick={() => thinkingMode.update(v => !v)}
        title="思考模式：讓模型先推理再回答"
      >
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
          <circle cx="12" cy="12" r="10"/><path d="M12 16v-4"/><path d="M12 8h.01"/>
        </svg>
        思考
      </button>
    </div>
    <div class="input-wrapper">
      <input
        type="text"
        bind:value={inputValue}
        placeholder={$isEngineRunning ? "輸入訊息..." : "請先啟動模型引擎"}
        class="chat-input"
        disabled={isStreaming}
      />
      {#if isStreaming}
        <button type="button" class="stop-btn" onclick={stopStreaming} aria-label="停止生成">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor">
            <rect x="6" y="6" width="12" height="12" rx="2" />
          </svg>
        </button>
      {:else}
        <button type="submit" class="send-btn" disabled={!inputValue.trim()} aria-label="傳送訊息">
          <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
            <path d="M22 2L11 13" /><path d="M22 2L15 22L11 13L2 9L22 2Z" />
          </svg>
        </button>
      {/if}
    </div>
  </form>
</div>

<style>
  .chat-container {
    flex: 1;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .chat-messages {
    flex: 1;
    overflow-y: auto;
    padding: 24px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .empty-state {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    text-align: center;
    padding: 40px;
  }

  .empty-icon {
    margin-bottom: 8px;
    color: var(--accent);
    opacity: 0.7;
  }

  .empty-state h2 {
    font-size: 22px;
    font-weight: 600;
    color: var(--fg);
  }

  .empty-state p {
    font-size: 14px;
    color: var(--fg-secondary);
    max-width: 400px;
    line-height: 1.6;
  }

  .feature-chips {
    display: flex;
    gap: 8px;
    margin-top: 8px;
  }

  .chip {
    padding: 4px 12px;
    border-radius: 100px;
    font-size: 12px;
    font-weight: 500;
    background: var(--accent-subtle);
    color: var(--accent);
  }

  .message {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .message.user {
    align-items: flex-end;
  }

  .message-bubble {
    max-width: 70%;
    padding: 10px 14px;
    border-radius: var(--radius);
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    line-height: 1.6;
  }

  .message.user .message-bubble {
    background: var(--accent);
    color: white;
    border-color: transparent;
  }

  .msg-stats {
    font-size: 11px;
    color: var(--fg-tertiary);
    padding: 0 4px;
    font-family: "JetBrains Mono", monospace;
  }

  .code-block {
    margin: 8px 0;
    border-radius: var(--radius-sm);
    overflow: hidden;
    border: 1px solid var(--border-subtle);
  }

  .code-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 4px 10px;
    background: var(--bg-surface-hover);
    font-size: 11px;
  }

  .code-lang {
    color: var(--fg-tertiary);
    font-family: "JetBrains Mono", monospace;
    text-transform: uppercase;
    letter-spacing: 0.5px;
  }

  .copy-btn {
    padding: 2px 8px;
    font-size: 11px;
    border-radius: var(--radius-sm);
    background: var(--bg-surface);
    color: var(--fg-secondary);
    border: 1px solid var(--border);
    transition: all var(--transition);
  }

  .copy-btn:hover {
    background: var(--accent);
    color: white;
    border-color: var(--accent);
  }

  .code-content {
    padding: 10px 12px;
    margin: 0;
    font-size: 12px;
    font-family: "JetBrains Mono", monospace;
    overflow-x: auto;
    line-height: 1.5;
    color: var(--fg);
    background: var(--bg);
  }

  .code-content code {
    font-family: inherit;
  }

  .chat-toolbar {
    display: flex;
    gap: 6px;
    padding: 0 0 6px;
  }

  .toolbar-btn {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 3px 10px;
    font-size: 11px;
    font-weight: 500;
    border-radius: 100px;
    border: 1px solid var(--border);
    background: var(--bg-surface);
    color: var(--fg-secondary);
    transition: all var(--transition);
  }

  .toolbar-btn:hover {
    border-color: var(--accent);
    color: var(--fg);
  }

  .toolbar-btn.active {
    background: var(--accent-subtle);
    border-color: var(--accent);
    color: var(--accent);
  }

  .thinking-block {
    margin: 4px 0 8px;
    border-left: 2px solid var(--accent);
    padding-left: 10px;
  }

  .thinking-toggle {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    font-weight: 600;
    color: var(--accent);
    padding: 2px 0;
  }

  .thinking-toggle:hover {
    opacity: 0.8;
  }

  .thinking-content {
    font-size: 12px;
    color: var(--fg-tertiary);
    line-height: 1.6;
    white-space: pre-wrap;
    margin-top: 4px;
    padding: 6px 0;
  }

  .chat-input-area {
    padding: 16px 24px 20px;
    border-top: 1px solid var(--border-subtle);
  }

  .input-wrapper {
    display: flex;
    align-items: center;
    gap: 8px;
    background: var(--bg-surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: 4px 4px 4px 16px;
    transition: border-color var(--transition);
  }

  .input-wrapper:focus-within {
    border-color: var(--accent);
  }

  .chat-input {
    flex: 1;
    border: none;
    background: none;
    outline: none;
    font-size: 14px;
    color: var(--fg);
    font-family: inherit;
    padding: 8px 0;
  }

  .chat-input::placeholder {
    color: var(--fg-tertiary);
  }

  .send-btn {
    width: 36px;
    height: 36px;
    border-radius: var(--radius-sm);
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--accent);
    color: white;
    transition: background var(--transition), opacity var(--transition);
    flex-shrink: 0;
  }

  .send-btn:hover:not(:disabled) {
    background: var(--accent-hover);
  }

  .send-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .stop-btn {
    width: 36px;
    height: 36px;
    border-radius: var(--radius-sm);
    display: flex;
    align-items: center;
    justify-content: center;
    background: #ef4444;
    color: white;
    transition: background var(--transition);
    flex-shrink: 0;
  }

  .stop-btn:hover {
    background: #dc2626;
  }

  .typing-indicator {
    color: var(--fg-tertiary);
    font-style: italic;
    animation: pulse 1.5s ease-in-out infinite;
  }

  .msg-text {
    white-space: pre-wrap;
    word-break: break-word;
  }

  @keyframes pulse {
    0%, 100% { opacity: 1; }
    50% { opacity: 0.5; }
  }
</style>
