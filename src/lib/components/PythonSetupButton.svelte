<script lang="ts">
  import { runPythonSetup, setupState } from "../stores/python";

  let { packages = [], label = "一鍵設定環境" }: { packages?: string[]; label?: string } = $props();
</script>

<div class="setup">
  <button class="setup-btn" disabled={$setupState.busy} onclick={() => runPythonSetup(packages)}>
    {$setupState.busy ? "處理中..." : label}
  </button>
  {#if $setupState.busy && $setupState.step}
    <p class="setup-step">{$setupState.step}</p>
  {/if}
  {#if $setupState.error}
    <p class="setup-error">{$setupState.error}</p>
  {/if}
</div>

<style>
  .setup {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    min-width: 0;
    max-width: 420px;
  }
  .setup-btn {
    padding: 8px 20px;
    border-radius: var(--radius-sm);
    font-size: 13px;
    font-weight: 500;
    border: 1px solid var(--accent);
    background: var(--accent);
    color: white;
    cursor: pointer;
  }
  .setup-btn:hover:not(:disabled) {
    background: var(--accent-hover);
  }
  .setup-btn:disabled {
    opacity: 0.6;
    cursor: default;
  }
  .setup-step,
  .setup-error {
    margin: 0;
    font-size: 12px;
    text-align: center;
    overflow-wrap: anywhere;
  }
  .setup-step {
    color: var(--fg-secondary);
  }
  .setup-error {
    color: #ef4444;
  }
</style>
