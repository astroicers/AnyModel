<script lang="ts">
  import { engineStatus, engineFailure, isEngineRunning, thinkingMode, lanMode, lanToken } from "../stores/engine";
  import {
    conversations, activeConversation, activeConversationId,
    ensureConversation, createConversation, switchConversation,
    deleteConversation, pushMessage, updateLastMessage,
    type ChatMessage,
  } from "../stores/chat";
  import { downloadedModels } from "../stores/models";
  import { activeView } from "../stores/navigation";
  import Icon from "./Icon.svelte";
  import * as api from "../api";
  import { buildChatRequest } from "../chat/request";
  import { LoopGuard, trimLoop } from "../chat/repetition";

  const LOOP_NOTICE = "（模型陷入重複，已自動停止。可以重新提問，或換用較大的模型。）";

  let showThinking = $state<Record<number, boolean>>({});

  let inputValue = $state("");
  let isStreaming = $state(false);
  let abortController: AbortController | null = null;
  let showHistory = $state(false);
  let messagesContainer: HTMLElement;
  const tauriAvailable = typeof window !== "undefined" && !!(window as any).__TAURI_INTERNALS__;

  let engineInstalled = $state<boolean | null>(null);
  const hasModels = $derived($downloadedModels.length > 0);

  $effect(() => {
    if (tauriAvailable) {
      api.checkEngine().then(info => { engineInstalled = info.installed; }).catch(() => {});
    }
  });

  $effect(() => { ensureConversation(); });

  const messages = $derived($activeConversation?.messages ?? []);

  $effect(() => {
    if (messages.length > 0 && messagesContainer) {
      requestAnimationFrame(() => {
        messagesContainer.scrollTop = messagesContainer.scrollHeight;
      });
    }
  });

  function getApiBase(): string {
    return `http://127.0.0.1:${$engineStatus.port || 7860}/v1`;
  }

  async function handleSubmit(e: Event) {
    e.preventDefault();
    if (!inputValue.trim() || isStreaming) return;

    const userMsg = inputValue.trim();
    pushMessage({ role: "user", content: userMsg });
    inputValue = "";

    if (tauriAvailable && !$isEngineRunning) {
      pushMessage({
        role: "assistant",
        content: "引擎尚未啟動，無法生成回覆。\n\n請到「模型」頁面選擇一個模型並啟動引擎，就能開始對話了。",
      });
      return;
    }

    pushMessage({ role: "assistant", content: "" });
    isStreaming = true;
    abortController = new AbortController();

    const startTime = performance.now();
    let tokenCount = 0;
    // One guard per stream; reasoning is watched too, since a loop there is
    // invisible and would run until max_tokens.
    const contentGuard = new LoopGuard();
    const reasoningGuard = new LoopGuard();
    let loopStopped = false;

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
        body: JSON.stringify(buildChatRequest(apiMessages)),
        signal: abortController.signal,
      });

      if (!res.ok) {
        updateLastMessage({ content: `Error: ${res.status} ${res.statusText}` });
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
            const reasoning = chunk.choices?.[0]?.delta?.reasoning_content;
            if (reasoning && reasoningGuard.push(reasoning)) {
              loopStopped = true;
            }
            if (delta) {
              tokenCount++;
              const cur = $activeConversation?.messages?.at(-1);
              const content = (cur?.content ?? "") + delta;
              const hit = contentGuard.push(delta);
              if (hit) {
                loopStopped = true;
                updateLastMessage({ content: trimLoop(content, hit), tokenCount });
              } else {
                updateLastMessage({ content, tokenCount });
              }
            }
          } catch {}
          if (loopStopped) break;
        }
        if (loopStopped) {
          // Stop the server generating, and finish this reply normally.
          abortController?.abort();
          break;
        }
      }

      const dur = (performance.now() - startTime) / 1000;
      const tps = tokenCount / Math.max(dur, 0.001);
      updateLastMessage({
        tokenCount,
        tokensPerSec: Math.round(tps * 10) / 10,
        duration: Math.round(dur * 10) / 10,
      });

      if (loopStopped) {
        const cur = $activeConversation?.messages?.at(-1);
        updateLastMessage({ content: ((cur?.content ?? "") + "\n\n" + LOOP_NOTICE).trimStart() });
      }

      const last = $activeConversation?.messages?.at(-1);
      if (!last?.content) {
        updateLastMessage({ content: "(模型未產生回覆)" });
      }

      const raw = last?.content ?? "";
      const thinkMatch = raw.match(/<think>([\s\S]*?)<\/think>/);
      if (thinkMatch) {
        updateLastMessage({
          thinking: thinkMatch[1].trim(),
          content: raw.replace(/<think>[\s\S]*?<\/think>/, "").trim(),
        });
      }
    } catch (err: unknown) {
      if (err instanceof Error && err.name === "AbortError") {
        const cur = $activeConversation?.messages?.at(-1);
        const note = loopStopped ? LOOP_NOTICE : "(已中斷)";
        updateLastMessage({ content: (cur?.content ?? "") + "\n\n" + note });
      } else {
        let reason = `連線失敗: ${err}`;
        try {
          const s = await api.engineStatus();
          if (!s.running) {
            engineStatus.update((v) => ({ ...v, running: false }));
            const why = s.last_error ?? "引擎沒有在執行，請到模型頁重新啟動";
            engineFailure.set(why);
            reason = why;
          }
        } catch {}
        updateLastMessage({ content: reason });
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

  function renderMarkdown(text: string): string {
    return text
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/`([^`]+)`/g, '<code class="inline-code">$1</code>')
      .replace(/\*\*(.+?)\*\*/g, "<strong>$1</strong>")
      .replace(/\*(.+?)\*/g, "<em>$1</em>")
      .replace(/\[([^\]]+)\]\((https?:\/\/[^)]+)\)/g, '<a href="$2" target="_blank" rel="noopener">$1</a>')
      .replace(/^(\d+)\.\s+(.+)$/gm, '<li class="md-ol">$2</li>')
      .replace(/^[-*]\s+(.+)$/gm, '<li class="md-ul">$1</li>')
      .replace(/^### (.+)$/gm, '<strong class="md-h3">$1</strong>')
      .replace(/^## (.+)$/gm, '<strong class="md-h2">$1</strong>')
      .replace(/\n/g, "<br>");
  }
</script>

<div class="chat-container">
  <div class="chat-body">
    {#if showHistory}
      <div class="history-panel">
        <div class="history-header">
          <span class="history-title">對話記錄</span>
          <button class="history-close" onclick={() => { showHistory = false; }}>✕</button>
        </div>
        <button class="new-conv-btn" onclick={() => { createConversation(); showHistory = false; }}>
          + 新對話
        </button>
        <div class="history-list">
          {#each $conversations as conv}
            <div
              class="history-item"
              class:active={conv.id === $activeConversationId}
              onclick={() => { switchConversation(conv.id); showHistory = false; }}
              role="button"
              tabindex="0"
              onkeydown={(e) => { if (e.key === 'Enter') { switchConversation(conv.id); showHistory = false; } }}
            >
              <span class="history-item-title">{conv.title}</span>
              <button class="history-delete" onclick={(e) => { e.stopPropagation(); deleteConversation(conv.id); }}>✕</button>
            </div>
          {/each}
        </div>
      </div>
    {/if}
    <div class="chat-main">
    <div class="chat-messages" bind:this={messagesContainer}>
    {#if messages.length === 0}
      <div class="empty-state">
        <div class="empty-icon"><Icon name="robot" size={48} /></div>
        <h2>歡迎使用 AnyModel</h2>
        <p>你的資料永遠不會離開這台電腦。</p>

        {#if tauriAvailable && engineInstalled === false}
          <div class="onboarding-card">
            <div class="onboarding-step">
              <span class="step-num">1</span>
              <span class="step-text">安裝推理引擎</span>
              <button class="step-action" onclick={() => activeView.set("settings")}>前往設定</button>
            </div>
            <div class="onboarding-step dimmed">
              <span class="step-num">2</span>
              <span class="step-text">下載模型</span>
            </div>
            <div class="onboarding-step dimmed">
              <span class="step-num">3</span>
              <span class="step-text">開始對話</span>
            </div>
          </div>
        {:else if tauriAvailable && !hasModels}
          <div class="onboarding-card">
            <div class="onboarding-step done">
              <span class="step-check">✓</span>
              <span class="step-text">引擎已就緒</span>
            </div>
            <div class="onboarding-step">
              <span class="step-num">2</span>
              <span class="step-text">下載一個模型</span>
              <button class="step-action" onclick={() => activeView.set("models")}>前往模型</button>
            </div>
            <div class="onboarding-step dimmed">
              <span class="step-num">3</span>
              <span class="step-text">開始對話</span>
            </div>
          </div>
        {:else if tauriAvailable && !$isEngineRunning}
          <div class="onboarding-card">
            <div class="onboarding-step done">
              <span class="step-check">✓</span>
              <span class="step-text">引擎已就緒</span>
            </div>
            <div class="onboarding-step done">
              <span class="step-check">✓</span>
              <span class="step-text">模型已下載</span>
            </div>
            <div class="onboarding-step">
              <span class="step-num">3</span>
              <span class="step-text">啟動模型開始對話</span>
              <button class="step-action" onclick={() => activeView.set("models")}>啟動模型</button>
            </div>
          </div>
          {#if $engineFailure}
            <p class="engine-fail-hint">{$engineFailure}</p>
          {/if}
        {:else}
          <div class="feature-chips">
            <span class="chip">完全離線</span>
            <span class="chip">零資料回傳</span>
            <span class="chip">開源透明</span>
          </div>
        {/if}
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
                  <span class="msg-text">{@html renderMarkdown(block.content)}</span>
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
        onclick={() => { showHistory = !showHistory; }}
        title="對話記錄"
      >
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
          <path d="M12 8v4l3 3"/><circle cx="12" cy="12" r="10"/>
        </svg>
        記錄
      </button>
      <button
        type="button"
        class="toolbar-btn"
        onclick={() => createConversation()}
        title="新對話"
      >
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
          <path d="M12 5v14M5 12h14"/>
        </svg>
        新對話
      </button>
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
      <textarea
        bind:value={inputValue}
        placeholder={($isEngineRunning || !tauriAvailable) ? "輸入訊息... (Shift+Enter 換行)" : "請先啟動模型引擎"}
        class="chat-input"
        disabled={isStreaming}
        rows="1"
        onkeydown={(e) => {
          if (e.key === "Enter" && !e.shiftKey) {
            e.preventDefault();
            if (inputValue.trim() && !isStreaming) {
              const form = (e.target as HTMLElement).closest("form");
              form?.requestSubmit();
            }
          }
        }}
        oninput={(e) => {
          const el = e.target as HTMLTextAreaElement;
          el.style.height = "auto";
          el.style.height = Math.min(el.scrollHeight, 150) + "px";
        }}
      ></textarea>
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
  </div>
</div>

<style>
  .history-panel {
    width: 260px;
    min-width: 260px;
    border-right: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    background: var(--bg-surface);
    overflow: hidden;
  }

  .history-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 12px 14px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .history-title {
    font-size: 13px;
    font-weight: 600;
    color: var(--fg);
  }

  .history-close {
    background: none;
    border: none;
    color: var(--fg-tertiary);
    cursor: pointer;
    font-size: 14px;
    padding: 2px 6px;
    border-radius: var(--radius-sm);
  }

  .history-close:hover { background: var(--bg-surface-hover); }

  .new-conv-btn {
    margin: 8px 10px;
    padding: 8px;
    border-radius: var(--radius-sm);
    border: 1px dashed var(--border);
    background: none;
    color: var(--accent);
    font-size: 13px;
    cursor: pointer;
    transition: all var(--transition);
  }

  .new-conv-btn:hover {
    background: var(--accent-subtle);
    border-color: var(--accent);
  }

  .history-list {
    flex: 1;
    overflow-y: auto;
    padding: 4px 8px;
  }

  .history-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    cursor: pointer;
    transition: background var(--transition);
    gap: 6px;
  }

  .history-item:hover { background: var(--bg-surface-hover); }
  .history-item.active { background: var(--accent-subtle); }

  .history-item-title {
    flex: 1;
    font-size: 13px;
    color: var(--fg-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .history-item.active .history-item-title { color: var(--accent); font-weight: 500; }

  .history-delete {
    background: none;
    border: none;
    color: var(--fg-tertiary);
    cursor: pointer;
    font-size: 11px;
    padding: 2px 4px;
    border-radius: 3px;
    opacity: 0;
    transition: opacity var(--transition);
  }

  .history-item:hover .history-delete { opacity: 1; }
  .history-delete:hover { background: #dc262622; color: #dc2626; }

  .chat-container {
    flex: 1;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .chat-body {
    flex: 1;
    display: flex;
    overflow: hidden;
  }

  .chat-main {
    flex: 1;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    min-width: 0;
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

  .onboarding-card {
    display: flex;
    flex-direction: column;
    gap: 0;
    margin-top: 16px;
    background: var(--bg-surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: 4px 0;
    width: 100%;
    max-width: 360px;
  }

  .onboarding-step {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 16px;
    font-size: 14px;
    color: var(--fg);
  }

  .onboarding-step.dimmed {
    opacity: 0.4;
  }

  .onboarding-step.done {
    opacity: 0.6;
  }

  .step-num {
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: var(--accent);
    color: white;
    font-size: 12px;
    font-weight: 600;
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .step-check {
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: #22c55e;
    color: white;
    font-size: 13px;
    font-weight: 600;
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .step-text {
    flex: 1;
    font-weight: 500;
  }

  .step-action {
    padding: 5px 14px;
    border-radius: var(--radius-sm);
    background: var(--accent);
    color: white;
    font-size: 12px;
    font-weight: 500;
    white-space: nowrap;
  }

  .step-action:hover {
    background: var(--accent-hover);
  }

  .engine-fail-hint {
    margin-top: 8px;
    font-size: 12px;
    color: #ef4444;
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
    resize: none;
    max-height: 150px;
    line-height: 1.5;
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
    line-height: 1.7;
    font-size: 14px;
  }

  .msg-text :global(.inline-code) {
    padding: 1px 5px;
    background: var(--bg-surface-hover);
    border-radius: 3px;
    font-family: "JetBrains Mono", monospace;
    font-size: 12px;
  }

  .msg-text :global(a) {
    color: var(--accent);
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  .msg-text :global(a:hover) {
    opacity: 0.8;
  }

  .msg-text :global(.md-ul),
  .msg-text :global(.md-ol) {
    display: list-item;
    margin-left: 20px;
  }

  .msg-text :global(.md-ul) { list-style-type: disc; }
  .msg-text :global(.md-ol) { list-style-type: decimal; }

  .msg-text :global(.md-h2) {
    display: block;
    font-size: 15px;
    margin: 8px 0 4px;
  }

  .msg-text :global(.md-h3) {
    display: block;
    font-size: 14px;
    margin: 6px 0 2px;
  }

  @keyframes pulse {
    0%, 100% { opacity: 1; }
    50% { opacity: 0.5; }
  }
</style>
