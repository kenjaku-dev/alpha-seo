export interface CrawlConfig {
  maxPages: number;
  maxDepth: number;
  timeoutSecs: number;
  respectRobotsTxt: boolean;
  useSitemap: boolean;
  enablePerformanceCheck: boolean;
  checkExternalLinks: boolean;
  concurrency: number;
  userAgent: string;
}

export const DEFAULT_CRAWL_CONFIG: CrawlConfig = {
  maxPages: 100,
  maxDepth: 3,
  timeoutSecs: 15,
  respectRobotsTxt: true,
  useSitemap: true,
  enablePerformanceCheck: false,
  checkExternalLinks: true,
  concurrency: 5,
  userAgent: 'AlphaSEO/0.1 (+https://github.com/alpha-seo)',
};

export type Severity = 'info' | 'low' | 'medium' | 'high' | 'critical';

export type IssueCategory = 'technical' | 'content' | 'performance' | 'links';

export type ExportFormat = 'html' | 'markdown' | 'json';

export interface Issue {
  code: string;
  severity: Severity;
  category: IssueCategory;
  title: string;
  message: string;
  recommendation: string;
  url: string | null;
  impactWeight: number;
  priorityScore: number;
  metadata: Record<string, string>;
}

export interface PageSummary {
  url: string;
  finalUrl: string;
  status: number;
  contentType: string | null;
  depth: number;
  responseTimeMs: number;
  contentLengthBytes: number;
  redirectCount: number;
  outgoingLinksCount: number;
}

export interface ReportSummary {
  totalPages: number;
  totalIssues: number;
  criticalCount: number;
  highCount: number;
  mediumCount: number;
  lowCount: number;
  infoCount: number;
  technicalCount: number;
  contentCount: number;
  performanceCount: number;
  linksCount: number;
  healthScore: number;
  topIssues: Issue[];
  durationMs: number;
}

export interface SeoReport {
  scanId: string;
  rootUrl: string;
  config: CrawlConfig;
  startedAt: string;
  completedAt: string;
  summary: ReportSummary;
  issues: Issue[];
  pages: PageSummary[];
  robotsTxtPresent: boolean;
  sitemapUrlsFound: number;
}

export interface ScanStartedPayload {
  scanId: string;
  rootUrl: string;
}

export interface ScanProgressPayload {
  scanId: string;
  crawled: number;
  discovered: number;
  total: number;
  currentUrl: string;
}

export interface ScanPageDonePayload {
  scanId: string;
  url: string;
  status: number;
  depth: number;
  issuesCount: number;
}

export interface ScanCompletedPayload {
  scanId: string;
  summary: ReportSummary;
}

export interface ScanErrorPayload {
  scanId: string;
  message: string;
  cancelled: boolean;
}
