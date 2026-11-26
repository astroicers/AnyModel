<script lang="ts">
  import { engineStatus } from "../stores/engine";
  import { open } from "@tauri-apps/plugin-dialog";
  import * as api from "../api";

  let llamaPort = $state(7860);
  let gpuLayers = $state(-1);
  let contextLength = $state(4096);
  let threads = $state(0);
  let modelsDir = $state("");
  let theme = $state<"system" | "light" | "dark">("system");
  let language = $state<"zh-TW" | "zh-CN" | "en">("zh-TW");
  let appVersion = $state("0.1.0-dev");

  const isTauri = typeof window !== "undefined" && "__TAURI__" in window;

  const sections = [
    { id: "engine", label: "推理引擎" },
    { id: "storage", label: "儲存路徑" },
    { id: "appearance", label: "外觀" },
    { id: "about", label: "關於" },
  ];

  let activeSection = $state("engine");

  $effect(() => {
    if (isTauri) {
      api.getAppVersion().then((v) => { appVersion = v; });
      api.scanModels().then((m) => { modelsDir = m.models_dir; });
    }
  });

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
      {#if activeSection === "engine"}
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
        </section>
      {:else if activeSection === "storage"}
        <section class="settings-section">
          <h3>儲存路徑</h3>
          <p class="section-desc">設定模型和輸出檔案的儲存位置</p>

          <div class="setting-row">
            <div class="setting-info">
              <label for="s-dir">模型目錄</label>
              <span class="setting-hint">GGUF 和 safetensors 模型存放位置</span>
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
              <option value="zh-CN">简体中文</option>
              <option value="en">English</option>
            </select>
          </div>
        </section>
      {:else if activeSection === "about"}
        <section class="settings-section">
          <h3>關於 LocModel OSS</h3>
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
</style>
