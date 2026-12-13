<script lang="ts">
  import { onMount } from 'svelte';
  import {
    cancelScan,
    getReport,
    isDesktopRuntime,
    pingBackend,
    startScan,
    subscribeScanEvents,
  } from './lib/api';
  import { createInitialState, type AppStoreState } from './lib/stores';
  import type { CrawlConfig } from './lib/types';
  import ProgressBar from './lib/components/ProgressBar.svelte';
  import ReportView from './lib/components/ReportView.svelte';
  import ScanForm from './lib/components/ScanForm.svelte';

  let appState = $state<AppStoreState>(createInitialState());
  const isDesktop = isDesktopRuntime();

  onMount(() => {
    if (!isDesktop) {
      return;
    }

    let cleanup: (() => void) | undefined;

    subscribeScanEvents({
      onStarted: (payload) => {
        if (appState.scanId && payload.scanId !== appState.scanId) return;
        appState.status = 'scanning';
        appState.error = null;
      },
      onProgress: (payload) => {
        if (payload.scanId !== appState.scanId) return;
        appState.progress = payload;
      },
      onPageDone: (payload) => {
        if (payload.scanId !== appState.scanId) return;
        appState.livePages = [...appState.livePages, payload];
      },
      onCompleted: async (payload) => {
        if (payload.scanId !== appState.scanId) return;
        appState.status = 'completed';
        try {
          appState.report = await getReport(payload.scanId);
        } catch (err) {
          appState.error = err instanceof Error ? err.message : String(err);
        }
      },
      onError: (payload) => {
        if (payload.scanId !== appState.scanId) return;
        appState.status = payload.cancelled ? 'cancelled' : 'error';
        appState.error = payload.message;
      },
    })
      .then((unlisten) => {
        cleanup = unlisten;
      })
      .catch((err) => {
        appState.error = `Failed to attach Tauri event listeners: ${String(err)}`;
      });

    return () => {
      cleanup?.();
    };
  });

  async function handleStartScan(url: string, config: CrawlConfig) {
    appState.status = 'scanning';
    appState.scanId = null;
    appState.progress = null;
    appState.livePages = [];
    appState.report = null;
    appState.error = null;
    appState.backendMessage = null;

    try {
      appState.scanId = await startScan(url, config);
    } catch (err) {
      appState.status = 'error';
      appState.error = err instanceof Error ? err.message : String(err);
    }
  }

  async function handleCancelScan() {
    if (!appState.scanId) return;
    try {
      await cancelScan(appState.scanId);
    } catch (err) {
      appState.error = err instanceof Error ? err.message : String(err);
    }
  }

  async function handleTestBackend() {
    appState.error = null;
    try {
      appState.backendMessage = await pingBackend();
    } catch (err) {
      appState.backendMessage = null;
      appState.error = err instanceof Error ? err.message : String(err);
    }
  }

  function statusPillClass(status: number): string {
    if (status >= 200 && status < 300) return 'pill pill-ok';
    if (status >= 300 && status < 400) return 'pill pill-redirect';
    if (status >= 400 && status < 500) return 'pill pill-warn';
    return 'pill pill-err';
  }
</script>

<main class="app-shell">
  <header class="app-header">
    <div class="brand">
      <div class="brand-badge" aria-hidden="true">α</div>
      <div>
        <h1>Alpha SEO</h1>
        <p>Local-first deterministic SEO auditor · 100% offline analysis</p>
      </div>
    </div>
  </header>

  {#if !isDesktop}
    <div class="banner banner-info" role="status">
      <strong>Browser preview mode:</strong> You opened the Vite dev server in a browser where Tauri
      IPC is unavailable. Launch the native desktop app with
      <code>pnpm run dev:fast</code> or run <code>./release/AlphaSEO/alpha-seo</code>.
    </div>
  {/if}

  <ScanForm
    bind:config={appState.config}
    disabled={!isDesktop || appState.status === 'scanning'}
    onSubmit={handleStartScan}
    onTestBackend={handleTestBackend}
  />

  {#if appState.backendMessage}
    <div class="banner banner-success" role="status">{appState.backendMessage}</div>
  {/if}

  {#if appState.error}
    <div class="banner banner-error" role="alert">{appState.error}</div>
  {/if}

  {#if appState.status === 'scanning'}
    <ProgressBar progress={appState.progress} onCancel={handleCancelScan} />
  {/if}

  {#if appState.report}
    <ReportView report={appState.report} />
  {:else if appState.livePages.length > 0}
    <section class="card table-wrap">
      <table>
        <caption class="visually-hidden">Pages crawled during active scan</caption>
        <thead>
          <tr>
            <th scope="col">Crawled URL (Live)</th>
            <th scope="col">Status</th>
            <th scope="col">Depth</th>
          </tr>
        </thead>
        <tbody>
          {#each appState.livePages as item (item.url)}
            <tr>
              <td class="url-cell">{item.url}</td>
              <td><span class={statusPillClass(item.status)}>{item.status}</span></td>
              <td>{item.depth}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </section>
  {/if}
</main>
