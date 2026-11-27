<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { engineStatus, lanMode, lanToken, lanLocalIp } from "../stores/engine";
  import { gpuStore, recommendationsStore, systemHardwareStore, hardwareLoading } from "../stores/hardware";
  import {
    savedPort, savedGpuLayers, savedContextLength,
    savedThreads, savedTheme, savedLanguage,
  } from "../stores/settings";
  import { open } from "@tauri-apps/plugin-dialog";
  import * as api from "../api";
  import { pythonEnvStore, pythonLoading } from "../stores/python";
  import PythonSetupButton from "./PythonSetupButton.svelte";

  let llamaPort = $state($savedPort);
  let gpuLayers = $state($savedGpuLayers);
  let contextLength = $state($savedContextLength);
  let threads = $state($savedThreads);
  let modelsDir = $state("");
  let theme = $state($savedTheme);
  let language = $state($savedLanguage);

  $effect(() => { savedPort.set(llamaPort); });
  $effect(() => { savedGpuLayers.set(gpuLayers); });
  $effect(() => { savedContextLength.set(contextLength); });
  $effect(() => { savedThreads.set(threads); });
  $effect(() => { savedTheme.set(theme); });
  $effect(() => { savedLanguage.set(language); });
  let appVersion = $state("0.1.0");

  let engineInfo = $state<api.EngineInfo | null>(null);
  let isInstalling = $state(false);
  let installProgress = $state(0);
  let installMsg = $state("");
  let dataPaths = $state<api.DataPaths | null>(null);

  const isTauri = typeof window !== "undefined" && !!(window as any).__TAURI_INTERNALS__;

  let tokenCopied = $state(false);

  const sections = [
    { id: "hardware", label: "硬體資訊" },
    { id: "engine", label: "推理引擎" },
    { id: "lan", label: "區域網路" },
    { id: "storage", label: "儲存路徑" },
    { id: "appearance", label: "外觀" },
    { id: "about", label: "關於" },
  ];

  let activeSection = $state("engine");

  $effect(() => {
    if (isTauri) {
      api.getAppVersion().then((v) => { appVersion = v; });
      api.scanModels().then((m) => { modelsDir = m.models_dir; });
      api.checkEngine().then((e) => { engineInfo = e; });
      api.getDataPaths().then((p) => { dataPaths = p; });
    }
  });

  async function handleInstallEngine() {
    if (isInstalling) return;
    isInstalling = true;
    installProgress = 0;
    installMsg = "準備中...";

    const unlisten = await listen<{ progress: number; message: string }>(
      "engine-install-progress",
      (event) => {
        installProgress = event.payload.progress;
        installMsg = event.payload.message;
      },
    );

    try {
      await api.installEngine();
      engineInfo = await api.checkEngine();
      installMsg = "安裝完成！";
    } catch (e) {
      installMsg = `安裝失敗: ${e}`;
    } finally {
      isInstalling = false;
      unlisten();
    }
  }

  $effect(() => {
    if (theme === "system") {
      document.documentElement.removeAttribute("data-theme");
    } else {
      document.documentElement.setAttribute("data-theme", theme);
    }
  });

  async function saveModelsDir() {
    if (isTauri && modelsDir) {
      try {
        await api.setModelsDir(modelsDir);
      } catch {}
    }
  }

  async function pickModelsDir() {
    if (!isTauri) return;
    const selected = await open({ title: "選擇模型目錄", directory: true });
    if (selected) {
      modelsDir = selected as string;
      await saveModelsDir();
    }
  }

</script>

<div class="settings-page">
  <header class="page-header">
    <h2>設定</h2>
  </header>

  <div class="settings-layout">
    <nav class="settings-nav">
      {#each sections as section}
        <button
          class="settings-nav-item"
          class:active={activeSection === section.id}
          onclick={() => (activeSection = section.id)}
        >
          {section.label}
        </button>
      {/each}
    </nav>

    <div class="settings-content">
      {#if activeSection === "hardware"}
        <section class="settings-section">
          <h3>硬體偵測</h3>
          <p class="section-desc">自動偵測系統硬體規格，推薦適合的模型</p>

          {#if $hardwareLoading}
            <div class="hw-loading">
              <div class="hw-spinner"></div>
              <p>正在偵測硬體...</p>
            </div>
          {:else if $systemHardwareStore}
            <div class="hw-grid">
              <div class="hw-card">
                <span class="hw-label">CPU</span>
                <span class="hw-value">{$systemHardwareStore.cpu_name}</span>
                <span class="hw-detail">{$systemHardwareStore.cpu_cores} 核心</span>
              </div>
              <div class="hw-card">
                <span class="hw-label">記憶體</span>
                <span class="hw-value">{($systemHardwareStore.ram_total_mb / 1024).toFixed(1)} GB</span>
                <span class="hw-detail">可用 {($systemHardwareStore.ram_available_mb / 1024).toFixed(1)} GB</span>
              </div>
              <div class="hw-card">
                <span class="hw-label">磁碟空間</span>
                <span class="hw-value">{$systemHardwareStore.disk_free_gb.toFixed(0)} GB 可用</span>
              </div>
              {#each $systemHardwareStore.gpus as gpu}
                <div class="hw-card" class:nvidia={gpu.vendor === "NVIDIA"}>
                  <span class="hw-label">GPU</span>
                  <span class="hw-value">{gpu.name}</span>
                  <span class="hw-detail">
                    {gpu.vram_mb > 0 ? `${(gpu.vram_mb / 1024).toFixed(1)} GB VRAM` : "VRAM 未偵測"}
                    {gpu.cuda_available ? " · CUDA" : ""}
                    {gpu.cuda_compute ? ` · SM ${gpu.cuda_compute}` : ""}
                  </span>
                  {#if gpu.tensor_cores}
                    <span class="hw-detail tc-info" class:tc-throttled={gpu.tensor_cores.throttled}>
                      {#if gpu.tensor_cores.available}
                        Tensor Core {gpu.tensor_cores.generation_name}
                        {#if gpu.tensor_cores.throttled}
                          <span class="tc-badge throttled">限速中</span>
                        {:else}
                          <span class="tc-badge full">完整效能</span>
                        {/if}
                      {:else}
                        無 Tensor Core
                      {/if}
                    </span>
                    {#if gpu.tensor_cores.throttle_note}
                      <span class="hw-note">{gpu.tensor_cores.throttle_note}</span>
                    {/if}
                  {/if}
                </div>
              {/each}
            </div>

            {#if $recommendationsStore.length > 0}
              <h4 class="rec-title">推薦模型</h4>
              {#each $recommendationsStore as rec}
                <div class="rec-card">
                  <div class="rec-header">
                    <span class="rec-category">{rec.category}</span>
                    <span class="rec-quant">推薦量化: {rec.recommended_quant}</span>
                  </div>
                  <p class="rec-desc">{rec.description}</p>
                  <div class="rec-examples">
                    {#each rec.examples as ex}
                      <span class="rec-example">{ex}</span>
                    {/each}
                  </div>
                </div>
              {/each}
            {/if}
          {:else}
            <p class="loading-text">無法偵測硬體</p>
          {/if}
        </section>
      {:else if activeSection === "engine"}
        <section class="settings-section">
          <h3>推理引擎設定</h3>
          <p class="section-desc">配置 llama.cpp 推理伺服器的運行參數</p>

          <div class="setting-row">
            <div class="setting-info">
              <label for="s-port">API 埠號</label>
              <span class="setting-hint">llama-server 監聽的本機埠號</span>
            </div>
            <input id="s-port" type="number" bind:value={llamaPort} min="1024" max="65535" class="setting-input narrow" />
          </div>

          <div class="setting-row">
            <div class="setting-info">
              <label for="s-gpu">GPU 層數</label>
              <span class="setting-hint">-1 = 全部載入 GPU，0 = 純 CPU</span>
            </div>
            <input id="s-gpu" type="number" bind:value={gpuLayers} min="-1" max="200" class="setting-input narrow" />
          </div>

          <div class="setting-row">
            <div class="setting-info">
              <label for="s-ctx">上下文長度</label>
              <span class="setting-hint">Token 數量上限（影響記憶體用量）</span>
            </div>
            <select id="s-ctx" bind:value={contextLength} class="setting-input">
              <option value={2048}>2048</option>
              <option value={4096}>4096</option>
              <option value={8192}>8192</option>
              <option value={16384}>16384</option>
              <option value={32768}>32768</option>
            </select>
          </div>

          <div class="setting-row">
            <div class="setting-info">
              <label for="s-threads">CPU 執行緒</label>
              <span class="setting-hint">0 = 自動偵測</span>
            </div>
            <input id="s-threads" type="number" bind:value={threads} min="0" max="128" class="setting-input narrow" />
          </div>

          <div class="setting-row">
            <div class="setting-info">
              <span class="setting-label">引擎狀態</span>
              <span class="setting-hint">{$engineStatus.running ? `運行中 — ${$engineStatus.model}` : "未啟動"}</span>
            </div>
            <span class="status-badge" class:running={$engineStatus.running}>
              {$engineStatus.running ? "運行中" : "已停止"}
            </span>
          </div>

          <div class="setting-row">
            <div class="setting-info">
              <span class="setting-label">llama.cpp 安裝</span>
              <span class="setting-hint">
                {#if engineInfo?.installed && engineInfo.cuda_runtime_missing}
                  已安裝 ({engineInfo.version})，但缺少 CUDA runtime，目前只能用 CPU 執行。補裝後才會使用顯示卡（約 391 MB）。
                {:else if engineInfo?.installed}
                  已安裝 ({engineInfo.version}) — {engineInfo.path}
                {:else}
                  未安裝。點擊右側按鈕自動下載安裝。
                {/if}
              </span>
            </div>
            {#if engineInfo?.installed && engineInfo.cuda_runtime_missing}
              <button class="btn-install" onclick={handleInstallEngine} disabled={isInstalling}>
                {isInstalling ? `${installProgress}%` : "補裝 CUDA runtime"}
              </button>
            {:else if engineInfo?.installed}
              <span class="status-badge running">已安裝</span>
            {:else}
              <button class="btn-install" onclick={handleInstallEngine} disabled={isInstalling}>
                {isInstalling ? `${installProgress}%` : "安裝"}
              </button>
            {/if}
          </div>

          {#if isInstalling}
            <div class="install-progress">
              <div class="install-bar">
                <div class="install-fill" style="width: {installProgress}%"></div>
              </div>
              <span class="install-msg">{installMsg}</span>
            </div>
          {:else if installMsg && installMsg !== "準備中..."}
            <!-- Keep the outcome visible, including why an install was refused. -->
            <div class="install-progress">
              <span class="install-msg">{installMsg}</span>
            </div>
          {/if}
        </section>
      {:else if activeSection === "lan"}
        <section class="settings-section">
          <h3>區域網路存取</h3>
          <p class="section-desc">允許同一網路上的其他裝置（手機、筆電）存取本機 AI 服務</p>

          <div class="setting-row">
            <div class="setting-info">
              <span class="setting-label">啟用 LAN 存取</span>
              <span class="setting-hint">開啟後引擎將監聽 0.0.0.0，接受區域網路連線（需重新啟動引擎）</span>
            </div>
            <button
              class="toggle-btn"
              class:on={$lanMode}
              onclick={async () => {
                const next = !$lanMode;
                lanMode.set(next);
                if (next) {
                  const token = await api.generateLanToken();
                  lanToken.set(token);
                  const ip = await api.getLocalIp();
                  lanLocalIp.set(ip);
                } else {
                  lanToken.set("");
                }
              }}
            >
              <span class="toggle-knob"></span>
            </button>
          </div>

          {#if $lanMode}
            <div class="lan-info-card">
              <div class="lan-row">
                <span class="lan-label">連線網址</span>
                <code class="lan-value">http://{$lanLocalIp}:{llamaPort}/v1</code>
              </div>
              <div class="lan-row">
                <span class="lan-label">Bearer Token</span>
                <div class="lan-token-row">
                  <code class="lan-value token">{$lanToken}</code>
                  <button class="copy-token-btn" onclick={() => {
                    navigator.clipboard.writeText($lanToken).catch(() => {});
                    tokenCopied = true;
                    setTimeout(() => { tokenCopied = false; }, 2000);
                  }}>
                    {tokenCopied ? "已複製" : "複製"}
                  </button>
                </div>
              </div>
              <div class="lan-warning">
                所有連入的請求必須在 Header 帶上 <code>Authorization: Bearer {$lanToken}</code> 才會被接受。
              </div>
            </div>
          {/if}
        </section>
      {:else if activeSection === "storage"}
        <section class="settings-section">
          <h3>儲存路徑</h3>
          <p class="section-desc">所有資料統一存放於同一根目錄下</p>

          {#if dataPaths}
            <div class="setting-row">
              <div class="setting-info">
                <span class="setting-label">資料根目錄</span>
                <span class="setting-hint">{dataPaths.data_root}</span>
              </div>
            </div>

            <div class="paths-grid">
              <div class="path-card">
                <span class="path-label">模型</span>
                <code class="path-value">{dataPaths.models_dir}</code>
              </div>
              <div class="path-card">
                <span class="path-label">推理引擎</span>
                <code class="path-value">{dataPaths.engines_dir}</code>
              </div>
              <div class="path-card">
                <span class="path-label">Python 環境</span>
                <code class="path-value">{dataPaths.python_env_dir}</code>
                {#if !$pythonLoading}
                  {#if $pythonEnvStore?.python_found}
                    <span class="path-label">Python {$pythonEnvStore.python_version}，已安裝 {$pythonEnvStore.installed_packages.length} 個套件</span>
                  {:else}
                    <PythonSetupButton label="建立 Python 環境" />
                  {/if}
                {/if}
              </div>
            </div>
          {:else}
            <p class="loading-text">載入中...</p>
          {/if}

          <div class="setting-row" style="margin-top: 1rem;">
            <div class="setting-info">
              <label for="s-dir">模型目錄</label>
              <span class="setting-hint">可單獨指定模型掃描路徑</span>
            </div>
            <div class="dir-row">
              <input id="s-dir" type="text" bind:value={modelsDir} class="setting-input wide" onblur={saveModelsDir} />
              <button class="btn-browse" onclick={pickModelsDir}>瀏覽</button>
            </div>
          </div>
        </section>
      {:else if activeSection === "appearance"}
        <section class="settings-section">
          <h3>外觀</h3>
          <p class="section-desc">介面語言與佈景主題</p>

          <div class="setting-row">
            <div class="setting-info">
              <label for="s-theme">佈景主題</label>
            </div>
            <select id="s-theme" bind:value={theme} class="setting-input">
              <option value="system">跟隨系統</option>
              <option value="light">淺色</option>
              <option value="dark">深色</option>
            </select>
          </div>

          <div class="setting-row">
            <div class="setting-info">
              <label for="s-lang">語言</label>
            </div>
            <select id="s-lang" bind:value={language} class="setting-input">
              <option value="zh-TW">繁體中文</option>
              <option value="en">English</option>
            </select>
          </div>
        </section>
      {:else if activeSection === "about"}
        <section class="settings-section">
          <h3>關於 AnyModel</h3>
          <div class="about-info">
            <div class="about-row">
              <span>版本</span>
              <span class="mono">{appVersion}</span>
            </div>
            <div class="about-row">
              <span>框架</span>
              <span class="mono">Tauri 2.12 + Svelte 5</span>
            </div>
            <div class="about-row">
              <span>推理引擎</span>
              <span class="mono">llama.cpp (sidecar)</span>
            </div>
            <div class="about-row">
              <span>授權</span>
              <span class="mono">MIT</span>
            </div>
          </div>
          <div class="about-privacy">
            <h4>隱私承諾</h4>
            <ul>
              <li>所有 AI 推理在本機執行</li>
              <li>無遙測、無裝置指紋收集</li>
              <li>首次使用需下載模型，之後完全離線</li>
              <li>原始碼完全公開可審計</li>
            </ul>
          </div>
        </section>
      {/if}
    </div>
  </div>
</div>

<style>
  .settings-page {
    flex: 1;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .page-header {
    padding: 20px 24px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .page-header h2 {
    font-size: 18px;
    font-weight: 600;
  }

  .settings-layout {
    flex: 1;
    display: flex;
    overflow: hidden;
  }

  .settings-nav {
    width: 200px;
    min-width: 200px;
    padding: 12px;
    border-right: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .settings-nav-item {
    padding: 8px 12px;
    font-size: 13px;
    font-weight: 500;
    border-radius: var(--radius-sm);
    text-align: left;
    color: var(--fg-secondary);
    transition: all var(--transition);
  }

  .settings-nav-item:hover {
    background: var(--bg-surface-hover);
  }

  .settings-nav-item.active {
    background: var(--bg-surface);
    color: var(--fg);
  }

  .settings-content {
    flex: 1;
    overflow-y: auto;
    padding: 24px;
    min-width: 0;
  }

  .settings-section {
    max-width: 640px;
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  .settings-section h3 {
    font-size: 16px;
    font-weight: 600;
  }

  .section-desc {
    font-size: 13px;
    color: var(--fg-secondary);
    margin-top: -12px;
  }

  .setting-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    padding: 12px 0;
    border-bottom: 1px solid var(--border-subtle);
  }

  .setting-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .setting-info label,
  .setting-label {
    font-size: 14px;
    font-weight: 500;
    color: var(--fg);
  }

  .setting-hint {
    font-size: 12px;
    color: var(--fg-tertiary);
  }

  .setting-input {
    padding: 6px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg-surface);
    color: var(--fg);
    font-size: 13px;
    font-family: inherit;
    outline: none;
    transition: border-color var(--transition);
  }

  .setting-input:focus {
    border-color: var(--accent);
  }

  .setting-input.narrow {
    width: 100px;
    text-align: right;
  }

  .setting-input.wide {
    flex: 1;
    min-width: 200px;
    font-family: "JetBrains Mono", monospace;
    font-size: 12px;
  }

  .paths-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 10px;
    margin-top: 8px;
  }

  .path-card {
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    padding: 10px 14px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .path-label {
    font-size: 12px;
    font-weight: 600;
    color: var(--fg-secondary);
    text-transform: uppercase;
    letter-spacing: 0.03em;
  }

  .path-value {
    font-size: 12px;
    color: var(--fg-muted);
    word-break: break-all;
  }

  .dir-row {
    display: flex;
    gap: 8px;
    flex: 1;
    min-width: 200px;
  }

  .btn-browse {
    padding: 6px 14px;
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

  .status-badge {
    font-size: 12px;
    padding: 4px 10px;
    border-radius: 100px;
    font-weight: 500;
    background: var(--bg-surface-hover);
    color: var(--fg-tertiary);
  }

  .status-badge.running {
    background: #dcfce7;
    color: #16a34a;
  }

  @media (prefers-color-scheme: dark) {
    :global(:root:not([data-theme="light"])) .status-badge.running {
      background: #14532d;
      color: #4ade80;
    }
  }

  :global(:root[data-theme="dark"]) .status-badge.running {
    background: #14532d;
    color: #4ade80;
  }

  .about-info {
    display: flex;
    flex-direction: column;
    gap: 1px;
    background: var(--border-subtle);
    border-radius: var(--radius-sm);
    overflow: hidden;
  }

  .about-row {
    display: flex;
    justify-content: space-between;
    padding: 10px 14px;
    background: var(--bg-surface);
    font-size: 13px;
  }

  .mono {
    font-family: "JetBrains Mono", monospace;
    font-size: 12px;
    color: var(--fg-secondary);
  }

  .about-privacy {
    padding: 16px;
    background: var(--accent-subtle);
    border-radius: var(--radius-sm);
  }

  .about-privacy h4 {
    font-size: 13px;
    font-weight: 600;
    color: var(--accent);
    margin-bottom: 8px;
  }

  .about-privacy ul {
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .about-privacy li {
    font-size: 13px;
    color: var(--fg-secondary);
    padding-left: 16px;
    position: relative;
  }

  .about-privacy li::before {
    content: "";
    position: absolute;
    left: 2px;
    top: 4px;
    width: 8px;
    height: 5px;
    border-left: 2px solid var(--accent);
    border-bottom: 2px solid var(--accent);
    transform: rotate(-45deg);
  }

  .hw-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: 12px;
  }

  .hw-card {
    padding: 14px;
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .hw-card.nvidia {
    border-color: #76b900;
  }

  .hw-label {
    font-size: 11px;
    font-weight: 600;
    color: var(--fg-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.5px;
  }

  .hw-value {
    font-size: 14px;
    font-weight: 600;
    color: var(--fg);
  }

  .hw-detail {
    font-size: 12px;
    color: var(--fg-secondary);
  }

  .tc-info {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .tc-badge {
    font-size: 10px;
    padding: 1px 6px;
    border-radius: 3px;
    font-weight: 600;
  }

  .tc-badge.throttled {
    background: rgba(255, 170, 0, 0.15);
    color: #ffaa00;
  }

  .tc-badge.full {
    background: rgba(76, 175, 80, 0.15);
    color: #4caf50;
  }

  .hw-note {
    font-size: 11px;
    color: var(--fg-secondary);
    opacity: 0.8;
    line-height: 1.4;
  }

  .rec-title {
    font-size: 14px;
    font-weight: 600;
    margin-top: 8px;
  }

  .rec-card {
    padding: 12px;
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .rec-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .rec-category {
    font-size: 13px;
    font-weight: 600;
    color: var(--accent);
  }

  .rec-quant {
    font-size: 11px;
    color: var(--fg-tertiary);
    font-family: "JetBrains Mono", monospace;
  }

  .rec-desc {
    font-size: 12px;
    color: var(--fg-secondary);
  }

  .rec-examples {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .rec-example {
    padding: 2px 8px;
    font-size: 11px;
    border-radius: 100px;
    background: var(--bg-surface-hover);
    color: var(--fg-secondary);
    font-family: "JetBrains Mono", monospace;
  }

  .loading-text {
    font-size: 13px;
    color: var(--fg-tertiary);
    font-style: italic;
  }

  .hw-loading {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
    padding: 40px;
    color: var(--fg-secondary);
  }

  .hw-loading p { font-size: 13px; }

  .hw-spinner {
    width: 28px;
    height: 28px;
    border: 3px solid var(--border);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: hw-spin 0.8s linear infinite;
  }

  @keyframes hw-spin { to { transform: rotate(360deg); } }

  .btn-install {
    padding: 6px 16px;
    background: var(--accent);
    color: white;
    border-radius: var(--radius-sm);
    font-size: 13px;
    font-weight: 500;
    white-space: nowrap;
  }

  .btn-install:hover:not(:disabled) {
    background: var(--accent-hover);
  }

  .btn-install:disabled {
    opacity: 0.6;
    cursor: default;
  }

  .install-progress {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .install-bar {
    height: 4px;
    background: var(--bg-surface-hover);
    border-radius: 2px;
    overflow: hidden;
  }

  .install-fill {
    height: 100%;
    background: var(--accent);
    transition: width 0.3s;
  }

  .install-msg {
    font-size: 12px;
    color: var(--fg-tertiary);
  }

  .toggle-btn {
    width: 44px;
    height: 24px;
    border-radius: 12px;
    background: var(--bg-surface-hover);
    position: relative;
    transition: background var(--transition);
    flex-shrink: 0;
  }

  .toggle-btn.on {
    background: var(--accent);
  }

  .toggle-knob {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    background: white;
    transition: transform var(--transition);
    box-shadow: 0 1px 3px rgba(0,0,0,0.2);
  }

  .toggle-btn.on .toggle-knob {
    transform: translateX(20px);
  }

  .lan-info-card {
    padding: 16px;
    background: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .lan-row {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .lan-label {
    font-size: 11px;
    font-weight: 600;
    color: var(--fg-tertiary);
    text-transform: uppercase;
    letter-spacing: 0.5px;
  }

  .lan-value {
    font-size: 13px;
    font-family: "JetBrains Mono", monospace;
    color: var(--fg);
    padding: 6px 10px;
    background: var(--bg);
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
  }

  .lan-value.token {
    word-break: break-all;
  }

  .lan-token-row {
    display: flex;
    gap: 8px;
    align-items: center;
  }

  .copy-token-btn {
    padding: 6px 14px;
    font-size: 12px;
    font-weight: 500;
    border-radius: var(--radius-sm);
    background: var(--accent);
    color: white;
    white-space: nowrap;
    flex-shrink: 0;
  }

  .copy-token-btn:hover {
    background: var(--accent-hover);
  }

  .lan-warning {
    font-size: 12px;
    color: var(--fg-tertiary);
    line-height: 1.5;
    padding: 10px 12px;
    background: var(--accent-subtle);
    border-radius: var(--radius-sm);
  }

  .lan-warning code {
    font-size: 11px;
    padding: 1px 4px;
    background: var(--bg-surface-hover);
    border-radius: 3px;
    font-family: "JetBrains Mono", monospace;
  }
</style>
