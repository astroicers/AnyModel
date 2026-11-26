<script lang="ts">
  let inputValue = $state("");
  let messages = $state<{ role: "user" | "assistant"; content: string }[]>([]);

  function handleSubmit(e: Event) {
    e.preventDefault();
    if (!inputValue.trim()) return;

    messages.push({ role: "user", content: inputValue });
    inputValue = "";

    // TODO: connect to llama.cpp sidecar
    setTimeout(() => {
      messages.push({
        role: "assistant",
        content: "引擎尚未連接。請先在「模型」頁面下載並啟動一個模型。",
      });
    }, 300);
  }
</script>

<div class="chat-container">
  <div class="chat-messages">
    {#if messages.length === 0}
      <div class="empty-state">
        <div class="empty-icon">🤖</div>
        <h2>歡迎使用 LocModel OSS</h2>
        <p>選擇一個本地模型開始對話，你的資料永遠不會離開這台電腦。</p>
        <div class="feature-chips">
          <span class="chip">完全離線</span>
          <span class="chip">零資料回傳</span>
          <span class="chip">開源透明</span>
        </div>
      </div>
    {:else}
      {#each messages as msg}
        <div class="message" class:user={msg.role === "user"}>
          <div class="message-bubble">
            {msg.content}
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
        placeholder="輸入訊息..."
        class="chat-input"
      />
      <button type="submit" class="send-btn" disabled={!inputValue.trim()} aria-label="傳送訊息">
        <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
          <path d="M22 2L11 13" /><path d="M22 2L15 22L11 13L2 9L22 2Z" />
        </svg>
      </button>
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
    font-size: 48px;
    margin-bottom: 8px;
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
</style>
