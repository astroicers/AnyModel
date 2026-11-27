<script lang="ts">
  import { activeView, type ViewId } from "../stores/navigation";
  import { engineStatus, isEngineRunning } from "../stores/engine";
  import { activeModel } from "../stores/models";
  import Icon, { type IconName } from "./Icon.svelte";

  const mainNav: { id: ViewId; label: string; icon: IconName }[] = [
    { id: "chat", label: "對話", icon: "chat" },
    { id: "models", label: "模型", icon: "brain" },
  ];

  const toolsNav: { id: ViewId; label: string; icon: IconName }[] = [
    { id: "image", label: "畫圖", icon: "image" },
    { id: "video", label: "影片", icon: "video" },
    { id: "audio", label: "音訊", icon: "music" },
    { id: "agent", label: "Agent", icon: "robot" },
  ];

  const bottomNav: { id: ViewId; label: string; icon: IconName }[] = [
    { id: "settings", label: "設定", icon: "settings" },
  ];

  function navigate(id: ViewId) {
    activeView.set(id);
  }
</script>

<aside class="sidebar">
  <div class="sidebar-header">
    <h1 class="logo">AnyModel</h1>
    <span class="version">v0.1</span>
  </div>

  <nav class="sidebar-nav">
    {#each mainNav as item}
      <button
        class="nav-item"
        class:active={$activeView === item.id}
        onclick={() => navigate(item.id)}
      >
        <span class="nav-icon"><Icon name={item.icon} size={18} /></span>
        <span class="nav-label">{item.label}</span>
      </button>
    {/each}

    <div class="nav-divider">
      <span class="nav-divider-label">工具</span>
    </div>

    {#each toolsNav as item}
      <button
        class="nav-item"
        class:active={$activeView === item.id}
        onclick={() => navigate(item.id)}
      >
        <span class="nav-icon"><Icon name={item.icon} size={18} /></span>
        <span class="nav-label">{item.label}</span>
      </button>
    {/each}

    <div class="nav-spacer"></div>

    {#each bottomNav as item}
      <button
        class="nav-item"
        class:active={$activeView === item.id}
        onclick={() => navigate(item.id)}
      >
        <span class="nav-icon"><Icon name={item.icon} size={18} /></span>
        <span class="nav-label">{item.label}</span>
      </button>
    {/each}
  </nav>

  <div class="sidebar-footer">
    <button class="status-btn" onclick={() => navigate($isEngineRunning ? "chat" : "models")}>
      <span class="status-dot" class:online={$isEngineRunning} class:offline={!$isEngineRunning}></span>
      <span class="status-label">
        {#if $isEngineRunning}
          <span class="status-model">{$engineStatus.model ?? "運行中"}</span>
        {:else}
          <span class="status-off">未啟動</span>
          <span class="status-hint">點擊啟動模型</span>
        {/if}
      </span>
    </button>
  </div>
</aside>

<style>
  .sidebar {
    width: 220px;
    min-width: 220px;
    height: 100vh;
    background: var(--bg-sidebar);
    border-right: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    user-select: none;
  }

  .sidebar-header {
    padding: 20px 16px 16px;
    display: flex;
    align-items: baseline;
    gap: 8px;
  }

  .logo {
    font-size: 18px;
    font-weight: 700;
    letter-spacing: -0.02em;
    color: var(--fg);
  }

  .version {
    font-size: 11px;
    color: var(--fg-tertiary);
    font-weight: 500;
  }

  .sidebar-nav {
    flex: 1;
    padding: 4px 8px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    overflow-y: auto;
  }

  .nav-divider {
    padding: 12px 12px 4px;
  }

  .nav-divider-label {
    font-size: 10px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: var(--fg-tertiary);
  }

  .nav-spacer {
    flex: 1;
  }

  .nav-item {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    transition: background var(--transition);
    color: var(--fg-secondary);
    font-size: 14px;
    text-align: left;
  }

  .nav-item:hover {
    background: var(--bg-surface-hover);
  }

  .nav-item.active {
    background: var(--bg-surface);
    color: var(--fg);
    box-shadow: var(--shadow-sm);
  }

  .nav-icon {
    width: 20px;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .nav-label {
    font-weight: 500;
  }

  .sidebar-footer {
    padding: 8px;
    border-top: 1px solid var(--border-subtle);
  }

  .status-btn {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    text-align: left;
    transition: background var(--transition);
  }

  .status-btn:hover {
    background: var(--bg-surface-hover);
  }

  .status-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .status-dot.offline {
    background: var(--fg-tertiary);
  }

  .status-dot.online {
    background: #22c55e;
    box-shadow: 0 0 6px #22c55e80;
  }

  .status-label {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .status-model {
    font-size: 12px;
    font-weight: 500;
    color: var(--fg-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .status-off {
    font-size: 12px;
    color: var(--fg-tertiary);
  }

  .status-hint {
    font-size: 10px;
    color: var(--accent);
  }
</style>
