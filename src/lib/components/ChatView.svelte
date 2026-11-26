<script lang="ts">
  import { engineStatus, isEngineRunning } from "../stores/engine";
  import Icon from "./Icon.svelte";

  let inputValue = $state("");
  let messages = $state<{ role: "user" | "assistant"; content: string }[]>([]);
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

    try {
      const apiMessages = messages
        .slice(0, -1)
        .map((m) => ({ role: m.role, content: m.content }));

      const res = await fetch(`${getApiBase()}/chat/completions`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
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
              messages[assistantIdx] = {
                ...messages[assistantIdx],
                content: messages[assistantIdx].content + delta,
              };
            }
          } catch {}
        }
      }

      if (!messages[assistantIdx].content) {
        messages[assistantIdx].content = "(模型未產生回覆)";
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
</script>

<div class="chat-container">
  <div class="chat-messages">
    {#if messages.length === 0}
      <div class="empty-state">
        <div class="empty-icon"><Icon name="robot" size={48} /></div>
        <h2>歡迎使用 LocModel OSS</h2>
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
            {:else}
              <span class="msg-text">{msg.content}</span>
            {/if}
          </div>
        </div>
      {/each}
    {/if}
  </div>

  <form class="chat-input-area" onsubmit={handleSubmit}>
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
  }

  .message.user {
    justify-content: flex-end;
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
