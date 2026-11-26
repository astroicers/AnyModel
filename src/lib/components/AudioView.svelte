<script lang="ts">
  import Icon from "./Icon.svelte";

  let activeTab = $state<"separate" | "transcribe">("separate");
  let inputFile = $state("");
  let processing = $state(false);
  let progress = $state(0);

  const stemOptions = [
    { id: "vocals", label: "人聲", checked: true },
    { id: "drums", label: "鼓", checked: true },
    { id: "bass", label: "貝斯", checked: true },
    { id: "other", label: "其他", checked: true },
  ];

  let stems = $state(stemOptions.map((s) => ({ ...s })));

  async function processAudio() {
    if (!inputFile.trim()) return;
    processing = true;
    progress = 0;

    // TODO: connect to Demucs pipeline
    const interval = setInterval(() => {
      progress += 3;
      if (progress >= 100) {
        clearInterval(interval);
        processing = false;
      }
    }, 150);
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

  <div class="audio-content">
    {#if activeTab === "separate"}
      <div class="tool-panel">
        <div class="tool-info">
          <span class="pipeline-badge">Demucs</span>
          <p>將音樂分離為人聲、鼓、貝斯和其他樂器軌道</p>
        </div>

        <div class="control-group">
          <label class="control-label" for="a-input">音訊檔案</label>
          <input
            id="a-input"
            type="text"
            bind:value={inputFile}
            placeholder="C:\music\song.mp3"
            class="file-input"
          />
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

        <button class="btn-process" onclick={processAudio} disabled={!inputFile.trim() || processing}>
          {#if processing}
            處理中... {progress}%
          {:else}
            開始分離
          {/if}
        </button>

        {#if processing}
          <div class="progress-bar">
            <div class="progress-fill" style="width: {progress}%"></div>
          </div>
        {/if}
      </div>

      <div class="result-panel">
        <div class="result-empty">
          <div class="result-icon"><Icon name="waveform" size={48} /></div>
          <p>選擇音訊檔案並開始分離</p>
          <span class="hint">支援 MP3、WAV、FLAC、OGG 格式</span>
        </div>
      </div>
    {:else}
      <div class="tool-panel">
        <div class="tool-info">
          <span class="pipeline-badge">Wav2Vec2</span>
          <p>將語音轉換為文字（離線處理）</p>
        </div>

        <div class="control-group">
          <label class="control-label" for="t-input">音訊檔案</label>
          <input
            id="t-input"
            type="text"
            bind:value={inputFile}
            placeholder="C:\recordings\meeting.wav"
            class="file-input"
          />
        </div>

        <button class="btn-process" onclick={processAudio} disabled={!inputFile.trim() || processing}>
          {#if processing}
            辨識中... {progress}%
          {:else}
            開始辨識
          {/if}
        </button>

        {#if processing}
          <div class="progress-bar">
            <div class="progress-fill" style="width: {progress}%"></div>
          </div>
        {/if}
      </div>

      <div class="result-panel">
        <div class="result-empty">
          <div class="result-icon"><Icon name="mic" size={48} /></div>
          <p>辨識結果將顯示在這裡</p>
          <span class="hint">支援中文和英文語音</span>
        </div>
      </div>
    {/if}
  </div>
</div>

<style>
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

  .file-input {
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg-surface);
    color: var(--fg);
    font-size: 13px;
    font-family: "JetBrains Mono", monospace;
    outline: none;
    transition: border-color var(--transition);
  }

  .file-input:focus {
    border-color: var(--accent);
  }

  .file-input::placeholder {
    color: var(--fg-tertiary);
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

  .result-panel {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    min-width: 0;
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
</style>
