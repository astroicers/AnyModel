<script lang="ts">
  import { models, downloadedModels, activeModelId, formatBytes } from "../stores/models";
  import { engineStatus, engineFailure, lanMode, lanToken, runningModelId } from "../stores/engine";
  import { gpuStore, recommendationsStore, hardwareLoading } from "../stores/hardware";
  import { savedPort, savedGpuLayers, savedContextLength, savedThreads } from "../stores/settings";
  import { open } from "@tauri-apps/plugin-dialog";
  import { listen } from "@tauri-apps/api/event";
  import { ablation, ablationRunning, openAblationPanel, closeAblationPanel, startAblation as runAblation } from "../stores/ablation";
  import * as api from "../api";
  import Icon from "./Icon.svelte";
  import type { ModelInfo } from "../types/model";

  let searchQuery = $state("");
  let activeTab = $state<"installed" | "huggingface" | "recommended" | "local">("installed");

  // Local add
  let localPath = $state("");
  let addError = $state("");

  // HuggingFace search
  let hfQuery = $state("");
  let hfResults = $state<api.HfSearchResult[]>([]);
  let hfSearching = $state(false);
  let hfError = $state("");

  // Download tracking
  let downloading = $state<Record<string, { downloaded: number; total: number }>>({});

  const isTauri = typeof window !== "undefined" && !!(window as any).__TAURI_INTERNALS__;

  const filteredModels = $derived(
    $models.filter(
      (m) =>
        m.name.toLowerCase().includes(searchQuery.toLowerCase()) ||
        m.family.toLowerCase().includes(searchQuery.toLowerCase()),
    ),
  );

  function refreshModels() {
    return api.scanModels().then((manifest) => {
      models.set(manifest.models.map((m) => ({
        ...m,
        quantization: inferQuantization(m.filename),
        family: inferFamily(m.filename),
        parameters: "—",
        downloaded: true,
        hfRepoId: m.hf_repo_id,
      })));
    });
  }

  $effect(() => {
    if (isTauri) {
      refreshModels();

      const unlisten = listen<{ filename: string; downloaded: number; total: number }>("download-progress", (e) => {
        downloading = { ...downloading, [e.payload.filename]: { downloaded: e.payload.downloaded, total: e.payload.total } };
      });
      const unlistenEngine = listen<{ progress: number }>("engine-loading-progress", (e) => {
        engineLoadingProgress = Math.round(e.payload.progress * 100);
      });
      return () => {
        unlisten.then((f) => f()).catch(() => {});
        unlistenEngine.then((f) => f()).catch(() => {});
      };
    }
  });

  function inferQuantization(filename: string): string {
    const match = filename.match(/[_.-](i?q[1-8](?:_[a-z0-9]+)*|bf16|f16|f32)(?=[._-]|$)/i);
    return match ? match[1].toUpperCase() : "未知";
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
    engineError = "";
    engineStartingId = model.id;
    engineLoadingProgress = 0;
    if (isTauri && model.path) {
      try {
        const port = $savedPort;
        const layers = $savedGpuLayers;
        const gpuLayers = layers <= 0
          ? await api.calculateGpuLayers(model.size)
          : layers;
        const host = $lanMode ? "0.0.0.0" : undefined;
        const apiKey = $lanMode ? $lanToken : undefined;
        const contextLength = $savedContextLength || 8192;
        const threads = $savedThreads || undefined;
        engineFailure.set("");
        await api.startEngine(model.path, gpuLayers, port, host, apiKey, contextLength, threads);
        engineStatus.set({ running: true, model: model.name, port, gpuLayers });
        runningModelId.set(model.id);
      } catch (e: any) {
        engineStatus.update((v) => ({ ...v, running: false }));
        runningModelId.set(null);
        engineError = `引擎啟動失敗：${String(e)}`;
      }
    } else {
      engineStatus.set({ running: true, model: model.name, port: $savedPort, gpuLayers: -1 });
      runningModelId.set(model.id);
    }
    engineStartingId = null;
    engineLoadingProgress = null;
  }

  async function stopEngine() {
    if (isTauri) {
      try { await api.stopEngine(); } catch {}
    }
    engineStatus.set({ running: false, port: $savedPort, gpuLayers: -1 });
    runningModelId.set(null);
  }

  let engineError = $state("");
  let engineStartingId = $state<string | null>(null);
  let engineLoadingProgress = $state<number | null>(null);
  let deleteConfirm = $state<string | null>(null);

  // Ablation (heretic)
  let ablationHfId = $state("");

  async function deleteModel(model: ModelInfo) {
    if (deleteConfirm !== model.id) {
      deleteConfirm = model.id;
      setTimeout(() => { deleteConfirm = null; }, 3000);
      return;
    }
    if (!isTauri || !model.path) return;
    try {
      await api.deleteModel(model.path);
      models.update((list) => list.filter((m) => m.id !== model.id));
      if ($activeModelId === model.id) activeModelId.set("");
      deleteConfirm = null;
    } catch (e) {
      console.error("Delete failed:", e);
      deleteConfirm = null;
    }
  }

  function showAblationPanel(model: ModelInfo) {
    if (!model.path) return;
    ablationHfId = model.hfRepoId ?? "";
    openAblationPanel(model.path);
  }

  function startAblation() {
    const hfId = ablationHfId.trim();
    if (!hfId) return;
    runAblation(hfId, refreshModels);
  }

  async function pickLocalFile() {
    if (!isTauri) return;
    const selected = await open({
      title: "選擇 GGUF 模型檔案",
      filters: [{ name: "GGUF Models", extensions: ["gguf", "safetensors"] }],
    });
    if (selected) {
      localPath = selected as string;
    }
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
        activeTab = "installed";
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
    activeTab = "installed";
  }

  async function searchHuggingFace() {
    if (!hfQuery.trim()) return;
    hfSearching = true;
    hfError = "";
    hfResults = [];
    try {
      hfResults = await api.searchHfModels(hfQuery);
      if (hfResults.length === 0) {
        hfError = "找不到相關的 GGUF 模型";
      }
    } catch (e) {
      hfError = String(e);
    }
    hfSearching = false;
  }

  async function downloadFromHf(file: api.HfGgufFile, repoId?: string) {
    downloading = { ...downloading, [file.filename]: { downloaded: 0, total: file.size } };
    try {
      const destPath = await api.downloadHfModel(file.download_url, file.filename);
      delete downloading[file.filename];
      downloading = { ...downloading };

      models.update((m) => [...m, {
        id: crypto.randomUUID(),
        name: file.filename.replace(/\.gguf$/, ""),
        filename: file.filename,
        size: file.size,
        quantization: inferQuantization(file.filename),
        format: "gguf",
        family: inferFamily(file.filename),
        parameters: "—",
        downloaded: true,
        path: destPath,
        hfRepoId: repoId,
      }]);
    } catch (e) {
      delete downloading[file.filename];
      downloading = { ...downloading };
      console.error("Download failed:", e);
    }
  }

  async function cancelDownload(filename: string) {
    try {
      await api.cancelDownload();
    } catch (e) {
      console.error("Cancel failed:", e);
    }
    delete downloading[filename];
    downloading = { ...downloading };
  }

  function downloadPercent(filename: string): number {
    const d = downloading[filename];
    if (!d || d.total === 0) return 0;
    return Math.round((d.downloaded / d.total) * 100);
  }

  function downloadDisplay(filename: string): { text: string; percent: number } {
    const d = downloading[filename];
    if (!d) return { text: "0%", percent: 0 };
    if (d.total === 0) {
      return { text: `已下載 ${formatBytes(d.downloaded)}`, percent: 0 };
    }
    const pct = Math.round((d.downloaded / d.total) * 100);
    return { text: `${pct}%`, percent: pct };
  }
</script>

<div class="models-page">
  <header class="page-header">
    <div class="header-left">
      <h2>模型管理</h2>
      <span class="model-count">{$downloadedModels.length} 個已下載</span>
      {#if $gpuStore.length > 0 && $gpuStore[0].name !== "No GPU detected"}
        <span class="gpu-badge" title={$gpuStore[0].name}>
          <Icon name="gpu" size={14} /> {$gpuStore[0].name} ({$gpuStore[0].vram_mb} MB)
        </span>
      {/if}
    </div>
  </header>

  <div class="tabs">
    <button class="tab" class:active={activeTab === "installed"} onclick={() => (activeTab = "installed")}>
      已安裝
    </button>
    <button class="tab" class:active={activeTab === "recommended"} onclick={() => (activeTab = "recommended")}>
      推薦
    </button>
    <button class="tab" class:active={activeTab === "huggingface"} onclick={() => (activeTab = "huggingface")}>
      HuggingFace 下載
    </button>
    <button class="tab" class:active={activeTab === "local"} onclick={() => (activeTab = "local")}>
      匯入本地模型
    </button>
  </div>

  <div class="tab-content">
    {#if activeTab === "recommended"}
      <div class="rec-container">
        {#if $hardwareLoading}
          <div class="rec-loading">
            <div class="rec-spinner"></div>
            <p>正在偵測硬體規格...</p>
          </div>
        {:else if $recommendationsStore.length > 0}
          <p class="rec-intro">依據您的硬體規格，以下模型最適合您的系統。點擊搜尋按鈕可直接在 HuggingFace 下載。</p>
          {#each $recommendationsStore as rec}
            <div class="rec-card">
              <div class="rec-card-header">
                <span class="rec-category">{rec.category}</span>
                <span class="rec-quant">推薦量化: {rec.recommended_quant}</span>
              </div>
              <p class="rec-desc">{rec.description}</p>
              <div class="rec-queries">
                {#each rec.hf_queries as q, i}
                  <div class="rec-query-item">
                    <button class="rec-search-btn" onclick={() => { hfQuery = q; activeTab = "huggingface"; searchHuggingFace(); }}>
                      {q}
                    </button>
                    {#if rec.origins?.[i]}
                      <span class="rec-origin">{rec.origins[i]}</span>
                    {/if}
                  </div>
                {/each}
              </div>
            </div>
          {/each}
        {:else}
          <p class="loading-text">無法偵測硬體，請確認系統環境。</p>
        {/if}
      </div>

    {:else if activeTab === "installed"}
      <div class="search-bar">
        <svg class="search-icon" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
          <circle cx="11" cy="11" r="8" /><path d="M21 21L16.65 16.65" />
        </svg>
        <input type="text" bind:value={searchQuery} placeholder="搜尋已安裝模型..." class="search-input" />
      </div>

      {#if $models.length === 0}
        <div class="empty-state">
          <div class="empty-icon"><Icon name="package" size={48} /></div>
          <h3>尚無模型</h3>
          <p>下載一個模型就能開始使用 AnyModel</p>
          <div class="empty-actions">
            <button class="btn-primary" onclick={() => (activeTab = "recommended")}>查看推薦模型</button>
            <button class="btn-outline" onclick={() => (activeTab = "huggingface")}>搜尋 HuggingFace</button>
            <button class="btn-outline" onclick={() => (activeTab = "local")}>匯入本地檔案</button>
          </div>
        </div>
      {:else}
        {#if engineError || $engineFailure}
          <div class="engine-error">
            <span class="ablation-icon" style="color: #ef9a9a;">⚠</span>
            <span class="engine-error-text">{engineError || $engineFailure}</span>
            <button class="dismiss-btn" onclick={() => { engineError = ""; engineFailure.set(""); }}>✕</button>
          </div>
        {/if}
        <div class="model-grid">
          {#each filteredModels as model}
            <div
              class="model-card"
              class:active={$activeModelId === model.id}
              class:disabled={!model.downloaded}
              onclick={(e: MouseEvent) => { if ((e.target as HTMLElement).closest('button')) return; selectModel(model); }}
              role="button"
              tabindex="0"
              onkeydown={(e) => { if (e.key === 'Enter') selectModel(model); }}
            >
              <div class="model-card-header">
                <span class="model-family">{model.family}</span>
                <span class="model-quant">{model.quantization}</span>
              </div>
              <h3 class="model-name" title={model.name}>{model.name}</h3>
              <div class="model-meta">
                <span>{model.parameters} params</span>
                <span>{formatBytes(model.size)}</span>
                <span class="model-format">{model.format.toUpperCase()}</span>
              </div>
              <div class="model-actions">
                {#if $runningModelId === model.id && $engineStatus.running}
                  <button class="btn-sm btn-danger" onclick={(e) => { e.stopPropagation(); stopEngine(); }}>
                    停止引擎
                  </button>
                {/if}
                {#if model.downloaded && !($runningModelId === model.id && $engineStatus.running)}
                  <button class="btn-sm btn-accent" disabled={engineStartingId !== null} onclick={(e) => { e.stopPropagation(); startEngine(model); }}>
                    {#if engineStartingId === model.id}
                      {engineLoadingProgress !== null && engineLoadingProgress > 0 ? `載入 ${engineLoadingProgress}%` : "啟動中..."}
                    {:else}
                      啟動
                    {/if}
                  </button>
                {/if}
                {#if model.downloaded && !($runningModelId === model.id && $engineStatus.running)}
                  <button class="btn-sm btn-ablate" disabled={$ablationRunning} onclick={(e) => { e.stopPropagation(); showAblationPanel(model); }}>
                    解除限制
                  </button>
                {/if}
                {#if model.downloaded && !($runningModelId === model.id && $engineStatus.running)}
                  <button class="btn-sm btn-delete" onclick={(e) => { e.stopPropagation(); deleteModel(model); }}>
                    {deleteConfirm === model.id ? "確認刪除？" : "刪除"}
                  </button>
                {/if}
              </div>

              {#if $ablation.targetPath && $ablation.targetPath === model.path}
                <div class="ablation-inline" onclick={(e) => e.stopPropagation()}>
                  <div class="ablation-header">
                    <strong>解除限制（Ablation）</strong>
                    <button class="ablation-close" disabled={$ablationRunning} onclick={(e) => { e.stopPropagation(); closeAblationPanel(); }}>✕</button>
                  </div>
                  <p class="ablation-desc">使用 heretic 移除 HuggingFace 模型的內建審查限制</p>

                  {#if $ablation.status === "idle"}
                    <div class="ablation-input-row">
                      <input
                        type="text"
                        class="ablation-hf-input"
                        placeholder="HuggingFace 模型 ID，如 openlm-research/open_llama_3b_v2"
                        bind:value={ablationHfId}
                        onkeydown={(e: KeyboardEvent) => { if (e.key === "Enter") startAblation(); }}
                      />
                      <button class="btn-sm btn-accent" disabled={!ablationHfId.trim()} onclick={() => startAblation()}>
                        開始
                      </button>
                    </div>
                    <p class="ablation-hint">需要原始 HuggingFace 模型 ID（非 GGUF），heretic 會下載並解除審查限制</p>
                  {:else if $ablation.status === "done"}
                    <div class="ablation-result success">
                      <span class="ablation-icon">✓</span>
                      <span>{$ablation.message}</span>
                    </div>
                  {:else if $ablation.status === "warning"}
                    <div class="ablation-result warning">
                      <span class="ablation-icon">⚠</span>
                      <span class="ablation-text">{$ablation.message}</span>
                    </div>
                  {:else if $ablation.status === "error"}
                    <div class="ablation-result error">
                      <span class="ablation-icon">✕</span>
                      <span class="ablation-text">{$ablation.error}</span>
                    </div>
                  {:else}
                    <div class="ablation-progress">
                      <div class="ablation-spinner"></div>
                      <span>{$ablation.message || "處理中..."}</span>
                    </div>
                  {/if}
                </div>
              {/if}
            </div>
          {/each}
        </div>
      {/if}


    {:else if activeTab === "huggingface"}
      <div class="hf-search-bar">
        <input
          type="text"
          bind:value={hfQuery}
          placeholder="搜尋模型名稱，例如 llama、qwen、gemma..."
          class="hf-search-input"
          onkeydown={(e) => { if (e.key === 'Enter') searchHuggingFace(); }}
        />
        <button class="btn-primary" onclick={searchHuggingFace} disabled={hfSearching || !hfQuery.trim()}>
          {hfSearching ? "搜尋中..." : "搜尋"}
        </button>
      </div>

      {#if hfError}
        <p class="error-text">{hfError}</p>
      {/if}

      {#if hfResults.length > 0}
        <div class="hf-results">
          {#each hfResults as result}
            <div class="hf-repo-card">
              <div class="hf-repo-header">
                <h3 class="hf-repo-name">{result.repo_id}</h3>
                <div class="hf-repo-stats">
                  <span title="下載次數">↓ {result.downloads.toLocaleString()}</span>
                  <span title="喜歡數">♥ {result.likes.toLocaleString()}</span>
                </div>
              </div>
              <div class="hf-files">
                {#each result.files as file}
                  <div class="hf-file-row">
                    <span class="hf-filename">{file.filename}</span>
                    <span class="hf-filesize">{formatBytes(file.size)}</span>
                    {#if downloading[file.filename]}
                      {@const dd = downloadDisplay(file.filename)}
                      <div class="download-progress">
                        <div class="progress-bar">
                          <div class="progress-fill" style="width: {dd.percent}%"></div>
                        </div>
                        <span class="progress-text">{dd.text}</span>
                        <button class="btn-sm btn-cancel" onclick={() => cancelDownload(file.filename)}>取消</button>
                      </div>
                    {:else}
                      <button class="btn-sm btn-accent" onclick={() => downloadFromHf(file, result.repo_id)}>
                        下載
                      </button>
                    {/if}
                  </div>
                {/each}
              </div>
            </div>
          {/each}
        </div>
      {:else if !hfSearching && hfQuery}
        <div class="empty-state">
          <p>輸入關鍵字搜尋 HuggingFace 上的 GGUF 模型</p>
        </div>
      {/if}

    {:else if activeTab === "local"}
      <div class="local-import">
        <div class="import-card">
          <h3>匯入本地模型</h3>
          <p class="import-desc">選擇本機的 GGUF 或 safetensors 模型檔案</p>

          <div class="file-picker">
            <input
              type="text"
              bind:value={localPath}
              placeholder="模型檔案路徑..."
              class="file-input"
            />
            <button class="btn-browse" onclick={pickLocalFile}>瀏覽</button>
          </div>

          {#if addError}
            <p class="error-text">{addError}</p>
          {/if}

          <button class="btn-primary import-btn" onclick={addLocalModel} disabled={!localPath.trim()}>
            確認匯入
          </button>
        </div>
      </div>
    {/if}
  </div>

</div>

<style>
  .engine-error-text {
    flex: 1;
    min-width: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .engine-error {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 12px 24px 0;
    padding: 10px 14px;
    background: #451a1a;
    border: 1px solid #7f1d1d;
    border-radius: var(--radius-sm);
    color: #fca5a5;
    font-size: 13px;
    line-height: 1.5;
  }
  .dismiss-btn {
    background: none; border: none; color: #fca5a5; cursor: pointer;
    font-size: 14px; padding: 0 4px; opacity: 0.7;
  }
  .dismiss-btn:hover { opacity: 1; }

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

  /* Tabs */
  .tabs {
    display: flex;
    padding: 0 24px;
    border-bottom: 1px solid var(--border-subtle);
    gap: 0;
  }

  .tab {
    padding: 12px 20px;
    font-size: 13px;
    font-weight: 500;
    color: var(--fg-secondary);
    border-bottom: 2px solid transparent;
    transition: all var(--transition);
  }

  .tab:hover {
    color: var(--fg);
  }

  .tab.active {
    color: var(--accent);
    border-bottom-color: var(--accent);
  }

  .tab-content {
    flex: 1;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
  }

  /* Search bar */
  .search-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 16px 24px 0;
    padding: 8px 14px;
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
    width: 100%;
    font-family: inherit;
  }

  .search-input::placeholder {
    color: var(--fg-tertiary);
  }

  /* Model grid */
  .model-grid {
    flex: 1;
    padding: 16px 24px;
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

  /* Fixed two-line block so the action row lines up across cards. */
  .model-name {
    font-size: 15px;
    font-weight: 600;
    color: var(--fg);
    line-height: 1.4;
    min-height: 2.8em;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    overflow-wrap: anywhere;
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

  /* HuggingFace search */
  .hf-search-bar {
    display: flex;
    gap: 10px;
    padding: 16px 24px;
  }

  .hf-search-input {
    flex: 1;
    padding: 10px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg-surface);
    color: var(--fg);
    font-size: 13px;
    font-family: inherit;
    outline: none;
  }

  .hf-search-input:focus {
    border-color: var(--accent);
  }

  .hf-search-input::placeholder {
    color: var(--fg-tertiary);
  }

  .hf-results {
    padding: 0 24px 24px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .hf-repo-card {
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius);
    overflow: hidden;
  }

  .hf-repo-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 14px 16px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .hf-repo-name {
    font-size: 14px;
    font-weight: 600;
    color: var(--fg);
  }

  .hf-repo-stats {
    display: flex;
    gap: 12px;
    font-size: 12px;
    color: var(--fg-tertiary);
  }

  .hf-files {
    display: flex;
    flex-direction: column;
  }

  .hf-file-row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 16px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .hf-file-row:last-child {
    border-bottom: none;
  }

  .hf-filename {
    flex: 1;
    font-size: 13px;
    font-family: "JetBrains Mono", monospace;
    color: var(--fg-secondary);
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .hf-filesize {
    font-size: 12px;
    color: var(--fg-tertiary);
    white-space: nowrap;
  }

  .download-progress {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 120px;
  }

  .progress-bar {
    flex: 1;
    height: 6px;
    background: var(--bg-surface-hover);
    border-radius: 3px;
    overflow: hidden;
  }

  .progress-fill {
    height: 100%;
    background: var(--accent);
    border-radius: 3px;
    transition: width 0.3s;
  }

  .progress-text {
    font-size: 11px;
    color: var(--fg-tertiary);
    white-space: nowrap;
    min-width: 32px;
    text-align: right;
  }

  .btn-cancel {
    background: transparent;
    color: var(--fg-tertiary);
    border: 1px solid var(--border);
    font-size: 11px;
    padding: 2px 8px;
    border-radius: var(--radius-sm);
    cursor: pointer;
    white-space: nowrap;
  }

  .btn-cancel:hover {
    color: var(--danger, #ef4444);
    border-color: var(--danger, #ef4444);
  }

  /* Local import */
  .local-import {
    flex: 1;
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding: 40px 24px;
  }

  .import-card {
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius);
    padding: 32px;
    width: 500px;
    max-width: 100%;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .import-card h3 {
    font-size: 16px;
    font-weight: 600;
  }

  .import-desc {
    font-size: 13px;
    color: var(--fg-secondary);
  }

  .file-picker {
    display: flex;
    gap: 8px;
  }

  .file-input {
    flex: 1;
    padding: 10px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg);
    color: var(--fg);
    font-size: 13px;
    font-family: "JetBrains Mono", monospace;
    outline: none;
  }

  .file-input:focus {
    border-color: var(--accent);
  }

  .file-input::placeholder {
    color: var(--fg-tertiary);
  }

  .btn-browse {
    padding: 10px 18px;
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

  .import-btn {
    align-self: flex-end;
  }

  /* Empty state */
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

  .empty-actions {
    display: flex;
    gap: 10px;
    margin-top: 8px;
  }

  .error-text {
    font-size: 13px;
    color: #ef4444;
    padding: 0 24px;
  }

  /* Buttons */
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
    padding: 8px 16px;
    border: 1px solid var(--border);
    color: var(--fg-secondary);
    border-radius: var(--radius-sm);
    font-size: 13px;
    font-weight: 500;
    transition: all var(--transition);
  }

  .btn-outline:hover {
    background: var(--bg-surface-hover);
  }

  .btn-delete {
    background: transparent;
    border: 1px solid var(--border);
    color: var(--fg-tertiary);
    border-radius: var(--radius-sm);
    font-size: 12px;
    padding: 4px 10px;
    transition: all var(--transition);
  }

  .btn-delete:hover {
    background: #dc262622;
    border-color: #dc2626;
    color: #dc2626;
  }

  .rec-container {
    padding: 16px 24px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .rec-intro {
    font-size: 13px;
    color: var(--fg-secondary);
    line-height: 1.5;
  }

  .rec-card {
    padding: 14px;
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .rec-card-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .rec-category {
    font-size: 14px;
    font-weight: 600;
    color: var(--accent);
  }

  .rec-quant {
    font-size: 11px;
    color: var(--fg-tertiary);
    font-family: "JetBrains Mono", monospace;
  }

  .rec-desc {
    font-size: 13px;
    color: var(--fg-secondary);
  }

  .rec-queries {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-top: 4px;
  }

  .rec-query-item {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .rec-search-btn {
    padding: 5px 12px;
    font-size: 12px;
    font-weight: 500;
    border-radius: var(--radius-sm);
    background: var(--accent);
    color: white;
    transition: background var(--transition);
  }

  .rec-search-btn:hover {
    background: var(--accent-hover);
  }

  .rec-origin {
    font-size: 11px;
    color: var(--fg-tertiary);
    white-space: nowrap;
  }

  .loading-text {
    font-size: 13px;
    color: var(--fg-tertiary);
    font-style: italic;
    padding: 24px;
  }

  .rec-loading {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 16px;
    padding: 60px 24px;
    color: var(--fg-secondary);
  }

  .rec-loading p {
    font-size: 14px;
  }

  .rec-spinner {
    width: 32px;
    height: 32px;
    border: 3px solid var(--border);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: rec-spin 0.8s linear infinite;
  }

  @keyframes rec-spin {
    to { transform: rotate(360deg); }
  }

  /* Ablation button */
  .btn-ablate {
    background: rgba(171, 71, 188, 0.15);
    color: #ce93d8;
    border: 1px solid rgba(171, 71, 188, 0.3);
  }
  .btn-ablate:hover {
    background: rgba(171, 71, 188, 0.25);
  }

  /* Inline ablation panel */
  .ablation-inline {
    margin-top: 8px;
    padding: 12px 16px;
    background: rgba(206, 147, 216, 0.08);
    border: 1px solid rgba(206, 147, 216, 0.25);
    border-radius: 8px;
  }

  .ablation-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 6px;
    color: #ce93d8;
    font-size: 14px;
  }

  .ablation-close {
    background: none;
    border: none;
    color: var(--fg-secondary);
    cursor: pointer;
    font-size: 18px;
    padding: 8px 12px;
    border-radius: 4px;
    line-height: 1;
  }

  .ablation-close:hover {
    background: rgba(255, 255, 255, 0.1);
  }

  .ablation-desc {
    font-size: 12px;
    color: var(--fg-secondary);
    margin: 0 0 8px 0;
  }

  .ablation-input-row {
    display: flex;
    gap: 8px;
    margin-bottom: 6px;
  }

  .ablation-hf-input {
    flex: 1;
    padding: 6px 10px;
    border-radius: 6px;
    border: 1px solid var(--border, #333);
    background: var(--bg-card, #1e1e1e);
    color: var(--fg, #eee);
    font-size: 13px;
    outline: none;
  }

  .ablation-hf-input:focus {
    border-color: #ce93d8;
  }

  .ablation-hint {
    font-size: 11px;
    color: var(--fg-secondary);
    margin: 0;
    opacity: 0.7;
  }

  .ablation-progress {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 0;
    color: var(--fg-secondary);
    font-size: 14px;
  }

  .ablation-spinner {
    width: 24px;
    height: 24px;
    border: 3px solid var(--border, #333);
    border-top-color: #ce93d8;
    border-radius: 50%;
    animation: rec-spin 0.8s linear infinite;
    flex-shrink: 0;
  }

  .ablation-result {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 12px 14px;
    border-radius: 8px;
    font-size: 14px;
  }

  .ablation-result.success {
    background: rgba(76, 175, 80, 0.12);
    color: #81c784;
  }

  .ablation-result.error {
    background: rgba(244, 67, 54, 0.12);
    color: #ef9a9a;
  }

  .ablation-result.warning {
    background: rgba(245, 158, 11, 0.12);
    color: #fbbf24;
  }

  .ablation-text {
    min-width: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
