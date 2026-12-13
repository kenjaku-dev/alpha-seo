<script lang="ts">
  import type { ScanProgressPayload } from '../types';

  interface Props {
    progress: ScanProgressPayload | null;
    onCancel: () => void;
  }

  let { progress, onCancel }: Props = $props();

  const radius = 24;
  const circumference = 2 * Math.PI * radius;

  const pct = $derived.by(() => {
    if (!progress || progress.total <= 0) return 0;
    return Math.min(100, Math.round((progress.crawled / progress.total) * 100));
  });

  const dashOffset = $derived(circumference - (pct / 100) * circumference);
</script>

<div class="card progress-card" role="status" aria-live="polite">
  <div class="progress-left">
    <svg width="64" height="64" viewBox="0 0 64 64" aria-hidden="true">
      <circle
        cx="32"
        cy="32"
        r={radius}
        fill="none"
        stroke="#334155"
        stroke-width="5"
      />
      <circle
        cx="32"
        cy="32"
        r={radius}
        fill="none"
        stroke="#10b981"
        stroke-width="5"
        stroke-linecap="round"
        stroke-dasharray={circumference}
        stroke-dashoffset={dashOffset}
        transform="rotate(-90 32 32)"
        style="transition: stroke-dashoffset 200ms ease;"
      />
      <text
        x="32"
        y="36"
        text-anchor="middle"
        fill="#e2e8f0"
        font-size="12"
        font-weight="700"
      >
        {pct}%
      </text>
    </svg>

    <div class="progress-meta">
      <div class="progress-title">
        {#if progress}
          Crawling {progress.crawled} / {progress.total} max pages ({progress.discovered} discovered)
        {:else}
          Initializing crawler...
        {/if}
      </div>
      <div class="progress-url">
        {progress ? progress.currentUrl : 'Fetching robots.txt and sitemap.xml...'}
      </div>
    </div>
  </div>

  <button type="button" class="btn btn-danger" onclick={onCancel}>
    Cancel Scan
  </button>
</div>
