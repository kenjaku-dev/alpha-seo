import {
  DEFAULT_CRAWL_CONFIG,
  type CrawlConfig,
  type ScanPageDonePayload,
  type ScanProgressPayload,
  type SeoReport,
} from './types';

export type ScanStatus = 'idle' | 'scanning' | 'completed' | 'error' | 'cancelled';

export interface AppStoreState {
  status: ScanStatus;
  scanId: string | null;
  config: CrawlConfig;
  progress: ScanProgressPayload | null;
  livePages: ScanPageDonePayload[];
  report: SeoReport | null;
  error: string | null;
  backendMessage: string | null;
}

export function createInitialState(): AppStoreState {
  return {
    status: 'idle',
    scanId: null,
    config: { ...DEFAULT_CRAWL_CONFIG },
    progress: null,
    livePages: [],
    report: null,
    error: null,
    backendMessage: null,
  };
}
