<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { open } from "@tauri-apps/plugin-dialog";
  import * as api from "../api";
  import Icon from "./Icon.svelte";
  import PythonSetupButton from "./PythonSetupButton.svelte";
  import { pythonEnvStore, pythonLoading, refreshPython } from "../stores/python";

  const requiredPackages = ["torch", "demucs", "openai-whisper"];

  let activeTab = $state<"separate" | "transcribe">("separate");
  let inputFile = $state("");
  let processing = $state(false);
  let progress = $state(0);
  let statusMessage = $state("");
  let errorMessage = $state("");

  // Demucs state
  const stemOptions = [
    { id: "vocals", label: "人聲", checked: true },
    { id: "drums", label: "鼓", checked: true },
    { id: "bass", label: "貝斯", checked: true },
    { id: "other", label: "其他", checked: true },
  ];
  let stems = $state(stemOptions.map((s) => ({ ...s })));
  let separationOutputs = $state<Record<string, string>>({});

  // Transcribe state
  let transcribeModel = $state("base");
  let transcriptText = $state("");
  let transcriptSegments = $state<{ start: number; end: number; text: string }[]>([]);
  let transcribeCompleted = $state(0);

  const isTauri = typeof window !== "undefined" && !!(window as any).__TAURI_INTERNALS__;

  async function pickFile() {
    if (!isTauri) return;
    const selected = await open({
      title: "選擇音訊檔案",
      filters: [{ name: "Audio", extensions: ["mp3", "wav", "flac", "ogg", "m4a"] }],
      multiple: false,
    });
    if (selected) inputFile = selected as string;
  }

  async function processDemucs() {
    if (!inputFile.trim() || processing) return;
    processing = true;
    progress = 0;
    statusMessage = "準備中...";
    errorMessage = "";
    separationOutputs = {};

    const selectedStems = stems.filter((s) => s.checked).map((s) => s.id);
    const outputDir = inputFile.replace(/\.[^.]+$/, "_stems");

    const unlisten = await listen<{ progress?: number; message?: string }>(
      "pipeline-progress",
      (event) => {
        if (event.payload.progress != null) progress = event.payload.progress;
        if (event.payload.message) statusMessage = event.payload.message;
      },
    );

    try {
      const result = await api.runDemucs(inputFile, outputDir, selectedStems);
      const outputs = (result as { outputs?: Record<string, string> }).outputs;
      if (outputs) separationOutputs = outputs;
      statusMessage = "分離完成";
      progress = 100;
    } catch (err) {
      errorMessage = String(err);
      statusMessage = "";
    } finally {
      processing = false;
      unlisten();
    }
  }

  async function processTranscribe() {
    if (!inputFile.trim() || processing) return;
    processing = true;
    progress = 0;
    statusMessage = "準備中...";
    errorMessage = "";
    transcriptText = "";
    transcriptSegments = [];
    transcribeCompleted = 0;

    const unlisten = await listen<{ progress?: number; message?: string }>(
      "pipeline-progress",
      (event) => {
        if (event.payload.progress != null) progress = event.payload.progress;
        if (event.payload.message) statusMessage = event.payload.message;
      },
    );

    try {
      const result = await api.runTranscribe(inputFile, transcribeModel);
      const data = result as { text?: string; segments?: { start: number; end: number; text: string }[] };
      transcriptText = data.text ?? "";
      transcriptSegments = data.segments ?? [];
      transcribeCompleted++;
      statusMessage = "辨識完成";
      progress = 100;
    } catch (err) {
      errorMessage = String(err);
      statusMessage = "";
    } finally {
      processing = false;
      unlisten();
    }
  }

  function formatTime(sec: number): string {
    const m = Math.floor(sec / 60);
    const s = Math.floor(sec % 60);
    return `${m}:${s.toString().padStart(2, "0")}`;
  }
</script>

<div class="audio-page">
  <header class="page-header">
    <h2>音訊處理</h2>
    <div class="tab-bar">
      <button
        class="tab"
        class:active={activeTab === "separate"}
        onclick={() => (activeTab = "separate")}
      >
        音源分離
      </button>
      <button
        class="tab"
        class:active={activeTab === "transcribe"}
        onclick={() => (activeTab = "transcribe")}
      >
        語音辨識
      </button>
    </div>
  </header>

  {#if $pythonLoading}
    <div class="gate-screen">
      <div class="gate-spinner"></div>
      <p class="gate-msg">正在檢查環境...</p>
    </div>
  {:else if !$pythonEnvStore?.python_found || !$pythonEnvStore?.venv_exists || !requiredPackages.every(p => $pythonEnvStore?.installed_packages?.some(ip => ip.startsWith(p)))}
    <div class="gate-screen">
      <div class="gate-icon"><Icon name="waveform" size={48} /></div>
      <h3 class="gate-title">需要設定環境才能使用音訊處理</h3>
      <p class="gate-desc">音源分離使用 Demucs，語音辨識使用 Whisper，兩者都需要 Python 環境。</p>
      <div class="gate-checklist">
        <div class="gate-item" class:ok={$pythonEnvStore?.python_found}>
          <span class="gate-status">{$pythonEnvStore?.python_found ? '✓' : '✗'}</span>
          <span>Python {$pythonEnvStore?.python_found ? $pythonEnvStore.python_version : '未安裝'}</span>
        </div>
        <div class="gate-item" class:ok={$pythonEnvStore?.venv_exists}>
          <span class="gate-status">{$pythonEnvStore?.venv_exists ? '✓' : '✗'}</span>
          <span>Python 執行環境</span>
        </div>
        {#each requiredPackages as pkg}
          <div class="gate-item" class:ok={$pythonEnvStore?.installed_packages?.some(ip => ip.startsWith(pkg))}>
            <span class="gate-status">{$pythonEnvStore?.installed_packages?.some(ip => ip.startsWith(pkg)) ? '✓' : '✗'}</span>
            <span>{pkg}</span>
          </div>
        {/each}
      </div>
      <div class="gate-actions">
        <PythonSetupButton packages={requiredPackages} />
        <button class="gate-btn" onclick={() => refreshPython()}>重新檢查</button>
      </div>
    </div>
  {:else}
  <div class="audio-content">
    {#if activeTab === "separate"}
      <div class="tool-panel">
        <div class="tool-info">
          <span class="pipeline-badge">Demucs</span>
          <p>將音樂分離為人聲、鼓、貝斯和其他樂器軌道</p>
        </div>

        <div class="control-group">
          <label class="control-label" for="a-input">音訊檔案</label>
          <div class="file-row">
            <input
              id="a-input"
              type="text"
              bind:value={inputFile}
              placeholder="C:\music\song.mp3"
              class="file-input"
            />
            <button class="btn-browse" onclick={pickFile}>瀏覽</button>
          </div>
        </div>

        <div class="control-group">
          <span class="control-label">輸出軌道</span>
          <div class="stem-grid">
            {#each stems as stem, i}
              <label class="stem-toggle">
                <input type="checkbox" bind:checked={stems[i].checked} />
                <span class="stem-label">{stem.label}</span>
              </label>
            {/each}
          </div>
        </div>

        <button class="btn-process" onclick={processDemucs} disabled={!inputFile.trim() || processing}>
          {#if processing}
            {statusMessage || "處理中..."} {progress}%
          {:else}
            開始分離
          {/if}
        </button>

        {#if processing}
          <div class="progress-bar">
            <div class="progress-fill" style="width: {progress}%"></div>
          </div>
        {/if}

        {#if errorMessage}
          <div class="error-box">{errorMessage}</div>
        {/if}
      </div>

      <div class="result-panel">
        {#if Object.keys(separationOutputs).length > 0}
          <div class="result-list">
            <h3>分離結果</h3>
            {#each Object.entries(separationOutputs) as [stem, path]}
              <div class="result-item">
                <Icon name="waveform" size={16} />
                <span class="stem-name">{stem}</span>
                <span class="stem-path">{path}</span>
              </div>
            {/each}
          </div>
        {:else}
          <div class="result-empty">
            <div class="result-icon"><Icon name="waveform" size={48} /></div>
            <p>選擇音訊檔案並開始分離</p>
            <span class="hint">支援 MP3、WAV、FLAC、OGG 格式</span>
          </div>
        {/if}
      </div>
    {:else}
      <div class="tool-panel">
        <div class="tool-info">
          <span class="pipeline-badge">Whisper</span>
          <p>將語音轉換為文字（離線處理）</p>
        </div>

        <div class="control-group">
          <label class="control-label" for="t-input">音訊檔案</label>
          <div class="file-row">
            <input
              id="t-input"
              type="text"
              bind:value={inputFile}
              placeholder="C:\recordings\meeting.wav"
              class="file-input"
            />
            <button class="btn-browse" onclick={pickFile}>瀏覽</button>
          </div>
        </div>

        <div class="control-group">
          <label class="control-label" for="t-model">模型大小</label>
          <select id="t-model" bind:value={transcribeModel} class="select-input">
            <option value="tiny">tiny (快速)</option>
            <option value="base">base (平衡)</option>
            <option value="small">small (較準確)</option>
            <option value="medium">medium (高準確)</option>
          </select>
        </div>

        <button class="btn-process" onclick={processTranscribe} disabled={!inputFile.trim() || processing}>
          {#if processing}
            {statusMessage || "辨識中..."} {progress}%
          {:else}
            開始辨識
          {/if}
        </button>

        {#if processing}
          <div class="progress-bar">
            <div class="progress-fill" style="width: {progress}%"></div>
          </div>
        {/if}

        {#if errorMessage}
          <div class="error-box">{errorMessage}</div>
        {/if}
      </div>

      <div class="result-panel">
        {#if transcriptText}
          <div class="transcript-result">
            <h3>辨識結果</h3>
            <div class="transcript-text">{transcriptText}</div>
            {#if transcriptSegments.length > 0}
              <div class="segments">
                {#each transcriptSegments as seg}
                  <div class="segment">
                    <span class="seg-time">{formatTime(seg.start)}</span>
                    <span class="seg-text">{seg.text}</span>
                  </div>
                {/each}
              </div>
            {/if}
          </div>
        {:else if transcribeCompleted > 0}
          <div class="transcript-result">
            <h3>辨識結果</h3>
            <p class="no-speech">未偵測到語音內容</p>
          </div>
        {:else}
          <div class="result-empty">
            <div class="result-icon"><Icon name="mic" size={48} /></div>
            <p>辨識結果將顯示在這裡</p>
            <span class="hint">支援中文和英文語音</span>
          </div>
        {/if}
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
  .gate-item.ok { color: var(--fg-secondary); }
  .gate-status { font-weight: 700; width: 16px; text-align: center; }
  .gate-item.ok .gate-status { color: #22c55e; }
  .gate-item:not(.ok) .gate-status { color: #ef4444; }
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
  .gate-spinner {
    width: 32px; height: 32px;
    border: 3px solid var(--border-subtle);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: gate-spin 0.8s linear infinite;
  }
  .gate-msg { font-size: 13px; color: var(--fg-tertiary); }
  @keyframes gate-spin { to { transform: rotate(360deg); } }

  .audio-page {
    flex: 1;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .page-header {
    display: flex;
    align-items: center;
    gap: 24px;
    padding: 20px 24px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .page-header h2 {
    font-size: 18px;
    font-weight: 600;
  }

  .tab-bar {
    display: flex;
    gap: 2px;
    background: var(--bg-surface-hover);
    padding: 3px;
    border-radius: var(--radius-sm);
  }

  .tab {
    padding: 6px 14px;
    font-size: 13px;
    font-weight: 500;
    border-radius: 4px;
    color: var(--fg-secondary);
    transition: all var(--transition);
  }

  .tab.active {
    background: var(--bg-surface);
    color: var(--fg);
    box-shadow: var(--shadow-sm);
  }

  .audio-content {
    flex: 1;
    display: flex;
    overflow: hidden;
  }

  .tool-panel {
    width: 380px;
    min-width: 380px;
    padding: 20px;
    overflow-y: auto;
    border-right: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .tool-info {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .pipeline-badge {
    font-size: 11px;
    padding: 3px 8px;
    background: var(--accent-subtle);
    color: var(--accent);
    border-radius: 100px;
    font-weight: 500;
    align-self: flex-start;
  }

  .tool-info p {
    font-size: 13px;
    color: var(--fg-secondary);
    line-height: 1.5;
  }

  .control-group {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .control-label {
    font-size: 12px;
    font-weight: 600;
    color: var(--fg-secondary);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .file-row {
    display: flex;
    gap: 8px;
  }

  .file-input {
    flex: 1;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg-surface);
    color: var(--fg);
    font-size: 13px;
    font-family: "JetBrains Mono", monospace;
    outline: none;
    transition: border-color var(--transition);
    min-width: 0;
  }

  .file-input:focus {
    border-color: var(--accent);
  }

  .file-input::placeholder {
    color: var(--fg-tertiary);
  }

  .btn-browse {
    padding: 8px 14px;
    background: var(--bg-surface);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    color: var(--fg-secondary);
    font-size: 13px;
    font-weight: 500;
    white-space: nowrap;
    transition: all var(--transition);
  }

  .btn-browse:hover {
    background: var(--bg-surface-hover);
    color: var(--fg);
  }

  .select-input {
    padding: 8px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg-surface);
    color: var(--fg);
    font-size: 13px;
    font-family: inherit;
    outline: none;
    transition: border-color var(--transition);
  }

  .select-input:focus {
    border-color: var(--accent);
  }

  .stem-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }

  .stem-toggle {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    cursor: pointer;
    transition: border-color var(--transition);
  }

  .stem-toggle:hover {
    border-color: var(--border);
  }

  .stem-toggle input {
    accent-color: var(--accent);
  }

  .stem-label {
    font-size: 13px;
  }

  .btn-process {
    padding: 12px;
    background: var(--accent);
    color: white;
    border-radius: var(--radius-sm);
    font-size: 14px;
    font-weight: 600;
    transition: background var(--transition);
  }

  .btn-process:hover:not(:disabled) {
    background: var(--accent-hover);
  }

  .btn-process:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .progress-bar {
    height: 4px;
    background: var(--bg-surface-hover);
    border-radius: 2px;
    overflow: hidden;
  }

  .progress-fill {
    height: 100%;
    background: var(--accent);
    border-radius: 2px;
    transition: width 150ms ease;
  }

  .error-box {
    padding: 10px 12px;
    background: #fef2f2;
    border: 1px solid #fecaca;
    border-radius: var(--radius-sm);
    color: #dc2626;
    font-size: 12px;
    line-height: 1.5;
  }

  @media (prefers-color-scheme: dark) {
    :global(:root:not([data-theme="light"])) .error-box {
      background: #450a0a;
      border-color: #7f1d1d;
      color: #fca5a5;
    }
  }

  :global(:root[data-theme="dark"]) .error-box {
    background: #450a0a;
    border-color: #7f1d1d;
    color: #fca5a5;
  }

  .result-panel {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    min-width: 0;
    overflow-y: auto;
  }

  .result-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    text-align: center;
    color: var(--fg-secondary);
  }

  .result-icon {
    color: var(--accent);
    opacity: 0.6;
  }

  .result-empty p {
    font-size: 14px;
  }

  .hint {
    font-size: 12px;
    color: var(--fg-tertiary);
  }

  .result-list,
  .transcript-result {
    width: 100%;
    max-width: 600px;
    padding: 24px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    align-self: flex-start;
  }

  .result-list h3,
  .transcript-result h3 {
    font-size: 15px;
    font-weight: 600;
  }

  .result-item {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
  }

  .stem-name {
    font-weight: 600;
    font-size: 13px;
    min-width: 60px;
  }

  .stem-path {
    font-size: 11px;
    color: var(--fg-tertiary);
    font-family: "JetBrains Mono", monospace;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .transcript-text {
    padding: 16px;
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    font-size: 14px;
    line-height: 1.8;
    white-space: pre-wrap;
    word-break: break-word;
  }

  .segments {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: 400px;
    overflow-y: auto;
  }

  .segment {
    display: flex;
    gap: 10px;
    padding: 6px 10px;
    font-size: 12px;
    border-radius: var(--radius-sm);
  }

  .segment:hover {
    background: var(--bg-surface-hover);
  }

  .seg-time {
    color: var(--accent);
    font-family: "JetBrains Mono", monospace;
    font-size: 11px;
    min-width: 48px;
  }

  .seg-text {
    color: var(--fg-secondary);
    line-height: 1.5;
  }

  .no-speech {
    font-size: 14px;
    color: var(--fg-tertiary);
    padding: 16px;
    text-align: center;
  }
</style>
