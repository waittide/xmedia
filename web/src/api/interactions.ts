import { requestJson, withAuthToken } from '@/api/client'
import type { MediaKind } from '@/types/api'

export type InteractionTargetScope = 'local' | 'online' | 'remote'
export type CommentAnchorType = 'none' | 'time_ms' | 'page' | 'paragraph'
export type DanmakuMode = 'scroll' | 'top' | 'bottom'
export type DanmakuSourceKind = 'local' | 'plugin' | 'external' | 'xml'

export interface LocalCommentDto {
  id: string
  source: 'local'
  media_kind: MediaKind
  target_scope: InteractionTargetScope
  target_key: string
  sub_key: string
  anchor_type: CommentAnchorType
  anchor_value: string
  parent_id?: string | null
  reply_to_user_name?: string | null
  user_id: string
  author_name: string
  content: string
  created_at: string
  can_delete: boolean
  reply_count: number
  replies?: LocalCommentDto[]
}

export interface LocalCommentsPageDto {
  items: LocalCommentDto[]
  total: number
  total_with_replies: number
  page: number
  page_size: number
  has_more: boolean
  anchor_counts?: Record<string, number>
}

export interface BatchAnchorCountsDto {
  counts_by_sub_key: Record<string, Record<string, number>>
}

export interface LocalDanmakuDto {
  id: string
  source: 'local'
  anchor_ms: number
  page_index?: number | null
  paragraph_index?: number | null
  mode: DanmakuMode
  color: string
  text: string
  user_id: string
  author_name: string
  created_at: string
  can_delete: boolean
}

export interface LocalDanmakuListDto {
  items: LocalDanmakuDto[]
  total: number
}

export interface PluginCommentItemDto {
  id: string
  author: string
  avatar_url?: string | null
  proxy_avatar_url?: string | null
  content: string
  created_at?: string | null
  likes: number
  reply_count: number
  location?: string | null
  reply_to?: string | null
  replies?: PluginCommentItemDto[]
}

export interface PluginCommentsResponseDto {
  source_id: string
  source_name: string
  supported: boolean
  items: PluginCommentItemDto[]
  total?: number | null
  page: number
  has_more: boolean
}

export interface PluginDanmakuItemDto {
  id: string
  time_ms: number
  mode: DanmakuMode | string
  color: string
  text: string
  author?: string | null
  source: DanmakuSourceKind | string
}

export interface PluginDanmakuResponseDto {
  source_id: string
  source_name: string
  supported: boolean
  source_label?: string | null
  items: PluginDanmakuItemDto[]
  total: number
}

export interface VideoDanmakuSearchCandidateDto {
  source_id: string
  source_name: string
  danmaku_id: string
  title: string
  episode_title?: string | null
  episode_number?: number | null
  danmaku_count?: number | null
}

export interface VideoDanmakuSearchResponseDto {
  sources_queried: number
  candidates: VideoDanmakuSearchCandidateDto[]
  errors?: Array<{
    source_id: string
    source_name: string
    error: string
  }>
}

export interface LocalVideoXmlDanmakuDto {
  has_uploaded: boolean
  has_sidecar: boolean
  source_kind?: string | null
  source_label?: string | null
  items: PluginDanmakuItemDto[]
  total: number
}

export interface UnifiedDanmakuItem {
  id: string
  timeMs: number
  mode: DanmakuMode
  color: string
  text: string
  author?: string | null
  source: DanmakuSourceKind
  canDelete?: boolean
}

export interface DanmakuSettings {
  enabled: boolean
  opacity: number
  fontSize: number
  areaRatio: number
  speed: number
  density: 'low' | 'medium' | 'high'
  showScroll: boolean
  showTop: boolean
  showBottom: boolean
}

export const DEFAULT_DANMAKU_SETTINGS: DanmakuSettings = {
  enabled: true,
  opacity: 0.88,
  fontSize: 18,
  areaRatio: 0.65,
  speed: 1.0,
  density: 'medium',
  showScroll: true,
  showTop: true,
  showBottom: true,
}

type DanmakuSettingsDomain = 'video' | 'music' | 'comic'

const DANMAKU_DEFAULTS: Record<DanmakuSettingsDomain, DanmakuSettings> = {
  video: DEFAULT_DANMAKU_SETTINGS,
  music: { ...DEFAULT_DANMAKU_SETTINGS, enabled: false, opacity: 0.72, fontSize: 15, areaRatio: 0.55 },
  comic: { ...DEFAULT_DANMAKU_SETTINGS, enabled: false, opacity: 0.85, fontSize: 15, areaRatio: 0.45 },
}

function clampNum(v: number, min: number, max: number): number {
  return Number.isFinite(v) ? Math.max(min, Math.min(max, v)) : min
}

export function loadDanmakuSettings(domain: DanmakuSettingsDomain): DanmakuSettings {
  const fallback = { ...DANMAKU_DEFAULTS[domain] }
  if (typeof window === 'undefined') return fallback
  try {
    const raw = window.localStorage.getItem(`xmedia.danmaku_settings.${domain}`)
    if (!raw) return fallback
    const p = JSON.parse(raw) as Partial<DanmakuSettings>
    return {
      ...fallback,
      ...p,
      opacity: clampNum(p.opacity ?? fallback.opacity, 0.25, 1),
      fontSize: clampNum(p.fontSize ?? fallback.fontSize, 12, 30),
      areaRatio: clampNum(p.areaRatio ?? fallback.areaRatio, 0.25, 1),
      speed: clampNum(p.speed ?? fallback.speed, 0.6, 1.8),
      density: p.density === 'low' || p.density === 'high' || p.density === 'medium' ? p.density : fallback.density,
    }
  } catch {
    return fallback
  }
}

export function saveDanmakuSettings(domain: DanmakuSettingsDomain, settings: DanmakuSettings): void {
  if (typeof window === 'undefined') return
  try {
    window.localStorage.setItem(`xmedia.danmaku_settings.${domain}`, JSON.stringify(settings))
  } catch {
    // ignore storage errors
  }
}

export function normalizeDanmakuMode(raw?: string | null): DanmakuMode {
  return raw === 'top' || raw === 'bottom' ? raw : 'scroll'
}

export function normalizeDanmakuSource(raw?: string | null): DanmakuSourceKind {
  return raw === 'local' || raw === 'external' || raw === 'xml' ? raw : 'plugin'
}

export function localDanmakuToUnified(item: LocalDanmakuDto): UnifiedDanmakuItem {
  return {
    id: `local:${item.id}`,
    timeMs: item.anchor_ms,
    mode: normalizeDanmakuMode(item.mode),
    color: item.color || '#FFFFFF',
    text: item.text,
    author: item.author_name,
    source: 'local',
    canDelete: item.can_delete,
  }
}

export function pluginDanmakuToUnified(item: PluginDanmakuItemDto): UnifiedDanmakuItem {
  return {
    id: `${item.source || 'plugin'}:${item.id}`,
    timeMs: item.time_ms,
    mode: normalizeDanmakuMode(item.mode),
    color: item.color || '#FFFFFF',
    text: item.text,
    author: item.author ?? null,
    source: normalizeDanmakuSource(item.source),
  }
}

export function resolveCommentAvatarUrl(item: PluginCommentItemDto): string | null {
  return item.proxy_avatar_url ? withAuthToken(item.proxy_avatar_url) : null
}

/** Single-source canonical interaction target builders across online, tracked, and local modes. */
export function canonicalOnlineTargetKey(sourceId: string, itemRef: string): string {
  return sourceId && itemRef ? `${sourceId}::${itemRef}` : ''
}

export function canonicalComicTarget(opts: {
  seriesId?: string | null
  chapterId?: string | null
  seriesTracking?: { source_id: string; comic_url: string } | null
  chapterTracking?: { source_id: string; chapter_url: string } | null
}): {
  scope: InteractionTargetScope
  targetKey: string
  subKey: string
  sourceId: string | null
  detailUrl: string | null
  chapterUrl: string | null
} {
  if (opts.seriesTracking?.source_id && opts.seriesTracking.comic_url) {
    return {
      scope: 'online',
      targetKey: canonicalOnlineTargetKey(opts.seriesTracking.source_id, opts.seriesTracking.comic_url),
      subKey: opts.chapterTracking?.chapter_url || opts.chapterId || '',
      sourceId: opts.seriesTracking.source_id,
      detailUrl: opts.seriesTracking.comic_url,
      chapterUrl: opts.chapterTracking?.chapter_url ?? null,
    }
  }
  return {
    scope: 'local',
    targetKey: opts.seriesId || '',
    subKey: opts.chapterId || '',
    sourceId: opts.chapterTracking?.source_id ?? null,
    detailUrl: null,
    chapterUrl: opts.chapterTracking?.chapter_url ?? null,
  }
}

/** FNV-1a 32-bit hex fingerprint (8 chars) of normalized paragraph text for drift-proof book anchors. */
export function paragraphTextFingerprint(text: string): string {
  const norm = text
    .replace(/[\s\u3000\p{P}\p{S}]+/gu, '')
    .toLowerCase()
    .slice(0, 24)
  let h = 0x811c9dc5
  for (let i = 0; i < norm.length; i++) {
    h ^= norm.charCodeAt(i)
    h = Math.imul(h, 0x01000193)
  }
  return (h >>> 0).toString(16).padStart(8, '0')
}

export function encodeBookParagraphAnchor(index: number, paragraphText: string): string {
  return `${index}|${paragraphTextFingerprint(paragraphText)}`
}

export interface ResolvedParagraphAnchorMap {
  counts: Record<string, number>
  /** Maps paragraph index -> canonical DB anchor_value to query/post against for backward compatibility. */
  anchorValues: Record<number, string>
}

export function resolveChapterParagraphAnchors(
  paragraphs: readonly string[],
  rawCounts: Record<string, number> | undefined,
): ResolvedParagraphAnchorMap {
  const counts: Record<string, number> = {}
  const anchorValues: Record<number, string> = {}
  if (!rawCounts || Object.keys(rawCounts).length === 0 || paragraphs.length === 0) {
    return { counts, anchorValues }
  }

  const fps = paragraphs.map(paragraphTextFingerprint)
  for (const [rawKey, rawCount] of Object.entries(rawCounts)) {
    if (!rawCount || rawCount <= 0) continue
    const pipe = rawKey.indexOf('|')
    if (pipe > 0) {
      const idx = Number.parseInt(rawKey.slice(0, pipe), 10)
      const fp = rawKey.slice(pipe + 1)
      let matched = -1
      if (Number.isInteger(idx) && idx >= 0 && idx < fps.length && fps[idx] === fp) {
        matched = idx
      } else if (fp) {
        // Search nearby window (+/-6) first, then full chapter for exact text fingerprint match.
        const center = Number.isInteger(idx) ? Math.max(0, Math.min(fps.length - 1, idx)) : 0
        for (let delta = 1; delta <= 6 && matched < 0; delta++) {
          if (center - delta >= 0 && fps[center - delta] === fp) matched = center - delta
          else if (center + delta < fps.length && fps[center + delta] === fp) matched = center + delta
        }
        if (matched < 0) matched = fps.indexOf(fp)
        if (matched < 0 && Number.isInteger(idx) && idx >= 0 && idx < fps.length) matched = idx
      }
      if (matched >= 0) {
        const k = String(matched)
        counts[k] = (counts[k] ?? 0) + rawCount
        anchorValues[matched] = rawKey
      }
    } else {
      const idx = Number.parseInt(rawKey, 10)
      if (Number.isInteger(idx) && idx >= 0 && idx < paragraphs.length) {
        const k = String(idx)
        counts[k] = (counts[k] ?? 0) + rawCount
        if (!anchorValues[idx]) anchorValues[idx] = rawKey
      }
    }
  }
  return { counts, anchorValues }
}

function buildQuery(params: Record<string, string | number | undefined | null>): string {
  const sp = new URLSearchParams()
  for (const [k, v] of Object.entries(params)) {
    if (v !== undefined && v !== null && String(v) !== '') sp.set(k, String(v))
  }
  const s = sp.toString()
  return s ? `?${s}` : ''
}

export const interactionsApi = {
  listComments(
    params: {
      media_kind: MediaKind
      target_scope?: InteractionTargetScope
      target_key: string
      sub_key?: string
      anchor_type?: CommentAnchorType
      anchor_value?: string
      sort?: 'latest' | 'oldest'
      page?: number
      page_size?: number
    },
    options?: { signal?: AbortSignal },
  ): Promise<LocalCommentsPageDto> {
    return requestJson(`/interactions/comments${buildQuery(params)}`, { signal: options?.signal })
  },

  batchAnchorCounts(
    params: {
      media_kind: MediaKind
      target_scope?: InteractionTargetScope
      target_key: string
      sub_keys: string[]
      anchor_type?: CommentAnchorType
    },
    options?: { signal?: AbortSignal },
  ): Promise<BatchAnchorCountsDto> {
    return requestJson(
      `/interactions/comments/anchor-counts${buildQuery({
        media_kind: params.media_kind,
        target_scope: params.target_scope,
        target_key: params.target_key,
        sub_keys: params.sub_keys.join(','),
        anchor_type: params.anchor_type ?? 'paragraph',
      })}`,
      { signal: options?.signal },
    )
  },

  createComment(input: {
    media_kind: MediaKind
    target_scope?: InteractionTargetScope
    target_key: string
    sub_key?: string
    anchor_type?: CommentAnchorType
    anchor_value?: string
    parent_id?: string | null
    reply_to_user_name?: string | null
    content: string
  }): Promise<LocalCommentDto> {
    return requestJson('/interactions/comments', { method: 'POST', body: JSON.stringify(input) })
  },

  deleteComment(id: string): Promise<void> {
    return requestJson(`/interactions/comments/${encodeURIComponent(id)}`, { method: 'DELETE' })
  },

  listDanmaku(
    params: {
      media_kind: MediaKind
      target_scope?: InteractionTargetScope
      target_key: string
      sub_key?: string
      page_index?: number
    },
    options?: { signal?: AbortSignal },
  ): Promise<LocalDanmakuListDto> {
    return requestJson(`/interactions/danmaku${buildQuery(params)}`, { signal: options?.signal })
  },

  createDanmaku(input: {
    media_kind: MediaKind
    target_scope?: InteractionTargetScope
    target_key: string
    sub_key?: string
    anchor_ms?: number
    page_index?: number | null
    paragraph_index?: number | null
    mode?: DanmakuMode
    color?: string
    text: string
  }): Promise<LocalDanmakuDto> {
    return requestJson('/interactions/danmaku', { method: 'POST', body: JSON.stringify(input) })
  },

  deleteDanmaku(id: string): Promise<void> {
    return requestJson(`/interactions/danmaku/${encodeURIComponent(id)}`, { method: 'DELETE' })
  },
}

interface OnlineCommentsParams {
  source_id: string
  target_id?: string | null
  detail_url?: string | null
  play_url?: string | null
  track_id?: string | null
  chapter_url?: string | null
  page?: number
  sort?: 'hot' | 'latest'
}

interface OnlineDanmakuParams {
  source_id: string
  danmaku_id?: string | null
  play_url?: string | null
  detail_url?: string | null
  target_id?: string | null
  group_name?: string | null
  chapter_url?: string | null
}

function postOnlineInteraction<T>(
  domain: MediaKind,
  endpoint: 'comments' | 'danmaku',
  body: Record<string, unknown>,
  options?: { signal?: AbortSignal },
): Promise<T> {
  return requestJson(`/${domain}/online/${endpoint}`, {
    method: 'POST',
    body: JSON.stringify(body),
    signal: options?.signal,
  })
}

export const videoInteractionsApi = {
  fetchOnlineComments(params: OnlineCommentsParams, options?: { signal?: AbortSignal }) {
    return postOnlineInteraction<PluginCommentsResponseDto>(
      'video',
      'comments',
      { ...params, page: params.page ?? 1, sort: params.sort ?? 'hot' },
      options,
    )
  },

  fetchOnlineDanmaku(params: OnlineDanmakuParams, options?: { signal?: AbortSignal }) {
    return postOnlineInteraction<PluginDanmakuResponseDto>('video', 'danmaku', { ...params }, options)
  },

  searchOnlineDanmaku(
    params: {
      title?: string
      keyword?: string | null
      episode?: string | null
      episode_number?: number | null
      file_name?: string | null
      duration_secs?: number | null
      source_ids?: string[]
    },
    options?: { signal?: AbortSignal },
  ): Promise<VideoDanmakuSearchResponseDto> {
    return requestJson('/video/online/danmaku/search', {
      method: 'POST',
      body: JSON.stringify(params),
      signal: options?.signal,
    })
  },

  getLocalXmlDanmaku(videoId: string, options?: { signal?: AbortSignal }): Promise<LocalVideoXmlDanmakuDto> {
    return requestJson(`/video/videos/${encodeURIComponent(videoId)}/danmaku`, { signal: options?.signal })
  },

  uploadLocalXmlDanmaku(videoId: string, file: File): Promise<LocalVideoXmlDanmakuDto> {
    const form = new FormData()
    form.append('file', file)
    return requestJson(`/video/videos/${encodeURIComponent(videoId)}/danmaku`, { method: 'POST', body: form })
  },

  deleteLocalXmlDanmaku(videoId: string): Promise<void> {
    return requestJson(`/video/videos/${encodeURIComponent(videoId)}/danmaku`, { method: 'DELETE' })
  },
}

export const musicInteractionsApi = {
  fetchOnlineComments(params: OnlineCommentsParams, options?: { signal?: AbortSignal }) {
    return postOnlineInteraction<PluginCommentsResponseDto>(
      'music',
      'comments',
      { ...params, page: params.page ?? 1, sort: params.sort ?? 'hot' },
      options,
    )
  },
  fetchOnlineDanmaku(params: OnlineDanmakuParams, options?: { signal?: AbortSignal }) {
    return postOnlineInteraction<PluginDanmakuResponseDto>('music', 'danmaku', { ...params }, options)
  },
}

export const comicInteractionsApi = {
  fetchOnlineComments(params: OnlineCommentsParams, options?: { signal?: AbortSignal }) {
    return postOnlineInteraction<PluginCommentsResponseDto>(
      'comic',
      'comments',
      { ...params, page: params.page ?? 1, sort: params.sort ?? 'hot' },
      options,
    )
  },
  fetchOnlineDanmaku(params: OnlineDanmakuParams, options?: { signal?: AbortSignal }) {
    return postOnlineInteraction<PluginDanmakuResponseDto>('comic', 'danmaku', { ...params }, options)
  },
}

export const bookInteractionsApi = {
  fetchOnlineComments(params: OnlineCommentsParams, options?: { signal?: AbortSignal }) {
    return postOnlineInteraction<PluginCommentsResponseDto>(
      'book',
      'comments',
      { ...params, page: params.page ?? 1, sort: params.sort ?? 'hot' },
      options,
    )
  },
}
