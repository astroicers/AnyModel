<script lang="ts">
  import "./app.css";
  import Sidebar from "./lib/components/Sidebar.svelte";
  import ChatView from "./lib/components/ChatView.svelte";
  import { activeView } from "./lib/stores/navigation";
</script>

<div class="app-layout">
  <Sidebar />
  <main class="main-content">
    {#if $activeView === "chat"}
      <ChatView />
    {:else if $activeView === "models"}
      <div class="placeholder">
        <h2>模型管理</h2>
        <p>瀏覽、下載和管理本地 AI 模型</p>
      </div>
    {:else if $activeView === "video"}
      <div class="placeholder">
        <h2>影片生成</h2>
        <p>使用本地模型生成 AI 影片</p>
      </div>
    {:else if $activeView === "audio"}
      <div class="placeholder">
        <h2>音訊處理</h2>
        <p>音源分離、語音辨識等工具</p>
      </div>
    {:else if $activeView === "settings"}
      <div class="placeholder">
        <h2>設定</h2>
        <p>應用程式與引擎設定</p>
      </div>
    {/if}
  </main>
</div>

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

  .placeholder {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    color: var(--fg-secondary);
  }

  .placeholder h2 {
    font-size: 20px;
    font-weight: 600;
    color: var(--fg);
  }

  .placeholder p {
    font-size: 14px;
  }
</style>
