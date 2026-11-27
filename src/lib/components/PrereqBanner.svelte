<script lang="ts">
  import { onMount } from "svelte";
  import { checkPrerequisites, openPrereqLink, type PrereqIssue } from "../api";

  let issues = $state<PrereqIssue[]>([]);
  let dismissed = $state(false);

  onMount(async () => {
    try {
      issues = await checkPrerequisites();
    } catch (e) {
      console.error("prerequisite check failed", e);
    }
  });
</script>

{#if issues.length > 0 && !dismissed}
  <div class="prereq" role="alert">
    <div class="prereq-list">
      {#each issues as issue (issue.id)}
        <div class="prereq-item">
          <strong>{issue.title}</strong>
          <span>{issue.detail}</span>
          <span class="prereq-link">
            <button class="prereq-btn" onclick={() => openPrereqLink(issue.id)}>前往下載</button>
            <code>{issue.url}</code>
          </span>
        </div>
      {/each}
    </div>
    <button class="prereq-close" aria-label="暫時關閉提醒" onclick={() => (dismissed = true)}>✕</button>
  </div>
{/if}

<style>
  .prereq {
    --warn-fg: #92400e;
    --warn-bg: #fef3c7;
    --warn-border: #f59e0b;
    display: flex;
    gap: 12px;
    align-items: flex-start;
    padding: 12px 16px;
    background: var(--warn-bg);
    color: var(--warn-fg);
    border-bottom: 1px solid var(--warn-border);
    font-size: 13px;
  }
  @media (prefers-color-scheme: dark) {
    .prereq {
      --warn-fg: #fcd34d;
      --warn-bg: #3a2a0a;
      --warn-border: #b45309;
    }
  }
  .prereq-list {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .prereq-item {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .prereq-link {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin-top: 4px;
  }
  .prereq-link code {
    user-select: all;
    overflow-wrap: anywhere;
    opacity: 0.85;
  }
  .prereq-btn {
    border: 1px solid var(--warn-border);
    background: transparent;
    color: inherit;
    border-radius: var(--radius-sm);
    padding: 2px 10px;
    cursor: pointer;
  }
  .prereq-close {
    border: none;
    background: transparent;
    color: inherit;
    cursor: pointer;
    font-size: 14px;
  }
</style>
