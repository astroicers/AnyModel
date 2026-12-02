<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { save } from "@tauri-apps/plugin-dialog";
  import * as api from "../api";
  import Icon from "./Icon.svelte";
  import PythonSetupButton from "./PythonSetupButton.svelte";
  import { pythonEnvStore, pythonLoading, refreshPython } from "../stores/python";

  const requiredPackages = ["torch", "diffusers", "transformers", "accelerate"];

  let prompt = $state("");
  let negativePrompt = $state("");
  let width = $state(512);
  let height = $state(512);
  let steps = $state(4);
  let seed = $state(-1);
  let count = $state(1);
  let model = $state("stabilityai/sdxl-turbo");
  let isGenerating = $state(false);
  let progressPct = $state(0);
  let progressMsg = $state("");
  let generatedImages = $state<{ path: string; dataUrl: string }[]>([]);
  let error = $state("");
  let outputDir = $state("");

  $effect(() => {
    if (typeof window !== "undefined" && !!(window as any).__TAURI_INTERNALS__) {
      api.getDataPaths().then(p => { outputDir = p.data_root + "\\Pictures"; }).catch(() => {});
    }
  });

  const presets = [
    { label: "1:1 (512)", w: 512, h: 512 },
    { label: "16:9 (768×432)", w: 768, h: 432 },
    { label: "9:16 (432×768)", w: 432, h: 768 },
    { label: "3:2 (768×512)", w: 768, h: 512 },
    { label: "1:1 HD (1024)", w: 1024, h: 1024 },
  ];

  const models = [
    { id: "stabilityai/sdxl-turbo", name: "SDXL Turbo (快速)" },
    { id: "stabilityai/stable-diffusion-xl-base-1.0", name: "SDXL Base 1.0" },
    { id: "runwayml/stable-diffusion-v1-5", name: "SD 1.5 (輕量)" },
  ];

  function setPreset(w: number, h: number) {
    width = w;
    height = h;
  }

  async function generate() {
    if (!prompt.trim() || isGenerating) return;
    error = "";
    generatedImages = [];
    isGenerating = true;
    progressPct = 0;
    progressMsg = "準備中...";

    const unlisten = await listen<{ progress?: number; message?: string }>(
      "pipeline-progress",
      (event) => {
        if (event.payload.progress !== undefined) progressPct = event.payload.progress;
        if (event.payload.message) progressMsg = event.payload.message;
      },
    );

    try {
      const outputPath = `${getOutputDir()}/anymodel_gen.png`;
      const result = await api.runImageGenerate(
        prompt, outputPath, width, height, steps, seed, negativePrompt, model, count,
      );
      const files = (result as any).output_files as string[] | undefined;
      if (files && files.length > 0) {
        const loaded: { path: string; dataUrl: string }[] = [];
        for (const f of files) {
          try {
            const b64 = await api.readImageBase64(f);
            loaded.push({ path: f, dataUrl: `data:image/png;base64,${b64}` });
          } catch {
            loaded.push({ path: f, dataUrl: "" });
          }
        }
        generatedImages = loaded;
      }
    } catch (e: unknown) {
      error = String(e);
    } finally {
      isGenerating = false;
      unlisten();
    }
  }

  function getOutputDir(): string {
    const home = outputDir || "/tmp";
    return home;
  }

  function randomSeed() {
    seed = Math.floor(Math.random() * 2147483647);
  }
</script>

<div class="image-page">
  <header class="page-header">
    <h2>本地畫圖</h2>
    <span class="header-hint">使用 Stable Diffusion 在本機生成圖片</span>
  </header>

  {#if $pythonLoading}
    <div class="gate-screen">
      <div class="gate-spinner"></div>
      <p class="gate-msg">正在檢查環境...</p>
    </div>
  {:else if !$pythonEnvStore?.python_found || !$pythonEnvStore?.venv_exists || !requiredPackages.every(p => $pythonEnvStore?.installed_packages?.some(ip => ip.startsWith(p)))}
    <div class="gate-screen">
      <div class="gate-icon"><Icon name="image" size={48} /></div>
      <h3 class="gate-title">需要設定環境才能使用畫圖功能</h3>
      <p class="gate-desc">本地圖片生成使用 Stable Diffusion，需要 Python 環境與相關套件。</p>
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

  <div class="image-layout">
    <div class="controls-panel">
      <div class="control-group">
        <label for="img-prompt">提示詞</label>
        <textarea
          id="img-prompt"
          bind:value={prompt}
          placeholder="描述你想生成的圖片..."
          rows="3"
          class="prompt-input"
          disabled={isGenerating}
        ></textarea>
      </div>

      <div class="control-group">
        <label for="img-neg">反向提示詞</label>
        <input
          id="img-neg"
          type="text"
          bind:value={negativePrompt}
          placeholder="不希望出現的元素（選填）"
          class="text-input"
          disabled={isGenerating}
        />
      </div>

      <div class="control-group">
        <label>模型</label>
        <select bind:value={model} class="text-input" disabled={isGenerating}>
          {#each models as m}
            <option value={m.id}>{m.name}</option>
          {/each}
        </select>
      </div>

      <div class="control-group">
        <label>畫幅</label>
        <div class="preset-chips">
          {#each presets as p}
            <button
              class="preset-chip"
              class:active={width === p.w && height === p.h}
              onclick={() => setPreset(p.w, p.h)}
              disabled={isGenerating}
            >
              {p.label}
            </button>
          {/each}
        </div>
      </div>

      <div class="control-row">
        <div class="control-group compact">
          <label for="img-steps">步數</label>
          <input id="img-steps" type="number" bind:value={steps} min="1" max="50" class="num-input" disabled={isGenerating} />
        </div>
        <div class="control-group compact">
          <label for="img-count">數量</label>
          <input id="img-count" type="number" bind:value={count} min="1" max="8" class="num-input" disabled={isGenerating} />
        </div>
        <div class="control-group compact">
          <label for="img-seed">種子</label>
          <div class="seed-row">
            <input id="img-seed" type="number" bind:value={seed} class="num-input" disabled={isGenerating} />
            <button class="icon-btn" onclick={randomSeed} disabled={isGenerating} title="隨機">🎲</button>
          </div>
        </div>
      </div>

      <button class="generate-btn" onclick={generate} disabled={isGenerating || !prompt.trim()}>
        {#if isGenerating}
          <span class="spinner"></span>
          {progressMsg} ({progressPct}%)
        {:else}
          <Icon name="image" size={18} /> 生成
        {/if}
      </button>

      {#if isGenerating}
        <div class="progress-bar">
          <div class="progress-fill" style="width: {progressPct}%"></div>
        </div>
      {/if}

      {#if error}
        <div class="error-msg">{error}</div>
      {/if}
    </div>

    <div class="preview-panel">
      {#if generatedImages.length > 0}
        <div class="image-grid">
          {#each generatedImages as img}
            <div class="image-card">
              {#if img.dataUrl}
                <img src={img.dataUrl} alt="Generated" />
              {:else}
                <div class="img-error">圖片載入失敗</div>
              {/if}
              <span class="image-path">{img.path.split(/[/\\]/).pop()}</span>
            </div>
          {/each}
        </div>
      {:else}
        <div class="empty-preview">
          <Icon name="image" size={64} />
          <p>輸入提示詞並點擊「生成」<br />圖片將在此顯示</p>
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
    width: 100%;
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

  .image-page {
    flex: 1;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .page-header {
    padding: 20px 24px;
    border-bottom: 1px solid var(--border-subtle);
    display: flex;
    align-items: baseline;
    gap: 12px;
  }

  .page-header h2 { font-size: 18px; font-weight: 600; }
  .header-hint { font-size: 12px; color: var(--fg-tertiary); }

  .image-layout {
    flex: 1;
    display: flex;
    overflow: hidden;
  }

  .controls-panel {
    width: 320px;
    min-width: 280px;
    padding: 20px;
    border-right: 1px solid var(--border-subtle);
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .preview-panel {
    flex: 1;
    padding: 20px;
    overflow-y: auto;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .control-group { display: flex; flex-direction: column; gap: 6px; }
  .control-group label { font-size: 12px; font-weight: 600; color: var(--fg-secondary); text-transform: uppercase; letter-spacing: 0.5px; }
  .control-group.compact { flex: 1; min-width: 0; }

  .control-row { display: flex; gap: 12px; }

  .prompt-input, .text-input, .num-input {
    padding: 8px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg-surface);
    color: var(--fg);
    font-size: 13px;
    font-family: inherit;
    outline: none;
    transition: border-color var(--transition);
  }

  .prompt-input:focus, .text-input:focus, .num-input:focus { border-color: var(--accent); }
  .prompt-input { resize: vertical; min-height: 60px; }
  .num-input { width: 100%; text-align: center; }

  .preset-chips { display: flex; flex-wrap: wrap; gap: 6px; }
  .preset-chip {
    padding: 4px 10px;
    font-size: 11px;
    border-radius: 100px;
    border: 1px solid var(--border);
    background: var(--bg-surface);
    color: var(--fg-secondary);
    transition: all var(--transition);
  }
  .preset-chip:hover { border-color: var(--accent); }
  .preset-chip.active { background: var(--accent); color: white; border-color: var(--accent); }

  .seed-row { display: flex; gap: 4px; }
  .icon-btn {
    width: 32px; height: 32px;
    display: flex; align-items: center; justify-content: center;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg-surface);
    font-size: 14px;
    flex-shrink: 0;
  }

  .generate-btn {
    padding: 10px 20px;
    background: var(--accent);
    color: white;
    border-radius: var(--radius);
    font-size: 14px;
    font-weight: 600;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    transition: background var(--transition);
  }
  .generate-btn:hover:not(:disabled) { background: var(--accent-hover); }
  .generate-btn:disabled { opacity: 0.5; cursor: default; }

  .spinner {
    width: 16px; height: 16px;
    border: 2px solid rgba(255,255,255,0.3);
    border-top-color: white;
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin { to { transform: rotate(360deg); } }

  .progress-bar {
    height: 4px;
    background: var(--bg-surface-hover);
    border-radius: 2px;
    overflow: hidden;
  }
  .progress-fill {
    height: 100%;
    background: var(--accent);
    transition: width 0.3s;
  }

  .error-msg {
    padding: 10px 12px;
    background: #fef2f2;
    color: #dc2626;
    border-radius: var(--radius-sm);
    font-size: 12px;
  }

  .empty-preview {
    text-align: center;
    color: var(--fg-tertiary);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
    opacity: 0.4;
  }
  .empty-preview p { font-size: 14px; line-height: 1.6; }

  .image-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
    gap: 16px;
    width: 100%;
  }

  .image-card {
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius);
    overflow: hidden;
    background: var(--bg-surface);
  }
  .image-card img { width: 100%; display: block; }
  .img-error { padding: 40px; text-align: center; color: var(--fg-tertiary); font-size: 13px; }
  .image-path {
    display: block;
    padding: 8px 12px;
    font-size: 11px;
    color: var(--fg-tertiary);
    font-family: "JetBrains Mono", monospace;
  }
</style>
