import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { save } from '@tauri-apps/plugin-dialog';
import { openUrl } from '@tauri-apps/plugin-opener';
import type {
  CrawlConfig,
  ExportFormat,
  ScanCompletedPayload,
  ScanErrorPayload,
  ScanPageDonePayload,
  ScanProgressPayload,
  ScanStartedPayload,
  SeoReport,
} from './types';

const DESKTOP_REQUIRED_MSG =
  'Alpha SEO desktop runtime is not active. Launch the native app (pnpm run dev:fast or ./release/AlphaSEO/alpha-seo) instead of opening localhost:1420 in a regular browser.';

export function isDesktopRuntime(): boolean {
  return isTauri();
}

function requireTauriRuntime(): void {
  if (!isTauri()) {
    throw new Error(DESKTOP_REQUIRED_MSG);
  }
}

export async function pingBackend(): Promise<string> {
  requireTauriRuntime();
  return invoke<string>('ping_backend');
}

export async function startScan(url: string, config: CrawlConfig): Promise<string> {
  requireTauriRuntime();
  return invoke<string>('start_scan', { url, config });
}

export async function cancelScan(scanId: string): Promise<void> {
  requireTauriRuntime();
  return invoke<void>('cancel_scan', { scanId });
}

export async function getReport(scanId: string): Promise<SeoReport> {
  requireTauriRuntime();
  return invoke<SeoReport>('get_report', { scanId });
}

export async function exportReport(
  scanId: string,
  format: ExportFormat,
  path: string,
): Promise<void> {
  requireTauriRuntime();
  return invoke<void>('export_report', { scanId, format, path });
}

export async function pickExportPath(
  format: ExportFormat,
  defaultBasename: string,
): Promise<string | null> {
  requireTauriRuntime();
  const extMap: Record<ExportFormat, { name: string; ext: string }> = {
    html: { name: 'HTML Report', ext: 'html' },
    markdown: { name: 'Markdown Report', ext: 'md' },
    json: { name: 'JSON Report', ext: 'json' },
  };
  const info = extMap[format];
  return save({
    title: `Export ${info.name}`,
    defaultPath: `${defaultBasename}.${info.ext}`,
    filters: [{ name: info.name, extensions: [info.ext] }],
  });
}

export async function openExternalUrl(rawUrl: string): Promise<void> {
  const parsed = new URL(rawUrl);
  if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
    throw new Error('Only http and https URLs can be opened.');
  }
  if (isTauri()) {
    await openUrl(parsed.toString());
  } else {
    window.open(parsed.toString(), '_blank', 'noopener,noreferrer');
  }
}

export interface ScanEventHandlers {
  onStarted: (payload: ScanStartedPayload) => void;
  onProgress: (payload: ScanProgressPayload) => void;
  onPageDone: (payload: ScanPageDonePayload) => void;
  onCompleted: (payload: ScanCompletedPayload) => void;
  onError: (payload: ScanErrorPayload) => void;
}

export async function subscribeScanEvents(handlers: ScanEventHandlers): Promise<() => void> {
  if (!isTauri()) {
    return () => {};
  }

  const unlisteners: UnlistenFn[] = await Promise.all([
    listen<ScanStartedPayload>('scan://started', (e) => handlers.onStarted(e.payload)),
    listen<ScanProgressPayload>('scan://progress', (e) => handlers.onProgress(e.payload)),
    listen<ScanPageDonePayload>('scan://page_done', (e) => handlers.onPageDone(e.payload)),
    listen<ScanCompletedPayload>('scan://completed', (e) => handlers.onCompleted(e.payload)),
    listen<ScanErrorPayload>('scan://error', (e) => handlers.onError(e.payload)),
  ]);

  return () => {
    for (const unlisten of unlisteners) {
      unlisten();
    }
  };
}
