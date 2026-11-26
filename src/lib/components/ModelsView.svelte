<script lang="ts">
  import { models, downloadedModels, activeModelId, formatBytes } from "../stores/models";
  import { engineStatus } from "../stores/engine";
  import * as api from "../api";
  import Icon from "./Icon.svelte";
  import type { ModelInfo } from "../types/model";

  let searchQuery = $state("");
  let showAddDialog = $state(false);
  let localPath = $state("");
  let addError = $state("");
  let gpuInfo = $state<{ name: string; vram_mb: number }[]>([]);

  const isTauri = typeof window !== "undefined" && "__TAURI__" in window;

  const filteredModels = $derived(
    $models.filter(
      (m) =>
        m.name.toLowerCase().includes(searchQuery.toLowerCase()) ||
        m.family.toLowerCase().includes(searchQuery.toLowerCase()),
    ),
  );

  $effect(() => {
    if (isTauri) {
      api.detectGpu().then((gpus) => { gpuInfo = gpus; });
      api.scanModels().then((manifest) => {
        models.set(manifest.models.map((m) => ({
          ...m,
          quantization: inferQuantization(m.filename),
          family: inferFamily(m.filename),
          parameters: "—",
          downloaded: true,
        })));
      });
    }
  });

  function inferQuantization(filename: string): string {
    const match = filename.match(/[_-](q[248][_a-z0-9]*)/i);
    return match ? match[1].toUpperCase() : "FP16";
  }

  function inferFamily(filename: string): string {
    const lower = filename.toLowerCase();
    if (lower.includes("llama")) return "LLaMA";
    if (lower.includes("qwen")) return "Qwen";
    if (lower.includes("mistral")) return "Mistral";
    if (lower.includes("phi")) return "Phi";
    if (lower.includes("gemma")) return "Gemma";
    return "Local";
  }

  function selectModel(model: ModelInfo) {
    if (!model.downloaded) return;
    activeModelId.set(model.id);
  }

  async function startEngine(model: ModelInfo) {
    if (isTauri && model.path) {
      try {
        await api.startEngine(model.path, -1, 7860);
      } catch (e) {
        console.error("Failed to start engine:", e);
      }
    }
    engineStatus.set({
      running: true,
      model: model.name,
      port: 7860,
      gpuLayers: -1,
    });
  }

  async function stopEngine() {
    if (isTauri) {
      try { await api.stopEngine(); } catch {}
    }
    engineStatus.set({ running: false, port: 7860, gpuLayers: -1 });
  }

  async function addLocalModel() {
    if (!localPath.trim()) return;
    addError = "";

    if (isTauri) {
      try {
        const entry = await api.addModel(localPath);
        models.update((m) => [...m, {
          ...entry,
          quantization: inferQuantization(entry.filename),
          family: inferFamily(entry.filename),
          parameters: "—",
          downloaded: true,
        }]);
        localPath = "";
        showAddDialog = false;
        return;
      } catch (e) {
        addError = String(e);
        return;
      }
    }

    const filename = localPath.split(/[\\/]/).pop() || "unknown.gguf";
    const newModel: ModelInfo = {
      id: crypto.randomUUID(),
      name: filename.replace(/\.gguf$/, ""),
      filename,
      size: 0,
      quantization: inferQuantization(filename),
      format: "gguf",
      family: inferFamily(filename),
      parameters: "—",
      downloaded: true,
      path: localPath,
    };
    models.update((m) => [...m, newModel]);
    localPath = "";
    showAddDialog = false;
  }
</script>

<div class="models-page">
  <header class="page-header">
    <div class="header-left">
      <h2>模型管理</h2>
      <span class="model-count">{$downloadedModels.length} 個已下載</span>
      {#if gpuInfo.length > 0 && gpuInfo[0].name !== "No GPU detected"}
        <span class="gpu-badge" title={gpuInfo[0].name}>
          <Icon name="gpu" size={14} /> {gpuInfo[0].name} ({gpuInfo[0].vram_mb} MB)
        </span>
      {/if}
    </div>
    <div class="header-actions">
      <div class="search-box">
        <svg class="search-icon" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
          <circle cx="11" cy="11" r="8" /><path d="M21 21L16.65 16.65" />
        </svg>
        <input
          type="text"
          bind:value={searchQuery}
          placeholder="搜尋模型..."
          class="search-input"
        />
      </div>
      <button class="btn-primary" onclick={() => (showAddDialog = true)}>
        + 新增模型
      </button>
    </div>
  </header>

  {#if $models.length === 0}
    <div class="empty-state">
      <div class="empty-icon"><Icon name="package" size={48} /></div>
      <h3>尚無模型</h3>
      <p>新增本地 GGUF 模型檔案，或從 HuggingFace 下載</p>
      <button class="btn-primary" onclick={() => (showAddDialog = true)}>
        新增第一個模型
      </button>
    </div>
  {:else}
    <div class="model-grid">
      {#each filteredModels as model}
        <div
          class="model-card"
          class:active={$activeModelId === model.id}
          class:disabled={!model.downloaded}
          onclick={() => selectModel(model)}
          role="button"
          tabindex="0"
          onkeydown={(e) => { if (e.key === 'Enter') selectModel(model); }}
        >
          <div class="model-card-header">
            <span class="model-family">{model.family}</span>
            <span class="model-quant">{model.quantization}</span>
          </div>
          <h3 class="model-name">{model.name}</h3>
          <div class="model-meta">
            <span>{model.parameters} params</span>
            <span>{formatBytes(model.size)}</span>
            <span class="model-format">{model.format.toUpperCase()}</span>
          </div>
          <div class="model-actions">
            {#if $activeModelId === model.id && $engineStatus.running}
              <button class="btn-sm btn-danger" onclick={(e) => { e.stopPropagation(); stopEngine(); }}>
                停止引擎
              </button>
            {:else if model.downloaded}
              <button class="btn-sm btn-accent" onclick={(e) => { e.stopPropagation(); startEngine(model); }}>
                啟動
              </button>
            {:else}
              <button class="btn-sm btn-outline" onclick={(e) => e.stopPropagation()}>
                下載
              </button>
            {/if}
          </div>
        </div>
      {/each}
    </div>
  {/if}

  {#if showAddDialog}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="dialog-overlay" onclick={() => (showAddDialog = false)} onkeydown={() => {}}>
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="dialog" onclick={(e) => e.stopPropagation()} onkeydown={() => {}}>
        <h3>新增本地模型</h3>
        <p class="dialog-desc">指定本機 GGUF 模型檔案的完整路徑</p>
        <input
          type="text"
          bind:value={localPath}
          placeholder="C:\models\llama-3.2-3b-q4_k_m.gguf"
          class="dialog-input"
        />
        {#if addError}
          <p class="error-text">{addError}</p>
        {/if}
        <div class="dialog-actions">
          <button class="btn-outline" onclick={() => { showAddDialog = false; addError = ""; }}>取消</button>
          <button class="btn-primary" onclick={addLocalModel} disabled={!localPath.trim()}>確認新增</button>
        </div>
      </div>
    </div>
  {/if}
</div>

<style>
  .models-page {
    flex: 1;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .page-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 20px 24px;
    border-bottom: 1px solid var(--border-subtle);
    gap: 16px;
    flex-wrap: wrap;
  }

  .header-left {
    display: flex;
    align-items: baseline;
    gap: 12px;
  }

  .header-left h2 {
    font-size: 18px;
    font-weight: 600;
  }

  .model-count {
    font-size: 13px;
    color: var(--fg-tertiary);
  }

  .gpu-badge {
    font-size: 11px;
    padding: 3px 8px;
    background: var(--accent-subtle);
    color: var(--accent);
    border-radius: 100px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 300px;
  }

  .error-text {
    font-size: 13px;
    color: #ef4444;
  }

  .header-actions {
    display: flex;
    gap: 10px;
    align-items: center;
  }

  .search-box {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 12px;
    background: var(--bg-surface);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
  }

  .search-icon {
    color: var(--fg-tertiary);
    flex-shrink: 0;
  }

  .search-input {
    border: none;
    background: none;
    outline: none;
    font-size: 13px;
    color: var(--fg);
    width: 180px;
    font-family: inherit;
  }

  .search-input::placeholder {
    color: var(--fg-tertiary);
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
    color: var(--accent);
    opacity: 0.6;
  }

  .empty-state h3 {
    font-size: 18px;
    font-weight: 600;
  }

  .empty-state p {
    font-size: 14px;
    color: var(--fg-secondary);
    max-width: 360px;
  }

  .model-grid {
    flex: 1;
    overflow-y: auto;
    padding: 20px 24px;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
    gap: 12px;
    align-content: start;
  }

  .model-card {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 16px;
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius);
    text-align: left;
    transition: border-color var(--transition), box-shadow var(--transition);
    cursor: pointer;
  }

  .model-card:hover {
    border-color: var(--border);
    box-shadow: var(--shadow-sm);
  }

  .model-card.active {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }

  .model-card.disabled {
    opacity: 0.6;
    cursor: default;
  }

  .model-card-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .model-family {
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--accent);
  }

  .model-quant {
    font-size: 11px;
    padding: 2px 6px;
    background: var(--bg-surface-hover);
    border-radius: 4px;
    color: var(--fg-secondary);
    font-family: "JetBrains Mono", monospace;
  }

  .model-name {
    font-size: 15px;
    font-weight: 600;
    color: var(--fg);
  }

  .model-meta {
    display: flex;
    gap: 12px;
    font-size: 12px;
    color: var(--fg-tertiary);
  }

  .model-format {
    font-family: "JetBrains Mono", monospace;
    font-size: 11px;
  }

  .model-actions {
    margin-top: 4px;
    display: flex;
    gap: 8px;
  }

  .btn-primary {
    padding: 8px 16px;
    background: var(--accent);
    color: white;
    border-radius: var(--radius-sm);
    font-size: 13px;
    font-weight: 500;
    transition: background var(--transition);
  }

  .btn-primary:hover:not(:disabled) {
    background: var(--accent-hover);
  }

  .btn-primary:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .btn-sm {
    padding: 4px 12px;
    font-size: 12px;
    font-weight: 500;
    border-radius: var(--radius-sm);
    transition: all var(--transition);
  }

  .btn-accent {
    background: var(--accent);
    color: white;
  }

  .btn-accent:hover {
    background: var(--accent-hover);
  }

  .btn-danger {
    background: #ef4444;
    color: white;
  }

  .btn-danger:hover {
    background: #dc2626;
  }

  .btn-outline {
    border: 1px solid var(--border);
    color: var(--fg-secondary);
  }

  .btn-outline:hover {
    background: var(--bg-surface-hover);
  }

  .dialog-overlay {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.4);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 100;
  }

  .dialog {
    background: var(--bg-surface);
    border-radius: var(--radius);
    padding: 24px;
    width: 440px;
    max-width: 90vw;
    box-shadow: var(--shadow-md);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .dialog h3 {
    font-size: 16px;
    font-weight: 600;
  }

  .dialog-desc {
    font-size: 13px;
    color: var(--fg-secondary);
  }

  .dialog-input {
    padding: 10px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg);
    color: var(--fg);
    font-size: 13px;
    font-family: "JetBrains Mono", monospace;
    outline: none;
    transition: border-color var(--transition);
  }

  .dialog-input:focus {
    border-color: var(--accent);
  }

  .dialog-input::placeholder {
    color: var(--fg-tertiary);
  }

  .dialog-actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 4px;
  }
</style>
