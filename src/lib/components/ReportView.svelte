<script lang="ts">
  import { openExternalUrl } from '../api';
  import type { IssueCategory, SeoReport, Severity } from '../types';
  import ExportBar from './ExportBar.svelte';
  import IssueCard from './IssueCard.svelte';

  interface Props {
    report: SeoReport;
  }

  let { report }: Props = $props();

  type TabId = 'all' | IssueCategory | 'pages';

  let activeTab = $state<TabId>('all');
  let severityFilter = $state<'all' | Severity>('all');
  let searchQuery = $state('');

  const filteredIssues = $derived.by(() => {
    const query = searchQuery.trim().toLowerCase();
    return report.issues.filter((issue) => {
      if (activeTab !== 'all' && activeTab !== 'pages' && issue.category !== activeTab) {
        return false;
      }
      if (severityFilter !== 'all' && issue.severity !== severityFilter) {
        return false;
      }
      if (!query) return true;
      return (
        issue.title.toLowerCase().includes(query) ||
        issue.code.toLowerCase().includes(query) ||
        issue.message.toLowerCase().includes(query) ||
        (issue.url?.toLowerCase().includes(query) ?? false)
      );
    });
  });

  function statusPillClass(status: number): string {
    if (status >= 200 && status < 300) return 'pill pill-ok';
    if (status >= 300 && status < 400) return 'pill pill-redirect';
    if (status >= 400 && status < 500) return 'pill pill-warn';
    return 'pill pill-err';
  }

  function scoreClass(score: number): string {
    if (score >= 85) return 'score-good';
    if (score >= 60) return 'score-warn';
    return 'score-bad';
  }

  async function handleOpenPage(url: string) {
    try {
      await openExternalUrl(url);
    } catch (err) {
      console.error('Failed to open URL:', err);
    }
  }
</script>

<section class="report-shell" aria-label="Audit Report">
  <div class="card report-hero">
    <div class="hero-left">
      <div class="health-ring {scoreClass(report.summary.healthScore)}">
        <span class="health-num">{report.summary.healthScore}</span>
        <span class="health-sub">/100</span>
      </div>
      <div>
        <h2 class="hero-title">Executive Audit Summary</h2>
        <p class="hero-meta">
          <span>{report.rootUrl}</span>
          <span>·</span>
          <span>{report.summary.totalPages} pages</span>
          <span>·</span>
          <span>{report.summary.durationMs} ms</span>
          <span>·</span>
          <span>robots.txt: {report.robotsTxtPresent ? 'Found' : 'Missing'}</span>
          <span>·</span>
          <span>Sitemap URLs: {report.sitemapUrlsFound}</span>
        </p>
      </div>
    </div>

    <ExportBar scanId={report.scanId} rootUrl={report.rootUrl} />
  </div>

  <section class="kpi-grid" aria-label="Issue counts by severity">
    <div class="severity-card critical">
      <div class="stat-label">Critical</div>
      <div class="stat-value">{report.summary.criticalCount}</div>
    </div>
    <div class="severity-card high">
      <div class="stat-label">High</div>
      <div class="stat-value">{report.summary.highCount}</div>
    </div>
    <div class="severity-card medium">
      <div class="stat-label">Medium</div>
      <div class="stat-value">{report.summary.mediumCount}</div>
    </div>
    <div class="severity-card low">
      <div class="stat-label">Low</div>
      <div class="stat-value">{report.summary.lowCount}</div>
    </div>
    <div class="severity-card info">
      <div class="stat-label">Info</div>
      <div class="stat-value">{report.summary.infoCount}</div>
    </div>
  </section>

  {#if report.summary.topIssues.length > 0}
    <section class="card top-issues-panel" aria-labelledby="top-priorities-heading">
      <h3 id="top-priorities-heading" class="section-heading">
        Top Priority Issues ({report.summary.topIssues.length})
      </h3>
      <ol class="top-issues-list">
        {#each report.summary.topIssues as top, idx (`${top.code}-${top.url ?? 'site'}-${idx}`)}
          <li class="top-issue-row">
            <span class="sev-badge sev-{top.severity}">{top.severity}</span>
            <span class="top-issue-title">{top.title}</span>
            <span class="issue-code">{top.code}</span>
            {#if top.url}
              <button
                type="button"
                class="issue-url-link compact"
                onclick={() => handleOpenPage(top.url!)}
              >
                {top.url} ↗
              </button>
            {/if}
            <span class="issue-priority">P{top.priorityScore}</span>
          </li>
        {/each}
      </ol>
    </section>
  {/if}

  <div class="tabs-toolbar">
    <div class="tabs-row" role="tablist" aria-label="Report sections">
      <button
        type="button"
        role="tab"
        class="tab-btn"
        class:active={activeTab === 'all'}
        aria-selected={activeTab === 'all'}
        onclick={() => (activeTab = 'all')}
      >
        All Issues ({report.summary.totalIssues})
      </button>
      <button
        type="button"
        role="tab"
        class="tab-btn"
        class:active={activeTab === 'technical'}
        aria-selected={activeTab === 'technical'}
        onclick={() => (activeTab = 'technical')}
      >
        Technical ({report.summary.technicalCount})
      </button>
      <button
        type="button"
        role="tab"
        class="tab-btn"
        class:active={activeTab === 'content'}
        aria-selected={activeTab === 'content'}
        onclick={() => (activeTab = 'content')}
      >
        Content ({report.summary.contentCount})
      </button>
      <button
        type="button"
        role="tab"
        class="tab-btn"
        class:active={activeTab === 'performance'}
        aria-selected={activeTab === 'performance'}
        onclick={() => (activeTab = 'performance')}
      >
        Performance ({report.summary.performanceCount})
      </button>
      <button
        type="button"
        role="tab"
        class="tab-btn"
        class:active={activeTab === 'links'}
        aria-selected={activeTab === 'links'}
        onclick={() => (activeTab = 'links')}
      >
        Links ({report.summary.linksCount})
      </button>
      <button
        type="button"
        role="tab"
        class="tab-btn"
        class:active={activeTab === 'pages'}
        aria-selected={activeTab === 'pages'}
        onclick={() => (activeTab = 'pages')}
      >
        Crawled Pages ({report.pages.length})
      </button>
    </div>

    {#if activeTab !== 'pages'}
      <div class="filters-row">
        <div class="filter-control">
          <label for="severity-select">Severity</label>
          <select id="severity-select" bind:value={severityFilter}>
            <option value="all">All Severities</option>
            <option value="critical">Critical</option>
            <option value="high">High</option>
            <option value="medium">Medium</option>
            <option value="low">Low</option>
            <option value="info">Info</option>
          </select>
        </div>

        <div class="filter-control search-control">
          <label for="issue-search">Search</label>
          <input
            id="issue-search"
            type="search"
            placeholder="Filter by code, URL, or message..."
            bind:value={searchQuery}
          />
        </div>
      </div>
    {/if}
  </div>

  {#if activeTab === 'pages'}
    <section class="card table-wrap">
      <table>
        <caption class="visually-hidden">Crawled website pages and HTTP metrics</caption>
        <thead>
          <tr>
            <th scope="col">URL</th>
            <th scope="col">Status</th>
            <th scope="col">Depth</th>
            <th scope="col">Time</th>
            <th scope="col">Size</th>
            <th scope="col">Links</th>
          </tr>
        </thead>
        <tbody>
          {#each report.pages as page (page.url)}
            <tr>
              <td class="url-cell">
                <button
                  type="button"
                  class="issue-url-link"
                  onclick={() => handleOpenPage(page.url)}
                >
                  {page.url} ↗
                </button>
              </td>
              <td><span class={statusPillClass(page.status)}>{page.status}</span></td>
              <td>{page.depth}</td>
              <td>{page.responseTimeMs} ms</td>
              <td>{Math.round(page.contentLengthBytes / 1024)} KB</td>
              <td>{page.outgoingLinksCount}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </section>
  {:else if filteredIssues.length === 0}
    <div class="card empty-state">No issues match the current category and filter criteria.</div>
  {:else}
    <section class="issues-list" aria-label="Filtered SEO issues">
      {#each filteredIssues as issue, idx (`${issue.code}-${issue.url ?? 'site'}-${idx}`)}
        <IssueCard {issue} defaultExpanded={idx === 0} />
      {/each}
    </section>
  {/if}
</section>
