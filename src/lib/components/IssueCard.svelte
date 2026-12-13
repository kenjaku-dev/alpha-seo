<script lang="ts">
  import { openExternalUrl } from '../api';
  import type { Issue } from '../types';

  interface Props {
    issue: Issue;
    defaultExpanded?: boolean;
  }

  let { issue, defaultExpanded = false }: Props = $props();
  let expanded = $state(false);

  $effect(() => {
    expanded = defaultExpanded;
  });

  const metadataEntries = $derived(Object.entries(issue.metadata ?? {}));

  async function handleOpenUrl(event: MouseEvent, url: string) {
    event.stopPropagation();
    try {
      await openExternalUrl(url);
    } catch (err) {
      console.error('Failed to open URL:', err);
    }
  }
</script>

<article class="issue-card sev-border-{issue.severity}">
  <button
    type="button"
    class="issue-toggle"
    aria-expanded={expanded}
    onclick={() => (expanded = !expanded)}
  >
    <span class="issue-chevron" class:open={expanded} aria-hidden="true">▸</span>
    <span class="sev-badge sev-{issue.severity}">{issue.severity}</span>
    <span class="issue-title">{issue.title}</span>
    <span class="issue-code">{issue.code}</span>
    <span class="issue-priority" title="Priority = Severity Weight × Impact Weight">
      P{issue.priorityScore}
    </span>
    <span class="issue-category">{issue.category}</span>
  </button>

  {#if issue.url}
    <div class="issue-url-row">
      <button
        type="button"
        class="issue-url-link"
        onclick={(e) => handleOpenUrl(e, issue.url!)}
        title="Open URL in default browser"
      >
        {issue.url} ↗
      </button>
    </div>
  {/if}

  {#if expanded}
    <div class="issue-details">
      <p class="issue-message">{issue.message}</p>
      <div class="issue-rec-box">
        <strong>Recommendation:</strong>
        <span>{issue.recommendation}</span>
      </div>
      {#if metadataEntries.length > 0}
        <div class="meta-chips">
          {#each metadataEntries as [key, value] (key)}
            <span class="meta-chip">
              <span class="meta-key">{key}:</span>
              <span class="meta-val">{value}</span>
            </span>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
</article>
