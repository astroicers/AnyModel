<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import * as api from "../api";
  import Icon from "./Icon.svelte";
  import PythonSetupButton from "./PythonSetupButton.svelte";
  import { pythonEnvStore, pythonLoading, refreshPython } from "../stores/python";

  const requiredPackages = ["torch", "diffusers", "transformers", "accelerate", "imageio"];

  let prompt = $state("");
  let negativePrompt = $state("");
  let resolution = $state("480p");
  let duration = $state(2);
  let steps = $state(20);
  let model = $state("Wan-AI/Wan2.1-T2V-1.3B-Diffusers");
  let generating = $state(false);
  let progress = $state(0);
  let statusMessage = $state("");
  let errorMessage = $state("");
  let outputPath = $state("");

  const resolutions: Record<string, { w: number; h: number; label: string }> = {
    "480p": { w: 848, h: 480, label: "480p (848×480)" },
    "720p": { w: 1280, h: 720, label: "720p (1280×720)" },
    "1080p": { w: 1920, h: 1088, label: "1080p (1920×1088)" },
  };

  const models = [
    { id: "Wan-AI/Wan2.1-T2V-1.3B-Diffusers", name: "Wan 1.3B (輕量, ≤12GB)" },
    { id: "Wan-AI/Wan2.1-T2V-14B-Diffusers", name: "Wan 14B (完整, ≥24GB)" },
  ];

  const isTauri = typeof window !== "undefined" && !!(window as any).__TAURI_INTERNALS__;

  let videoOutputDir = $state("");

  $effect(() => {
    if (isTauri) {
      api.getDataPaths().then(p => { videoOutputDir = p.data_root + "\\Videos"; }).catch(() => {});
    }
  });

  async function generate() {
    if (!prompt.trim() || generating) return;

    const dir = videoOutputDir || "Videos";
    const ts = new Date().toISOString().replace(/[:.]/g, "-").slice(0, 19);
    const savePath = `${dir}\\anymodel_video_${ts}.mp4`;

    generating = true;
    progress = 0;
    statusMessage = "準備中...";
    errorMessage = "";
    outputPath = "";

    const res = resolutions[resolution] ?? resolutions["720p"];
    const numFrames = Math.max(4, duration * 4);

    const unlisten = await listen<{ progress?: number; message?: string }>(
      "pipeline-progress",
      (event) => {
        if (event.payload.progress != null) progress = event.payload.progress;
        if (event.payload.message) statusMessage = event.payload.message;
      },
    );

    try {
      const result = await api.runWanGenerate(
        prompt,
        savePath,
        steps,
        res.w,
        res.h,
        numFrames,
        negativePrompt,
        model,
      );
      outputPath = (result as { output?: string }).output ?? savePath;
      statusMessage = "生成完成";
      progress = 100;
    } catch (err) {
      errorMessage = String(err);
      statusMessage = "";
    } finally {
      generating = false;
      unlisten();
    }
  }
</script>

<div class="video-page">
  <header class="page-header">
    <h2>影片生成</h2>
    <span class="pipeline-badge experimental">實驗性</span>
  </header>

  {#if $pythonLoading}
    <div class="gate-screen">
      <div class="gate-spinner"></div>
      <p class="gate-msg">正在檢查環境...</p>
    </div>
  {:else if !$pythonEnvStore?.python_found || !$pythonEnvStore?.venv_exists || !requiredPackages.every(p => $pythonEnvStore?.installed_packages?.some(ip => ip.startsWith(p)))}
    <div class="gate-screen">
      <div class="gate-icon"><Icon name="video" size={48} /></div>
      <h3 class="gate-title">需要設定環境才能使用影片生成</h3>
      <p class="gate-desc">本地影片生成使用 Wan Model，需要 Python 環境、大量 VRAM 與相關套件。</p>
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
      <div class="gate-hint">影片生成建議至少 12 GB VRAM</div>
      <div class="gate-actions">
        <PythonSetupButton packages={requiredPackages} />
        <button class="gate-btn" onclick={() => refreshPython()}>重新檢查</button>
      </div>
    </div>
  {:else}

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

      <div class="control-group">
        <label class="control-label" for="v-model">模型</label>
        <select id="v-model" bind:value={model} class="select-input">
          {#each models as m}
            <option value={m.id}>{m.name}</option>
          {/each}
        </select>
      </div>

      <div class="control-row">
        <div class="control-group">
          <label class="control-label" for="v-res">解析度</label>
          <select id="v-res" bind:value={resolution} class="select-input">
            {#each Object.entries(resolutions) as [key, r]}
              <option value={key}>{r.label}</option>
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
          {statusMessage || "生成中..."} {progress}%
        {:else}
          開始生成
        {/if}
      </button>

      {#if generating}
        <div class="progress-bar">
          <div class="progress-fill" style="width: {progress}%"></div>
        </div>
      {/if}

      {#if errorMessage}
        <div class="error-box">{errorMessage}</div>
      {/if}
    </div>

    <div class="video-preview">
      {#if outputPath}
        <div class="preview-done">
          <Icon name="video" size={32} />
          <p>影片已生成</p>
          <span class="output-path">{outputPath}</span>
        </div>
      {:else}
        <div class="preview-empty">
          <div class="preview-icon"><Icon name="video" size={48} /></div>
          <p>輸入提示詞開始生成</p>
          <span class="hint">需要先安裝 Python 環境與 Wan 模型</span>
        </div>
      {/if}
    </div>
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
  .gate-hint { font-size: 12px; color: var(--fg-tertiary); font-style: italic; }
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

  .pipeline-badge.experimental {
    background: rgba(245, 158, 11, 0.1);
    color: #f59e0b;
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

  .preview-done {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
    text-align: center;
    color: var(--accent);
  }

  .preview-done p {
    font-size: 16px;
    font-weight: 600;
  }

  .output-path {
    font-size: 11px;
    color: var(--fg-tertiary);
    font-family: "JetBrains Mono", monospace;
  }
</style>
