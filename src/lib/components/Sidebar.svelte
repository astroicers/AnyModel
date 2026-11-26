<script lang="ts">
  import { activeView, type ViewId } from "../stores/navigation";
  import { engineStatus, isEngineRunning } from "../stores/engine";
  import { activeModel } from "../stores/models";

  const navItems: { id: ViewId; label: string; icon: string }[] = [
    { id: "chat", label: "對話", icon: "💬" },
    { id: "models", label: "模型", icon: "🧠" },
    { id: "video", label: "影片", icon: "🎬" },
    { id: "audio", label: "音訊", icon: "🎵" },
    { id: "settings", label: "設定", icon: "⚙️" },
  ];

  function navigate(id: ViewId) {
    activeView.set(id);
  }
</script>

<aside class="sidebar">
  <div class="sidebar-header">
    <h1 class="logo">LocModel</h1>
    <span class="version">OSS v0.1</span>
  </div>

  <nav class="sidebar-nav">
    {#each navItems as item}
      <button
        class="nav-item"
        class:active={$activeView === item.id}
        onclick={() => navigate(item.id)}
      >
        <span class="nav-icon">{item.icon}</span>
        <span class="nav-label">{item.label}</span>
      </button>
    {/each}
  </nav>

  <div class="sidebar-footer">
    <div class="status-indicator">
      <span class="status-dot" class:online={$isEngineRunning} class:offline={!$isEngineRunning}></span>
      <span class="status-text">
        {#if $isEngineRunning}
          {$engineStatus.model ?? "運行中"}
        {:else}
          引擎未啟動
        {/if}
      </span>
    </div>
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
    font-size: 16px;
    width: 20px;
    text-align: center;
  }

  .nav-label {
    font-weight: 500;
  }

  .sidebar-footer {
    padding: 12px 16px;
    border-top: 1px solid var(--border-subtle);
  }

  .status-indicator {
    display: flex;
    align-items: center;
    gap: 8px;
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
  }

  .status-text {
    font-size: 12px;
    color: var(--fg-tertiary);
  }
</style>
