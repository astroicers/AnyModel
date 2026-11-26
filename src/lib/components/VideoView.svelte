<script lang="ts">
  import { isEngineRunning } from "../stores/engine";
  import Icon from "./Icon.svelte";

  let prompt = $state("");
  let negativePrompt = $state("");
  let resolution = $state("720p");
  let duration = $state(4);
  let steps = $state(30);
  let generating = $state(false);
  let progress = $state(0);

  const resolutions = [
    { value: "480p", label: "480p (854x480)" },
    { value: "720p", label: "720p (1280x720)" },
    { value: "1080p", label: "1080p (1920x1080)" },
  ];

  async function generate() {
    if (!prompt.trim()) return;
    generating = true;
    progress = 0;

    // TODO: connect to Wan model pipeline
    const interval = setInterval(() => {
      progress += 2;
      if (progress >= 100) {
        clearInterval(interval);
        generating = false;
      }
    }, 200);
  }
</script>

<div class="video-page">
  <header class="page-header">
    <h2>影片生成</h2>
    <span class="pipeline-badge">Wan Model</span>
  </header>

  <div class="video-layout">
    <div class="video-controls">
      <div class="control-group">
        <label class="control-label" for="v-prompt">提示詞</label>
        <textarea
          id="v-prompt"
          bind:value={prompt}
          placeholder="描述你想生成的影片內容..."
          class="prompt-textarea"
          rows="4"
        ></textarea>
      </div>

      <div class="control-group">
        <label class="control-label" for="v-neg">反向提示詞</label>
        <textarea
          id="v-neg"
          bind:value={negativePrompt}
          placeholder="描述你不想出現的內容（選填）"
          class="prompt-textarea small"
          rows="2"
        ></textarea>
      </div>

      <div class="control-row">
        <div class="control-group">
          <label class="control-label" for="v-res">解析度</label>
          <select id="v-res" bind:value={resolution} class="select-input">
            {#each resolutions as r}
              <option value={r.value}>{r.label}</option>
            {/each}
          </select>
        </div>
        <div class="control-group">
          <label class="control-label" for="v-dur">時長（秒）</label>
          <input id="v-dur" type="number" bind:value={duration} min="1" max="30" class="number-input" />
        </div>
        <div class="control-group">
          <label class="control-label" for="v-steps">步數</label>
          <input id="v-steps" type="number" bind:value={steps} min="10" max="100" class="number-input" />
        </div>
      </div>

      <button class="btn-generate" onclick={generate} disabled={!prompt.trim() || generating}>
        {#if generating}
          生成中... {progress}%
        {:else}
          開始生成
        {/if}
      </button>

      {#if generating}
        <div class="progress-bar">
          <div class="progress-fill" style="width: {progress}%"></div>
        </div>
      {/if}
    </div>

    <div class="video-preview">
      {#if !$isEngineRunning}
        <div class="preview-empty">
          <div class="preview-icon"><Icon name="video" size={48} /></div>
          <p>影片生成需要先啟動 Wan 模型 pipeline</p>
          <span class="hint">到「模型」頁面下載並配置 Wan model</span>
        </div>
      {:else}
        <div class="preview-empty">
          <div class="preview-icon"><Icon name="image" size={48} /></div>
          <p>輸入提示詞開始生成</p>
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  .video-page {
    flex: 1;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .page-header {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 20px 24px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .page-header h2 {
    font-size: 18px;
    font-weight: 600;
  }

  .pipeline-badge {
    font-size: 11px;
    padding: 3px 8px;
    background: var(--accent-subtle);
    color: var(--accent);
    border-radius: 100px;
    font-weight: 500;
  }

  .video-layout {
    flex: 1;
    display: flex;
    overflow: hidden;
  }

  .video-controls {
    width: 380px;
    min-width: 380px;
    padding: 20px;
    overflow-y: auto;
    border-right: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 16px;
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

  .prompt-textarea {
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg-surface);
    color: var(--fg);
    font-size: 13px;
    font-family: inherit;
    resize: vertical;
    outline: none;
    transition: border-color var(--transition);
  }

  .prompt-textarea:focus {
    border-color: var(--accent);
  }

  .prompt-textarea::placeholder {
    color: var(--fg-tertiary);
  }

  .prompt-textarea.small {
    font-size: 12px;
  }

  .control-row {
    display: flex;
    gap: 12px;
  }

  .control-row .control-group {
    flex: 1;
  }

  .select-input,
  .number-input {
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

  .select-input:focus,
  .number-input:focus {
    border-color: var(--accent);
  }

  .btn-generate {
    padding: 12px;
    background: var(--accent);
    color: white;
    border-radius: var(--radius-sm);
    font-size: 14px;
    font-weight: 600;
    transition: background var(--transition);
  }

  .btn-generate:hover:not(:disabled) {
    background: var(--accent-hover);
  }

  .btn-generate:disabled {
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
    transition: width 200ms ease;
  }

  .video-preview {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    min-width: 0;
  }

  .preview-empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    text-align: center;
    color: var(--fg-secondary);
    padding: 40px;
  }

  .preview-icon {
    color: var(--accent);
    opacity: 0.6;
  }

  .preview-empty p {
    font-size: 14px;
  }

  .hint {
    font-size: 12px;
    color: var(--fg-tertiary);
  }
</style>
