<script lang="ts">
  import type { CrawlConfig } from '../types';

  interface Props {
    config: CrawlConfig;
    disabled?: boolean;
    onSubmit: (url: string, config: CrawlConfig) => void;
    onTestBackend: () => void;
  }

  let { config = $bindable(), disabled = false, onSubmit, onTestBackend }: Props = $props();

  let urlInput = $state('https://example.com');
  let showAdvanced = $state(false);

  function handleSubmit(event: SubmitEvent) {
    event.preventDefault();
    const trimmed = urlInput.trim();
    if (!trimmed || disabled) return;
    onSubmit(trimmed, { ...config });
  }
</script>

<form class="card" onsubmit={handleSubmit}>
  <div class="url-row">
    <input
      type="text"
      class="url-input"
      placeholder="https://example.com"
      bind:value={urlInput}
      disabled={disabled}
      aria-label="Target website URL"
    />
    <button type="submit" class="btn btn-primary" disabled={disabled || !urlInput.trim()}>
      {disabled ? 'Scanning...' : 'Start Scan'}
    </button>
    <button
      type="button"
      class="btn btn-secondary"
      onclick={onTestBackend}
      disabled={disabled}
      title="Verify Rust Tauri IPC connectivity"
    >
      Test Backend
    </button>
  </div>

  <button
    type="button"
    class="settings-toggle"
    onclick={() => (showAdvanced = !showAdvanced)}
    aria-expanded={showAdvanced}
  >
    <span>{showAdvanced ? '▾' : '▸'}</span>
    <span>Advanced Crawl Settings</span>
  </button>

  {#if showAdvanced}
    <div class="settings-grid">
      <div class="field">
        <label for="max-pages">Max Pages</label>
        <input
          id="max-pages"
          type="number"
          min="1"
          max="5000"
          bind:value={config.maxPages}
          disabled={disabled}
        />
      </div>

      <div class="field">
        <label for="max-depth">Max Depth</label>
        <input
          id="max-depth"
          type="number"
          min="0"
          max="20"
          bind:value={config.maxDepth}
          disabled={disabled}
        />
      </div>

      <div class="field">
        <label for="timeout-secs">Timeout (seconds)</label>
        <input
          id="timeout-secs"
          type="number"
          min="1"
          max="120"
          bind:value={config.timeoutSecs}
          disabled={disabled}
        />
      </div>

      <div class="field">
        <label for="concurrency">Concurrency</label>
        <input
          id="concurrency"
          type="number"
          min="1"
          max="20"
          bind:value={config.concurrency}
          disabled={disabled}
        />
      </div>

      <label class="checkbox-field">
        <input type="checkbox" bind:checked={config.respectRobotsTxt} disabled={disabled} />
        <span>Respect robots.txt</span>
      </label>

      <label class="checkbox-field">
        <input type="checkbox" bind:checked={config.useSitemap} disabled={disabled} />
        <span>Seed URLs from sitemap.xml</span>
      </label>

      <label class="checkbox-field">
        <input type="checkbox" bind:checked={config.checkExternalLinks} disabled={disabled} />
        <span>Check External Links (Stage 2+)</span>
      </label>

      <label class="checkbox-field">
        <input type="checkbox" bind:checked={config.enablePerformanceCheck} disabled={disabled} />
        <span>Enable Performance Check (Stage 3+)</span>
      </label>
    </div>
  {/if}
</form>
