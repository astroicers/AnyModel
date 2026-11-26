<script lang="ts">
  export type IconName =
    | "chat"
    | "brain"
    | "video"
    | "music"
    | "settings"
    | "robot"
    | "package"
    | "gpu"
    | "image"
    | "mic"
    | "waveform";

  let { name, size = 20 }: { name: IconName; size?: number } = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="1.75"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  class="icon"
>
  {#if name === "chat"}
    <path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z" />
  {:else if name === "brain"}
    <path d="M12 2C9 2 6.5 4 6 7c-2 .5-3.5 2.5-3.5 4.5C2.5 14 4 16 6 16.5V20h12v-3.5c2-.5 3.5-2.5 3.5-4.5 0-2-1.5-4-3.5-4.5C17.5 4 15 2 12 2z" />
    <path d="M9 10h.01M15 10h.01M9 16h6" />
  {:else if name === "video"}
    <rect x="1" y="5" width="15" height="14" rx="2" />
    <polygon points="23,7 16,12 23,17" fill="currentColor" stroke="none" />
  {:else if name === "music"}
    <path d="M9 18V5l12-2v13" />
    <circle cx="6" cy="18" r="3" />
    <circle cx="18" cy="16" r="3" />
  {:else if name === "settings"}
    <circle cx="12" cy="12" r="3" />
    <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09a1.65 1.65 0 0 0-1.08-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09a1.65 1.65 0 0 0 1.51-1.08 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" />
  {:else if name === "robot"}
    <rect x="4" y="8" width="16" height="12" rx="2" />
    <path d="M12 8V4M9 14h.01M15 14h.01" />
    <circle cx="12" cy="4" r="1" fill="currentColor" />
    <path d="M2 12v4M22 12v4" />
  {:else if name === "package"}
    <path d="M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16z" />
    <path d="M3.27 6.96L12 12.01l8.73-5.05M12 22.08V12" />
  {:else if name === "gpu"}
    <rect x="2" y="6" width="20" height="12" rx="2" />
    <path d="M7 9v6M11 9v6M15 9v6" />
  {:else if name === "image"}
    <rect x="3" y="3" width="18" height="18" rx="2" />
    <circle cx="8.5" cy="8.5" r="1.5" />
    <path d="M21 15l-5-5L5 21" />
  {:else if name === "mic"}
    <path d="M12 1a3 3 0 0 0-3 3v8a3 3 0 0 0 6 0V4a3 3 0 0 0-3-3z" />
    <path d="M19 10v2a7 7 0 0 1-14 0v-2M12 19v4M8 23h8" />
  {:else if name === "waveform"}
    <path d="M2 12h2M6 8v8M10 4v16M14 8v8M18 10v4M22 12h-2" />
  {/if}
</svg>

<style>
  .icon {
    display: inline-block;
    vertical-align: middle;
    flex-shrink: 0;
  }
</style>
