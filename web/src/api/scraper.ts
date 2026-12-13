import { requestJson, withAuthToken } from '@/api/client'
import type { MediaKind } from '@/types/api'

export type ScrapeTargetKind =
  | 'book'
  | 'comic'
  | 'music_track'
  | 'music_album'
  | 'lyrics'
  | 'movie'
  | 'tv_show'

export type ScrapeEntityKind =
  | 'book'
  | 'comic_series'
  | 'music_album'
  | 'music_track'
  | 'video_movie'
  | 'video_show'
  | 'video_episode'

export type ConfidenceTier = 'high' | 'medium' | 'low'

export interface ProviderDescriptorDto {
  id: string
  name: string
  description: string
  website: string
  supported_targets: ScrapeTargetKind[]
  requires_api_key: boolean
}

export interface ProviderStatusDto extends ProviderDescriptorDto {
  enabled: boolean
  credentials_ready: boolean
  configured: boolean
}

export interface ProviderConfigOverrideDto {
  enabled?: boolean | null
  http_proxy?: string | null
  locale?: string | null
  timeout_secs?: number | null
  user_agent?: string | null
}

export interface ScraperPrioritiesDto {
  book: string[]
  comic: string[]
  music: string[]
  video: string[]
}

export interface PublicScraperSettingsDto {
  has_tmdb_api_key: boolean
  tmdb_api_key_masked: string | null
  has_bangumi_token: boolean
  bangumi_token_masked: string | null
  has_qishui_cookie: boolean
  qishui_cookie_masked: string | null
  http_proxy: string | null
  enable_adult_scrapers: boolean
  scraper_priorities: ScraperPrioritiesDto
  provider_configs: Record<string, ProviderConfigOverrideDto>
  default_scrape_locale: string
  scrape_cache_ttl_ms: number
}

export interface UpdateScraperSettingsInput {
  tmdb_api_key?: string
  bangumi_access_token?: string
  qishui_cookie?: string
  http_proxy?: string
  enable_adult_scrapers?: boolean
  scraper_priorities?: ScraperPrioritiesDto
  provider_configs?: Record<string, ProviderConfigOverrideDto>
  default_scrape_locale?: string
  scrape_cache_ttl_ms?: number
}

export interface ScrapeCacheStatsDto {
  total_entries: number
  valid_entries: number
  total_bytes: number
}

export type ScrapeCacheEntryKind = 'search' | 'detail'

export interface ScrapeCacheEntryDto {
  key: string
  provider_id: string
  entry_kind: ScrapeCacheEntryKind
  target: ScrapeTargetKind | null
  label: string
  external_id: string | null
  locale: string
  result_count: number
  bytes: number
  created_at_ms: number
  expired: boolean
}

export interface ScrapeProviderCacheDto {
  provider_id: string
  stats: ScrapeCacheStatsDto
  entries: ScrapeCacheEntryDto[]
}

export interface ScrapeQueryDto {
  target?: ScrapeTargetKind | null
  providers?: string[]
  keyword: string
  artist_or_author?: string | null
  album_or_series?: string | null
  year?: number | null
  season?: number | null
  episode?: number | null
  duration_secs?: number | null
  isbn?: string | null
  locale?: string | null
}

export interface ScrapeCandidateDto {
  provider_id: string
  provider_name: string
  external_id: string
  target: ScrapeTargetKind
  title: string
  subtitle: string | null
  year: number | null
  summary: string | null
  cover_url: string | null
  synced_lyrics: string | null
  plain_lyrics: string | null
}

export interface ScrapedMetadataDto {
  provider_id: string
  external_id: string
  target?: ScrapeTargetKind | null
  title: string | null
  original_title: string | null
  series_or_album: string | null
  creators: string[]
  illustrators_or_directors: string[]
  cast: string[]
  publisher_or_studio: string | null
  year: number | null
  published_date: string | null
  language: string | null
  isbn: string | null
  rating: number | null
  track_or_episode_number: number | null
  disc_or_season_number: number | null
  summary: string | null
  show_summary?: string | null
  season_title?: string | null
  season_summary?: string | null
  season_poster_url?: string | null
  episode_still_url?: string | null
  genres: string[]
  tags: string[]
  cover_url: string | null
  backdrop_url: string | null
  synced_lyrics: string | null
  plain_lyrics: string | null
  external_ids?: Record<string, string>
}

export interface FieldSourceBadgeDto {
  provider_id: string
  provider_name: string
}

export interface ArtworkCandidateDto {
  slot: string
  url: string
  provider_id: string
  provider_name: string
}

export interface ScrapeConfidenceDto {
  score: number
  tier: ConfidenceTier
  reasons: string[]
}

export interface MergedScrapedResultDto {
  metadata: ScrapedMetadataDto
  field_sources: Record<string, FieldSourceBadgeDto>
  artwork_candidates: ArtworkCandidateDto[]
  confidence: ScrapeConfidenceDto | null
}

export interface AggregateScrapeResponseDto {
  provider_order: { id: string; name: string }[]
  candidates: ScrapeCandidateDto[]
  selected_by_provider: Record<string, ScrapeCandidateDto>
  details_by_provider: Record<string, ScrapedMetadataDto>
  merged: MergedScrapedResultDto
}

export interface ScrapeCompletenessDto {
  has_title: boolean
  has_creator: boolean
  has_summary: boolean
  has_cover: boolean
  has_year: boolean
  has_tags: boolean
  is_complete: boolean
}

export interface ScrapeAuditItemDto {
  media_kind: MediaKind
  entity_kind: ScrapeEntityKind
  entity_id: string
  library_id: string
  library_name: string
  title: string
  subtitle: string | null
  year: number | null
  cover_url: string | null
  item_count: number | null
  suggested_query: ScrapeQueryDto
  completeness: ScrapeCompletenessDto
  missing_fields: string[]
  write_sidecar_default: boolean
  updated_at: string
}

export interface ScrapeAuditCountsDto {
  total: number
  complete: number
  incomplete: number
  missing_cover: number
  missing_summary: number
  review_pending: number
}

export interface ScrapeAuditResponseDto {
  counts: ScrapeAuditCountsDto
  items: ScrapeAuditItemDto[]
  total: number
  page: number
  page_size: number
}

export interface EntityScrapeQueryDto {
  entity_kind: ScrapeEntityKind
  entity_id: string
  library_id: string
  library_name: string
  write_sidecar_default: boolean
  query: ScrapeQueryDto
  external_ids?: Record<string, string>
  locked_fields?: string[]
}

export interface EntityScrapeStateDto {
  entity_kind: ScrapeEntityKind
  entity_id: string
  external_ids: Record<string, string>
  locked_fields: string[]
  last_scraped_at: string | null
}

export interface ScrapeShowEpisodesReportDto {
  show_id: string
  seasons_fetched: number
  episodes_updated: number
  sidecar_warning: string | null
}

export interface ServerApplyScrapeInput {
  entity_kind: ScrapeEntityKind
  entity_id: string
  metadata: ScrapedMetadataDto
  only_fill_missing?: boolean
  apply_cover?: boolean
  selected_cover_url?: string | null
  selected_backdrop_url?: string | null
  write_sidecar?: boolean | null
}

export interface ScrapeApplyReportDto {
  media_kind: MediaKind
  entity_kind: ScrapeEntityKind
  entity_id: string
  title: string
  db_updated: boolean
  cover_updated: boolean
  sidecar_written: boolean
  sidecar_warning: string | null
}

export interface ScrapeJobDto {
  id: string
  status: 'running' | 'completed' | 'cancelled' | 'failed'
  total: number
  completed: number
  applied: number
  review_queued: number
  skipped: number
  failed: number
  started_at: string
  finished_at: string | null
  message: string | null
}

export interface ScrapeReviewItemDto {
  id: string
  media_kind: MediaKind
  entity_kind: ScrapeEntityKind
  entity_id: string
  library_id: string
  library_name: string
  current_title: string
  current_subtitle: string | null
  query: ScrapeQueryDto
  proposed: ScrapedMetadataDto
  field_sources: Record<string, FieldSourceBadgeDto>
  artwork_candidates: ArtworkCandidateDto[]
  confidence: ScrapeConfidenceDto
  write_sidecar_default: boolean
  created_at: string
}

export interface ScraperPluginSummaryDto {
  id: string
  name: string
  description: string
  website: string
  version: string
  supported_targets: ScrapeTargetKind[]
  requires_api_key: boolean
  adult: boolean
  webnovel_serial_only: boolean
  builtin: boolean
  overridden: boolean
  sha256: string
  source_repo: string | null
  updated_at: string | null
}

export interface ScraperPluginDetailDto extends ScraperPluginSummaryDto {
  script: string
}

export interface ScraperPluginDeleteOutcomeDto {
  removed: boolean
  restored_builtin: boolean
}

export interface SaveScraperPluginInput {
  script: string
  source_repo?: string | null
}

export interface ScraperMarketEntryDto {
  id: string
  name: string
  version: string
  description: string
  website: string
  category: string | null
  supported_targets: ScrapeTargetKind[]
  requires_api_key: boolean
  adult: boolean
  webnovel_serial_only: boolean
  path: string
  download_url: string
  sha256: string | null
  builtin: boolean
  installed: boolean
  overridden: boolean
  installed_version: string | null
  installed_sha256: string | null
  has_update: boolean
}

export interface ScraperMarketCatalogDto {
  repo_url: string
  repo_name: string | null
  scrapers: ScraperMarketEntryDto[]
}

export interface InstallMarketScraperPluginInput {
  plugin_id: string
  installed_sha256?: string | null
  download_url: string
  sha256?: string | null
  source_repo?: string | null
}

const PROXY_HOSTS = [
  '.doubanio.com',
  'xinhuashudian.com',
  '.xinhuashudian.com',
  'nhentai.net',
  '.nhentai.net',
  'hanime1.me',
  '.hanime1.me',
  'hembed.com',
  '.hembed.com',
  '.hanime1.com',
]

export function resolveScraperPreviewImageUrl(rawUrl: string | null | undefined): string {
  const url = (rawUrl ?? '').trim()
  if (!url) return ''
  try {
    const parsed = new URL(url)
    const host = parsed.hostname.toLowerCase()
    if (PROXY_HOSTS.some((suffix) => host === suffix.replace(/^\./, '') || host.endsWith(suffix))) {
      return withAuthToken(`/api/v1/scraper/image-proxy?url=${encodeURIComponent(url)}`)
    }
  } catch {
    // non-URL relative path
  }
  return url
}

export const scraperApi = {
  getSettings: () => requestJson<PublicScraperSettingsDto>('/scraper/settings'),
  updateSettings: (payload: UpdateScraperSettingsInput) =>
    requestJson<PublicScraperSettingsDto>('/scraper/settings', {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),
  listProviders: (params?: { target?: ScrapeTargetKind; media_kind?: MediaKind | 'all' }) => {
    const qs = new URLSearchParams()
    if (params?.target) qs.set('target', params.target)
    if (params?.media_kind && params.media_kind !== 'all') qs.set('media_kind', params.media_kind)
    const suffix = qs.toString() ? `?${qs.toString()}` : ''
    return requestJson<ProviderStatusDto[]>(`/scraper/providers${suffix}`)
  },
  getCacheStats: () => requestJson<ScrapeCacheStatsDto>('/scraper/cache'),
  clearCache: () => requestJson<{ cleared: number }>('/scraper/cache', { method: 'DELETE' }),
  getProviderCache: (providerId: string) =>
    requestJson<ScrapeProviderCacheDto>(
      `/scraper/providers/${encodeURIComponent(providerId)}/cache`,
    ),
  clearProviderCache: (providerId: string) =>
    requestJson<{ cleared: number }>(
      `/scraper/providers/${encodeURIComponent(providerId)}/cache`,
      { method: 'DELETE' },
    ),
  deleteCacheEntry: (key: string) =>
    requestJson<{ removed: boolean }>(`/scraper/cache/${encodeURIComponent(key)}`, {
      method: 'DELETE',
    }),
  audit: (
    params: {
      media_kind?: MediaKind | 'all'
      library_id?: string
      filter?: 'all' | 'incomplete' | 'missing_cover' | 'missing_summary' | 'complete'
      search?: string
      page?: number
      page_size?: number
    },
    opts?: { signal?: AbortSignal },
  ) => {
    const qs = new URLSearchParams()
    if (params.media_kind && params.media_kind !== 'all') qs.set('media_kind', params.media_kind)
    if (params.library_id) qs.set('library_id', params.library_id)
    if (params.filter) qs.set('filter', params.filter)
    if (params.search?.trim()) qs.set('search', params.search.trim())
    if (params.page) qs.set('page', String(params.page))
    if (params.page_size) qs.set('page_size', String(params.page_size))
    const suffix = qs.toString() ? `?${qs.toString()}` : ''
    return requestJson<ScrapeAuditResponseDto>(`/scraper/audit${suffix}`, {
      signal: opts?.signal,
    })
  },
  resolveEntityQuery: (
    entity_kind: ScrapeEntityKind,
    entity_id: string,
    opts?: { signal?: AbortSignal },
  ) =>
    requestJson<EntityScrapeQueryDto>(
      `/scraper/entity-query?entity_kind=${encodeURIComponent(entity_kind)}&entity_id=${encodeURIComponent(entity_id)}`,
      { signal: opts?.signal },
    ),
  getEntityState: (entity_kind: ScrapeEntityKind, entity_id: string) =>
    requestJson<EntityScrapeStateDto>(
      `/scraper/entity-state?entity_kind=${encodeURIComponent(entity_kind)}&entity_id=${encodeURIComponent(entity_id)}`,
    ),
  updateEntityState: (payload: {
    entity_kind: ScrapeEntityKind
    entity_id: string
    locked_fields?: string[]
    external_ids?: Record<string, string>
  }) =>
    requestJson<EntityScrapeStateDto>('/scraper/entity-state', {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),
  search: (query: ScrapeQueryDto, opts?: { signal?: AbortSignal }) =>
    requestJson<ScrapeCandidateDto[]>('/scraper/search', {
      method: 'POST',
      body: JSON.stringify(query),
      signal: opts?.signal,
    }),
  aggregate: (query: ScrapeQueryDto, opts?: { signal?: AbortSignal }) =>
    requestJson<AggregateScrapeResponseDto>('/scraper/aggregate', {
      method: 'POST',
      body: JSON.stringify(query),
      signal: opts?.signal,
    }),
  fetchDetail: (
    payload: {
      provider_id: string
      external_id: string
      target: ScrapeTargetKind
      locale?: string | null
    },
    opts?: { signal?: AbortSignal },
  ) =>
    requestJson<ScrapedMetadataDto>('/scraper/detail', {
      method: 'POST',
      body: JSON.stringify(payload),
      signal: opts?.signal,
    }),
  apply: (payload: ServerApplyScrapeInput) =>
    requestJson<ScrapeApplyReportDto>('/scraper/apply', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  scrapeShowEpisodes: (
    showId: string,
    payload?: {
      provider_id?: string
      external_id?: string
      only_fill_missing?: boolean
      write_sidecar?: boolean | null
    },
  ) =>
    requestJson<ScrapeShowEpisodesReportDto>(
      `/scraper/shows/${encodeURIComponent(showId)}/scrape-episodes`,
      {
        method: 'POST',
        body: JSON.stringify(payload ?? {}),
      },
    ),
  startBatch: (payload: {
    media_kind?: MediaKind | 'all'
    library_id?: string
    targets?: { entity_kind: ScrapeEntityKind; entity_id: string }[]
    min_auto_apply_confidence?: number
    only_fill_missing?: boolean
    apply_cover?: boolean
    write_sidecar?: boolean | null
    limit?: number
  }) =>
    requestJson<ScrapeJobDto>('/scraper/batch', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  listJobs: () => requestJson<ScrapeJobDto[]>('/scraper/jobs'),
  cancelJob: (jobId: string) =>
    requestJson<{ removed: boolean }>(`/scraper/jobs/${encodeURIComponent(jobId)}`, {
      method: 'DELETE',
    }),
  listReviewQueue: () => requestJson<ScrapeReviewItemDto[]>('/scraper/review-queue'),
  approveReview: (
    id: string,
    payload?: {
      only_fill_missing?: boolean
      apply_cover?: boolean
      selected_cover_url?: string | null
      write_sidecar?: boolean | null
    },
  ) =>
    requestJson<ScrapeApplyReportDto>(`/scraper/review-queue/${encodeURIComponent(id)}/approve`, {
      method: 'POST',
      body: JSON.stringify(payload ?? {}),
    }),
  dismissReview: (id: string) =>
    requestJson<{ removed: boolean }>(`/scraper/review-queue/${encodeURIComponent(id)}`, {
      method: 'DELETE',
    }),
  listPlugins: () => requestJson<ScraperPluginSummaryDto[]>('/scraper/plugins'),
  getPluginDetail: (id: string) =>
    requestJson<ScraperPluginDetailDto>(`/scraper/plugins/by-id/${encodeURIComponent(id)}`),
  inspectPlugin: (script: string) =>
    requestJson<{ id: string }>('/scraper/plugin-inspection', {
      method: 'POST',
      body: JSON.stringify({ script }),
    }),
  createPlugin: (payload: SaveScraperPluginInput) =>
    requestJson<ScraperPluginSummaryDto>('/scraper/plugins', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  updatePlugin: (id: string, payload: SaveScraperPluginInput & { expected_sha256: string }) =>
    requestJson<ScraperPluginSummaryDto>(`/scraper/plugins/by-id/${encodeURIComponent(id)}`, {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),
  deleteOrResetPlugin: (id: string) =>
    requestJson<ScraperPluginDeleteOutcomeDto>(`/scraper/plugins/by-id/${encodeURIComponent(id)}`, {
      method: 'DELETE',
    }),
  fetchPluginMarket: (repoUrl?: string | null) => {
    const trimmed = repoUrl?.trim() ?? ''
    const suffix = trimmed ? `?repo_url=${encodeURIComponent(trimmed)}` : ''
    return requestJson<ScraperMarketCatalogDto>(`/scraper/plugins/market${suffix}`)
  },
  installMarketPlugin: (payload: InstallMarketScraperPluginInput) =>
    requestJson<ScraperPluginSummaryDto>('/scraper/plugins/market/install', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
}
