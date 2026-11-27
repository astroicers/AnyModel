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
  import { initHardware } from "./lib/stores/hardware";
  import { initPython } from "./lib/stores/python";
  import { watchEngine } from "./lib/stores/engine";

  initHardware();
  initPython();
  watchEngine();
</script>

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
</style>
