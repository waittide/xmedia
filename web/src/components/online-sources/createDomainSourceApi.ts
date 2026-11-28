import { requestJson, requestText, withAuthToken } from '@/api/client'
import {
  isSafeDataImageUrl,
  isSafeHttpUrl,
  type BatchSourcesPayload,
  type BatchSourcesReportDto,
  type ImportSourcesReportDto,
  type InstallRepoPluginItemPayload,
  type OnlineDomain,
  type OnlineSourceSummaryDto,
  type PluginAuthActionPayload,
  type PluginAuthActionResponseDto,
  type PluginResolvedUrlDto,
  type RepoCatalogResponseDto,
  type UpdateSourcePatch,
} from './types'

const DOMAIN_IMAGE_PROXY_PATHS: Record<OnlineDomain, string> = {
  book: '/api/v1/book/online/cover-proxy',
  comic: '/api/v1/comic/online/image-proxy',
  music: '/api/v1/music/online/cover-proxy',
  video: '/api/v1/video/online/poster-proxy',
}

export function buildDomainProxyImageUrl(
  domain: OnlineDomain,
  rawUrl: string | null | undefined,
  sourceId?: string | null,
  cacheBust?: string | number | null,
): string {
  if (!rawUrl || !rawUrl.trim()) return ''
  const u = rawUrl.trim()
  if (u.toLowerCase().startsWith('data:')) {
    return isSafeDataImageUrl(u) ? u : ''
  }
  if (!isSafeHttpUrl(u)) return ''
  const qs = new URLSearchParams({ url: u })
  if (sourceId && sourceId.trim()) {
    qs.set('source_id', sourceId.trim())
  }
  if (cacheBust !== undefined && cacheBust !== null && String(cacheBust) !== '') {
    qs.set('_r', String(cacheBust))
  }
  return withAuthToken(`${DOMAIN_IMAGE_PROXY_PATHS[domain]}?${qs.toString()}`)
}

export interface DomainSourceCrudApi<S extends OnlineSourceSummaryDto = OnlineSourceSummaryDto> {
  listSources: () => Promise<S[]>
  importSources: (rawSource: string | string[]) => Promise<ImportSourcesReportDto<S>>
  reorderSources: (orderedIds: string[]) => Promise<S[]>
  batchSources: (payload: BatchSourcesPayload) => Promise<BatchSourcesReportDto>
  updateSource: (id: string, patch: UpdateSourcePatch) => Promise<S>
  deleteSource: (id: string) => Promise<void>
  exportSourceUrl: (id: string) => string
  fetchSourceRaw: (id: string) => Promise<string>
  runPluginAuth: (
    id: string,
    payload: PluginAuthActionPayload,
  ) => Promise<PluginAuthActionResponseDto<S>>
  updatePluginSettings: (id: string, values: Record<string, unknown>) => Promise<S>
  listRepos: () => Promise<{ repos: string[] }>
  updateRepos: (repos: string[]) => Promise<{ repos: string[] }>
  fetchRepoCatalog: (params?: {
    repo_url?: string | null
    domain?: OnlineDomain | null
  }) => Promise<RepoCatalogResponseDto>
  installRepoPlugins: (
    items: InstallRepoPluginItemPayload[],
  ) => Promise<ImportSourcesReportDto<S>>
  resolvePluginUrl: (
    url: string,
    sourceId?: string | null,
    options?: { signal?: AbortSignal },
  ) => Promise<PluginResolvedUrlDto | null>
  buildProxyImageUrl: (
    rawUrl: string | null | undefined,
    sourceId?: string | null,
    cacheBust?: string | number | null,
  ) => string
}

export function createDomainSourceApi<S extends OnlineSourceSummaryDto = OnlineSourceSummaryDto>(
  domain: OnlineDomain,
): DomainSourceCrudApi<S> {
  const base = '/plugins'
  const domainQuery = `domain=${encodeURIComponent(domain)}`
  return {
    listSources: (): Promise<S[]> => requestJson(`${base}?${domainQuery}`),

    importSources: (rawSource: string | string[]): Promise<ImportSourcesReportDto<S>> =>
      requestJson(`${base}/import?${domainQuery}`, {
        method: 'POST',
        body: JSON.stringify(
          Array.isArray(rawSource)
            ? { domain, sources: rawSource }
            : { domain, content: rawSource },
        ),
      }),

    reorderSources: (orderedIds: string[]): Promise<S[]> =>
      requestJson(`${base}/reorder?${domainQuery}`, {
        method: 'POST',
        body: JSON.stringify({ domain, ordered_ids: orderedIds }),
      }),

    batchSources: (payload: BatchSourcesPayload): Promise<BatchSourcesReportDto> =>
      requestJson(`${base}/batch?${domainQuery}`, {
        method: 'POST',
        body: JSON.stringify({ domain, ...payload }),
      }),

    updateSource: (id: string, patch: UpdateSourcePatch): Promise<S> =>
      requestJson(`${base}/${encodeURIComponent(id)}`, {
        method: 'PATCH',
        body: JSON.stringify(patch),
      }),

    deleteSource: (id: string): Promise<void> =>
      requestJson(`${base}/${encodeURIComponent(id)}`, {
        method: 'DELETE',
      }),

    exportSourceUrl: (id: string): string =>
      withAuthToken(`/api/v1${base}/${encodeURIComponent(id)}/export`),

    fetchSourceRaw: (id: string): Promise<string> =>
      requestText(`${base}/${encodeURIComponent(id)}/export`),

    runPluginAuth: (
      id: string,
      payload: PluginAuthActionPayload,
    ): Promise<PluginAuthActionResponseDto<S>> =>
      requestJson(`${base}/${encodeURIComponent(id)}/auth`, {
        method: 'POST',
        body: JSON.stringify(payload),
      }),

    updatePluginSettings: (id: string, values: Record<string, unknown>): Promise<S> =>
      requestJson(`${base}/${encodeURIComponent(id)}/settings`, {
        method: 'PUT',
        body: JSON.stringify({ values }),
      }),

    listRepos: (): Promise<{ repos: string[] }> => requestJson(`${base}/repos`),

    updateRepos: (repos: string[]): Promise<{ repos: string[] }> =>
      requestJson(`${base}/repos`, {
        method: 'PUT',
        body: JSON.stringify({ repos }),
      }),

    fetchRepoCatalog: (params?: {
      repo_url?: string | null
      domain?: OnlineDomain | null
    }): Promise<RepoCatalogResponseDto> =>
      requestJson(`${base}/repos/catalog`, {
        method: 'POST',
        body: JSON.stringify({
          repo_url: params?.repo_url ?? null,
          domain: params?.domain === undefined ? domain : params.domain,
        }),
      }),

    installRepoPlugins: (
      items: InstallRepoPluginItemPayload[],
    ): Promise<ImportSourcesReportDto<S>> =>
      requestJson(`${base}/repos/install`, {
        method: 'POST',
        body: JSON.stringify({ items }),
      }),

    resolvePluginUrl: (
      url: string,
      sourceId?: string | null,
      options?: { signal?: AbortSignal },
    ): Promise<PluginResolvedUrlDto | null> =>
      requestJson(`${base}/resolve-url`, {
        method: 'POST',
        body: JSON.stringify({
          url,
          domain,
          source_id: sourceId ?? null,
        }),
        signal: options?.signal,
      }),

    buildProxyImageUrl: (
      rawUrl: string | null | undefined,
      sourceId?: string | null,
      cacheBust?: string | number | null,
    ): string => buildDomainProxyImageUrl(domain, rawUrl, sourceId, cacheBust),
  }
}
