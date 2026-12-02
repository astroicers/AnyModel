<script lang="ts">
  import "./app.css";
  import Sidebar from "./lib/components/Sidebar.svelte";
  import ChatView from "./lib/components/ChatView.svelte";
  import ModelsView from "./lib/components/ModelsView.svelte";
  import ImageView from "./lib/components/ImageView.svelte";
  import VideoView from "./lib/components/VideoView.svelte";
  import AudioView from "./lib/components/AudioView.svelte";
  import AgentView from "./lib/components/AgentView.svelte";
  import SettingsView from "./lib/components/SettingsView.svelte";
  import PrereqBanner from "./lib/components/PrereqBanner.svelte";
  import { activeView } from "./lib/stores/navigation";
  import { initHardware, hardwareLoading, hardwareError } from "./lib/stores/hardware";
  import { initPython, pythonLoading, pythonError } from "./lib/stores/python";
  import { watchEngine } from "./lib/stores/engine";
  import { initChat } from "./lib/stores/chat";

  initHardware();
  initPython();
  initChat();
  watchEngine();

  let timedOut = $state(false);
  let skipped = $state(false);
  let appLoading = $derived($hardwareLoading || $pythonLoading);

  $effect(() => {
    if (!appLoading) return;
    const timer = setTimeout(() => { timedOut = true; }, 15000);
    return () => clearTimeout(timer);
  });

  function retry() {
    timedOut = false;
    skipped = false;
    initHardware();
    initPython();
  }

  let initError = $derived($hardwareError || $pythonError);
  let showApp = $derived(!appLoading || skipped);
</script>

{#if appLoading && !timedOut && !skipped}
  <div class="loading-screen">
    <div class="loading-content">
      <div class="loading-logo">
        <svg viewBox="0 0 256 256" width="64" height="64">
          <rect width="256" height="256" rx="56" fill="#2B7A78"/>
          <path fill-rule="evenodd" transform="translate(128 134) scale(0.72) translate(-128 -130.5)" d="M20 38H60L91.18 92H164.82L196 38H236L128.0 225.06ZM110.81 126H145.19L128.0 155.78Z" fill="#FFFFFF"/>
        </svg>
      </div>
      <div class="loading-spinner"></div>
      <p class="loading-text">正在初始化系統環境...</p>
      <p class="loading-hint">偵測硬體與 Python 環境中</p>
    </div>
  </div>
{:else if timedOut && appLoading && !skipped}
  <div class="loading-screen">
    <div class="loading-content">
      <div class="loading-logo">
        <svg viewBox="0 0 256 256" width="64" height="64">
          <rect width="256" height="256" rx="56" fill="#2B7A78"/>
          <path fill-rule="evenodd" transform="translate(128 134) scale(0.72) translate(-128 -130.5)" d="M20 38H60L91.18 92H164.82L196 38H236L128.0 225.06ZM110.81 126H145.19L128.0 155.78Z" fill="#FFFFFF"/>
        </svg>
      </div>
      <p class="loading-text">初始化逾時</p>
      <p class="loading-hint">
        {#if initError}
          {initError}
        {:else if $hardwareLoading}
          硬體偵測尚未完成
        {:else}
          Python 環境偵測尚未完成
        {/if}
      </p>
      <div class="timeout-actions">
        <button class="retry-btn" onclick={retry}>重試</button>
        <button class="skip-btn" onclick={() => { skipped = true; }}>略過，繼續使用</button>
      </div>
    </div>
  </div>
{:else}
  <div class="app-layout">
    <Sidebar />
    <main class="main-content">
      <PrereqBanner />
      {#if $activeView === "chat"}
        <ChatView />
      {:else if $activeView === "models"}
        <ModelsView />
      {:else if $activeView === "image"}
        <ImageView />
      {:else if $activeView === "video"}
        <VideoView />
      {:else if $activeView === "audio"}
        <AudioView />
      {:else if $activeView === "agent"}
        <AgentView />
      {:else if $activeView === "settings"}
        <SettingsView />
      {/if}
    </main>
  </div>
{/if}

<style>
  .app-layout {
    display: flex;
    height: 100vh;
    overflow: hidden;
  }

  .main-content {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .loading-screen {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 100vh;
    background: var(--bg);
  }

  .loading-content {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 16px;
  }

  .loading-logo {
    margin-bottom: 8px;
  }

  .loading-spinner {
    width: 32px;
    height: 32px;
    border: 3px solid var(--border);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }

  .loading-text {
    font-size: 16px;
    font-weight: 500;
    color: var(--fg);
  }

  .loading-hint {
    font-size: 13px;
    color: var(--fg-tertiary);
    max-width: 400px;
    text-align: center;
  }

  .timeout-actions {
    display: flex;
    gap: 12px;
    margin-top: 8px;
  }

  .retry-btn {
    padding: 8px 20px;
    border-radius: var(--radius-sm, 6px);
    background: var(--accent, #2B7A78);
    color: white;
    font-size: 14px;
    font-weight: 500;
    cursor: pointer;
  }

  .retry-btn:hover {
    opacity: 0.9;
  }

  .skip-btn {
    padding: 8px 20px;
    border-radius: var(--radius-sm, 6px);
    background: transparent;
    color: var(--fg-secondary, #888);
    border: 1px solid var(--border, #333);
    font-size: 14px;
    cursor: pointer;
  }

  .skip-btn:hover {
    background: var(--bg-surface-hover, #222);
  }

  @keyframes spin {
    to { transform: rotate(360deg); }
  }
</style>
