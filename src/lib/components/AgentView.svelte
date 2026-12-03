<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { engineStatus, isEngineRunning } from "../stores/engine";
  import * as api from "../api";
  import Icon from "./Icon.svelte";
  import { activeView } from "../stores/navigation";

  let workingDir = $state("");
  let taskInput = $state("");
  let isRunning = $state(false);
  let steps = $state<{ id: number; description: string; status: "pending" | "running" | "done" | "error"; output: string }[]>([]);
  let files = $state<{ name: string; is_dir: boolean; size: number }[]>([]);
  let selectedFile = $state("");
  let fileContent = $state("");
  let chatLog = $state<{ role: "system" | "user" | "agent"; content: string }[]>([]);

  async function pickFolder() {
    const selected = await open({ title: "選擇工作資料夾", directory: true });
    if (selected) {
      workingDir = selected as string;
      await refreshFiles();
    }
  }

  async function refreshFiles() {
    if (!workingDir) return;
    try {
      files = await api.agentListDir(workingDir);
      files.sort((a, b) => {
        if (a.is_dir !== b.is_dir) return a.is_dir ? -1 : 1;
        return a.name.localeCompare(b.name);
      });
    } catch (e) {
      files = [];
    }
  }

  async function openFile(name: string) {
    if (!workingDir) return;
    const sep = workingDir.includes("/") ? "/" : "\\";
    const path = `${workingDir}${sep}${name}`;
    try {
      fileContent = await api.agentReadFile(path);
      selectedFile = name;
    } catch (e) {
      fileContent = `讀取失敗: ${e}`;
      selectedFile = name;
    }
  }

  async function startAgent() {
    if (!taskInput.trim() || !workingDir || isRunning) return;
    if (!$isEngineRunning) {
      chatLog = [...chatLog, { role: "system", content: "請先啟動推理引擎。" }];
      return;
    }

    isRunning = true;
    chatLog = [{ role: "user", content: taskInput }];
    steps = [];

    try {
      const plan = await generatePlan(taskInput);
      chatLog = [...chatLog, { role: "agent", content: `📋 已生成計畫（${plan.length} 步）` }];

      for (let i = 0; i < plan.length; i++) {
        const step = plan[i];
        steps[i] = { id: i, description: step.description, status: "running", output: "" };
        steps = [...steps];

        chatLog = [...chatLog, { role: "agent", content: `▶ 步驟 ${i + 1}: ${step.description}` }];

        try {
          if (step.type === "script") {
            const result = await api.agentRunScript(workingDir, step.code, step.language || "python");
            steps[i].output = result.stdout || result.stderr || "(無輸出)";
            steps[i].status = result.success ? "done" : "error";
            if (result.stdout) {
              chatLog = [...chatLog, { role: "agent", content: `✅ ${result.stdout.slice(0, 200)}` }];
            }
            if (!result.success) {
              chatLog = [...chatLog, { role: "agent", content: `❌ 錯誤: ${result.stderr.slice(0, 200)}` }];
            }
          } else if (step.type === "read") {
            const content = await api.agentReadFile(step.path);
            steps[i].output = content.slice(0, 500);
            steps[i].status = "done";
            chatLog = [...chatLog, { role: "agent", content: `📖 已讀取 ${step.path}` }];
          } else if (step.type === "write") {
            await api.agentWriteFile(step.path, step.content);
            steps[i].output = "已寫入";
            steps[i].status = "done";
            chatLog = [...chatLog, { role: "agent", content: `📝 已寫入 ${step.path}` }];
          }
        } catch (e) {
          steps[i].output = String(e);
          steps[i].status = "error";
          chatLog = [...chatLog, { role: "agent", content: `❌ ${e}` }];
        }
        steps = [...steps];
      }

      chatLog = [...chatLog, { role: "agent", content: "✅ 任務完成" }];
      await refreshFiles();
    } catch (e) {
      chatLog = [...chatLog, { role: "system", content: `錯誤: ${e}` }];
    } finally {
      isRunning = false;
    }
  }

  async function generatePlan(task: string): Promise<{ type: string; description: string; code: string; language: string; path: string; content: string }[]> {
    const apiBase = `http://127.0.0.1:${$engineStatus.port || 7860}/v1`;
    const systemPrompt = `You are AnyModel Agent. You receive a task and a working directory. Generate a plan as a JSON array of steps. Each step has:
- type: "script" | "read" | "write"
- description: human-readable description in Traditional Chinese
- For script: code (string), language ("python" or "powershell")
- For read: path (string)
- For write: path (string), content (string)
Working directory: ${workingDir}
Reply ONLY with the JSON array, no markdown fences.`;

    const res = await fetch(`${apiBase}/chat/completions`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        messages: [
          { role: "system", content: systemPrompt },
          { role: "user", content: task },
        ],
        temperature: 0.3,
        max_tokens: 2048,
      }),
    });

    if (!res.ok) throw new Error(`LLM 回應失敗: ${res.status}`);
    const data = await res.json();
    const content = data.choices?.[0]?.message?.content || "[]";

    let parsed: unknown;
    const arrayMatch = content.match(/\[[\s\S]*\]/);
    if (arrayMatch) {
      parsed = JSON.parse(arrayMatch[0]);
    } else {
      const objMatch = content.match(/\{[\s\S]*\}/);
      if (objMatch) {
        parsed = [JSON.parse(objMatch[0])];
      } else {
        throw new Error("模型未回傳有效計畫");
      }
    }
    const steps = Array.isArray(parsed) ? parsed : [parsed];
    return steps.map((s: Record<string, string>) => ({
      type: s.type || "write",
      description: s.description || s.desc || "執行步驟",
      code: s.code || "",
      language: s.language || "powershell",
      path: s.path || "",
      content: s.content || "",
    }));
  }

  function formatSize(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1048576) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / 1048576).toFixed(1)} MB`;
  }
</script>

<div class="agent-page">
  <header class="page-header">
    <h2>本地 Agent</h2>
    <span class="experimental-badge">實驗性</span>
    <span class="header-hint">指定工作目錄，讓 AI 自動規劃並執行任務</span>
  </header>

  {#if !$isEngineRunning}
    <div class="gate-screen">
      <div class="gate-icon"><Icon name="robot" size={48} /></div>
      <h3 class="gate-title">需要啟動推理引擎</h3>
      <p class="gate-desc">Agent 需要本地 LLM 引擎來規劃和執行任務。請先載入模型並啟動引擎。</p>
      <div class="gate-checklist">
        <div class="gate-item">
          <span class="gate-status" style="color: #ef4444; font-weight: 700;">✗</span>
          <span>推理引擎未啟動</span>
        </div>
      </div>
      <div class="gate-actions">
        <button class="gate-btn primary" onclick={() => activeView.set("models")}>前往模型管理</button>
      </div>
    </div>
  {:else}

  <div class="agent-layout">
    <div class="agent-sidebar">
      <div class="folder-picker">
        <button class="pick-btn" onclick={pickFolder}>
          {workingDir || "選擇工作資料夾"}
        </button>
      </div>

      {#if workingDir}
        <div class="file-list">
          {#each files as f}
            <button
              class="file-item"
              class:active={selectedFile === f.name}
              class:dir={f.is_dir}
              onclick={() => !f.is_dir && openFile(f.name)}
            >
              <span class="file-icon">{f.is_dir ? "📁" : "📄"}</span>
              <span class="file-name">{f.name}</span>
              {#if !f.is_dir}
                <span class="file-size">{formatSize(f.size)}</span>
              {/if}
            </button>
          {/each}
        </div>
      {/if}
    </div>

    <div class="agent-main">
      <div class="chat-area">
        {#if chatLog.length === 0}
          <div class="empty-state">
            <Icon name="robot" size={48} />
            <p>選擇工作資料夾後，輸入任務讓 Agent 自動執行</p>
          </div>
        {:else}
          {#each chatLog as msg}
            <div class="chat-msg {msg.role}">
              <span class="msg-label">
                {msg.role === "user" ? "你" : msg.role === "agent" ? "Agent" : "系統"}
              </span>
              <span class="msg-content">{msg.content}</span>
            </div>
          {/each}
        {/if}
      </div>

      {#if steps.length > 0}
        <div class="steps-panel">
          <h3>執行計畫</h3>
          {#each steps as step}
            <div class="step-item {step.status}">
              <span class="step-status">
                {step.status === "done" ? "✅" : step.status === "running" ? "⏳" : step.status === "error" ? "❌" : "⬜"}
              </span>
              <div class="step-info">
                <span class="step-desc">{step.description}</span>
                {#if step.output}
                  <pre class="step-output">{step.output}</pre>
                {/if}
              </div>
            </div>
          {/each}
        </div>
      {/if}

      <form class="task-input-area" onsubmit={(e) => { e.preventDefault(); startAgent(); }}>
        <input
          type="text"
          bind:value={taskInput}
          placeholder={workingDir ? "輸入任務指令，例如：分析這個專案的結構" : "請先選擇工作資料夾"}
          class="task-input"
          disabled={isRunning || !workingDir}
        />
        <button type="submit" class="run-btn" disabled={isRunning || !workingDir || !taskInput.trim()}>
          {isRunning ? "執行中..." : "執行"}
        </button>
      </form>
    </div>

    {#if selectedFile}
      <div class="file-preview">
        <div class="preview-header">
          <span>{selectedFile}</span>
          <button onclick={() => { selectedFile = ""; fileContent = ""; }}>✕</button>
        </div>
        <pre class="preview-content">{fileContent}</pre>
      </div>
    {/if}
  </div>
  {/if}
</div>

<style>
  .gate-screen {
    flex: 1; display: flex; flex-direction: column;
    align-items: center; justify-content: center; gap: 16px;
    padding: 40px 24px; text-align: center;
  }
  .gate-icon { color: var(--accent); opacity: 0.5; }
  .gate-title { font-size: 16px; font-weight: 600; color: var(--fg); }
  .gate-desc { font-size: 13px; color: var(--fg-secondary); max-width: 400px; line-height: 1.6; }
  .gate-checklist {
    display: flex; flex-direction: column; gap: 8px;
    background: var(--bg-surface); border: 1px solid var(--border-subtle);
    border-radius: var(--radius); padding: 16px 20px; min-width: 280px;
    text-align: left;
  }
  .gate-item {
    display: flex; align-items: center; gap: 10px;
    font-size: 13px; color: var(--fg-tertiary);
  }
  .gate-actions { display: flex; gap: 8px; margin-top: 8px; }
  .gate-btn {
    padding: 8px 20px; border-radius: var(--radius-sm);
    font-size: 13px; font-weight: 500;
    border: 1px solid var(--border); background: var(--bg-surface);
    color: var(--fg-secondary); cursor: pointer;
  }
  .gate-btn:hover { background: var(--bg-surface-hover); }
  .gate-btn.primary {
    background: var(--accent); color: white; border-color: var(--accent);
  }
  .gate-btn.primary:hover { background: var(--accent-hover); }

  .agent-page { flex: 1; display: flex; flex-direction: column; overflow: hidden; }

  .page-header {
    padding: 20px 24px;
    border-bottom: 1px solid var(--border-subtle);
    display: flex; align-items: baseline; gap: 12px;
  }
  .page-header h2 { font-size: 18px; font-weight: 600; }

  .experimental-badge {
    font-size: 11px;
    padding: 3px 8px;
    background: rgba(245, 158, 11, 0.1);
    color: #f59e0b;
    border-radius: 100px;
    font-weight: 500;
  }
  .header-hint { font-size: 12px; color: var(--fg-tertiary); }

  .agent-layout { flex: 1; display: flex; overflow: hidden; }

  .agent-sidebar {
    width: 240px; min-width: 200px;
    border-right: 1px solid var(--border-subtle);
    display: flex; flex-direction: column;
    overflow: hidden;
  }

  .folder-picker { padding: 12px; border-bottom: 1px solid var(--border-subtle); }
  .pick-btn {
    width: 100%; padding: 8px 12px;
    background: var(--bg-surface); border: 1px solid var(--border);
    border-radius: var(--radius-sm); font-size: 12px;
    color: var(--fg-secondary); text-align: left;
    white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
  }
  .pick-btn:hover { border-color: var(--accent); }

  .file-list { flex: 1; overflow-y: auto; padding: 4px; }
  .file-item {
    display: flex; align-items: center; gap: 6px;
    width: 100%; padding: 5px 8px;
    border-radius: var(--radius-sm); font-size: 12px;
    color: var(--fg-secondary); text-align: left;
  }
  .file-item:hover { background: var(--bg-surface-hover); }
  .file-item.active { background: var(--bg-surface); color: var(--fg); }
  .file-item.dir { color: var(--fg); font-weight: 500; }
  .file-icon { flex-shrink: 0; }
  .file-name { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .file-size { font-size: 10px; color: var(--fg-tertiary); flex-shrink: 0; }

  .agent-main {
    flex: 1; display: flex; flex-direction: column;
    overflow: hidden; min-width: 0;
  }

  .chat-area { flex: 1; overflow-y: auto; padding: 16px; display: flex; flex-direction: column; gap: 8px; }

  .empty-state {
    flex: 1; display: flex; flex-direction: column;
    align-items: center; justify-content: center;
    gap: 12px; color: var(--fg-tertiary); opacity: 0.4;
  }
  .empty-state p { font-size: 14px; text-align: center; }

  .chat-msg { display: flex; gap: 8px; padding: 6px 0; font-size: 13px; }
  .msg-label { font-weight: 600; flex-shrink: 0; min-width: 48px; }
  .chat-msg.user .msg-label { color: var(--accent); }
  .chat-msg.agent .msg-label { color: var(--fg); }
  .chat-msg.system .msg-label { color: var(--fg-tertiary); }
  .msg-content { color: var(--fg-secondary); line-height: 1.5; word-break: break-word; }

  .steps-panel {
    padding: 12px 16px; border-top: 1px solid var(--border-subtle);
    max-height: 200px; overflow-y: auto;
  }
  .steps-panel h3 { font-size: 12px; font-weight: 600; color: var(--fg-tertiary); margin-bottom: 8px; text-transform: uppercase; letter-spacing: 0.5px; }
  .step-item { display: flex; gap: 8px; padding: 4px 0; }
  .step-status { flex-shrink: 0; }
  .step-info { flex: 1; min-width: 0; }
  .step-desc { font-size: 12px; color: var(--fg-secondary); }
  .step-output {
    font-size: 11px; color: var(--fg-tertiary);
    background: var(--bg-surface); padding: 4px 8px;
    border-radius: var(--radius-sm); margin-top: 4px;
    max-height: 60px; overflow-y: auto;
    white-space: pre-wrap; word-break: break-all;
    font-family: "JetBrains Mono", monospace;
  }

  .task-input-area {
    display: flex; gap: 8px;
    padding: 12px 16px; border-top: 1px solid var(--border-subtle);
  }
  .task-input {
    flex: 1; padding: 8px 12px;
    border: 1px solid var(--border); border-radius: var(--radius-sm);
    background: var(--bg-surface); color: var(--fg);
    font-size: 13px; font-family: inherit; outline: none;
  }
  .task-input:focus { border-color: var(--accent); }
  .run-btn {
    padding: 8px 20px; background: var(--accent); color: white;
    border-radius: var(--radius-sm); font-size: 13px; font-weight: 600;
    white-space: nowrap;
  }
  .run-btn:hover:not(:disabled) { background: var(--accent-hover); }
  .run-btn:disabled { opacity: 0.5; cursor: default; }

  .file-preview {
    width: 320px; min-width: 280px;
    border-left: 1px solid var(--border-subtle);
    display: flex; flex-direction: column; overflow: hidden;
  }
  .preview-header {
    display: flex; justify-content: space-between; align-items: center;
    padding: 10px 12px; border-bottom: 1px solid var(--border-subtle);
    font-size: 12px; font-weight: 600;
  }
  .preview-header button {
    width: 24px; height: 24px; border-radius: var(--radius-sm);
    display: flex; align-items: center; justify-content: center;
    color: var(--fg-tertiary);
  }
  .preview-header button:hover { background: var(--bg-surface-hover); }
  .preview-content {
    flex: 1; overflow: auto; padding: 12px;
    font-size: 12px; font-family: "JetBrains Mono", monospace;
    color: var(--fg-secondary); white-space: pre-wrap; word-break: break-all;
  }
</style>
