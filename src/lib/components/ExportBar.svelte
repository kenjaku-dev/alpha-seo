<script lang="ts">
  import { exportReport, pickExportPath } from '../api';
  import type { ExportFormat } from '../types';

  interface Props {
    scanId: string;
    rootUrl: string;
  }

  let { scanId, rootUrl }: Props = $props();

  let busyFormat = $state<ExportFormat | null>(null);
  let statusText = $state<string | null>(null);
  let statusError = $state<string | null>(null);

  function defaultBasename(): string {
    try {
      const host = new URL(rootUrl).hostname.replace(/[^a-zA-Z0-9.-]/g, '-');
      return `alpha-seo-${host}`;
    } catch {
      return 'alpha-seo-report';
    }
  }

  async function handleExport(format: ExportFormat) {
    if (busyFormat !== null) return;
    statusText = null;
    statusError = null;
    busyFormat = format;

    try {
      const chosenPath = await pickExportPath(format, defaultBasename());
      if (!chosenPath) {
        return;
      }
      await exportReport(scanId, format, chosenPath);
      statusText = `Exported ${format.toUpperCase()} report to ${chosenPath}`;
    } catch (err) {
      statusError = err instanceof Error ? err.message : String(err);
    } finally {
      busyFormat = null;
    }
  }
</script>

<div class="export-bar">
  <div class="export-actions" role="group" aria-label="Export report">
    <button
      type="button"
      class="btn btn-secondary"
      disabled={busyFormat !== null}
      onclick={() => handleExport('html')}
    >
      {busyFormat === 'html' ? 'Exporting...' : 'Export HTML'}
    </button>
    <button
      type="button"
      class="btn btn-secondary"
      disabled={busyFormat !== null}
      onclick={() => handleExport('markdown')}
    >
      {busyFormat === 'markdown' ? 'Exporting...' : 'Export Markdown'}
    </button>
    <button
      type="button"
      class="btn btn-secondary"
      disabled={busyFormat !== null}
      onclick={() => handleExport('json')}
    >
      {busyFormat === 'json' ? 'Exporting...' : 'Export JSON'}
    </button>
  </div>

  {#if statusText}
    <p class="export-status success" role="status">{statusText}</p>
  {/if}
  {#if statusError}
    <p class="export-status error" role="alert">{statusError}</p>
  {/if}
</div>
