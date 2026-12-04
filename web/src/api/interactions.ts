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

const VIDEO_DANMAKU_SETTINGS_KEY = 'xmedia.danmaku_settings.video'
const MUSIC_DANMAKU_SETTINGS_KEY = 'xmedia.danmaku_settings.music'
const COMIC_DANMAKU_SETTINGS_KEY = 'xmedia.danmaku_settings.comic'

function danmakuSettingsKey(domain: 'video' | 'music' | 'comic'): string {
  if (domain === 'music') return MUSIC_DANMAKU_SETTINGS_KEY
  if (domain === 'comic') return COMIC_DANMAKU_SETTINGS_KEY
  return VIDEO_DANMAKU_SETTINGS_KEY
}

export function loadDanmakuSettings(domain: 'video' | 'music' | 'comic'): DanmakuSettings {
  const fallback: DanmakuSettings =
    domain === 'music'
      ? { ...DEFAULT_DANMAKU_SETTINGS, enabled: false, opacity: 0.72, fontSize: 15, areaRatio: 0.55 }
      : domain === 'comic'
        ? { ...DEFAULT_DANMAKU_SETTINGS, enabled: false, opacity: 0.85, fontSize: 15, areaRatio: 0.45 }
        : { ...DEFAULT_DANMAKU_SETTINGS }
  if (typeof window === 'undefined') return fallback
  try {
    const key = danmakuSettingsKey(domain)
    const raw = window.localStorage.getItem(key)
    if (!raw) return fallback
    const parsed = JSON.parse(raw) as Partial<DanmakuSettings>
    return {
      ...fallback,
      ...parsed,
      opacity: clampNum(parsed.opacity ?? fallback.opacity, 0.25, 1),
      fontSize: clampNum(parsed.fontSize ?? fallback.fontSize, 12, 30),
      areaRatio: clampNum(parsed.areaRatio ?? fallback.areaRatio, 0.25, 1),
      speed: clampNum(parsed.speed ?? fallback.speed, 0.6, 1.8),
      density:
        parsed.density === 'low' || parsed.density === 'high' || parsed.density === 'medium'
          ? parsed.density
          : fallback.density,
    }
  } catch {
    return fallback
  }
}

export function saveDanmakuSettings(
  domain: 'video' | 'music' | 'comic',
  settings: DanmakuSettings,
): void {
  if (typeof window === 'undefined') return
  try {
    const key = danmakuSettingsKey(domain)
    window.localStorage.setItem(key, JSON.stringify(settings))
  } catch {
    // ignore storage errors
  }
}

function clampNum(v: number, min: number, max: number): number {
  if (!Number.isFinite(v)) return min
  return Math.max(min, Math.min(max, v))
}

export function normalizeDanmakuMode(raw?: string | null): DanmakuMode {
  if (raw === 'top' || raw === 'bottom') return raw
  return 'scroll'
}

export function normalizeDanmakuSource(raw?: string | null): DanmakuSourceKind {
  if (raw === 'local' || raw === 'external' || raw === 'xml') return raw
  return 'plugin'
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
  if (item.proxy_avatar_url) {
    return withAuthToken(item.proxy_avatar_url)
  }
  return null
}

function buildQuery(params: Record<string, string | number | undefined | null>): string {
  const sp = new URLSearchParams()
  for (const [k, v] of Object.entries(params)) {
    if (v !== undefined && v !== null && String(v) !== '') {
      sp.set(k, String(v))
    }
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
    return requestJson(`/interactions/comments${buildQuery(params)}`, {
      signal: options?.signal,
    })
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
    return requestJson('/interactions/comments', {
      method: 'POST',
      body: JSON.stringify(input),
    })
  },

  deleteComment(id: string): Promise<void> {
    return requestJson(`/interactions/comments/${encodeURIComponent(id)}`, {
      method: 'DELETE',
    })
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
    return requestJson(`/interactions/danmaku${buildQuery(params)}`, {
      signal: options?.signal,
    })
  },

  createDanmaku(input: {
    media_kind: MediaKind
    target_scope?: InteractionTargetScope
    target_key: string
    sub_key?: string
    anchor_ms?: number
    page_index?: number
    paragraph_index?: number
    mode?: DanmakuMode
    color?: string
    text: string
  }): Promise<LocalDanmakuDto> {
    return requestJson('/interactions/danmaku', {
      method: 'POST',
      body: JSON.stringify(input),
    })
  },

  deleteDanmaku(id: string): Promise<void> {
    return requestJson(`/interactions/danmaku/${encodeURIComponent(id)}`, {
      method: 'DELETE',
    })
  },
}

export const videoInteractionsApi = {
  fetchOnlineComments(
    params: {
      source_id: string
      target_id?: string | null
      detail_url?: string | null
      play_url?: string | null
      page?: number
      sort?: 'hot' | 'latest'
    },
    options?: { signal?: AbortSignal },
  ): Promise<PluginCommentsResponseDto> {
    return requestJson('/video/online/comments', {
      method: 'POST',
      body: JSON.stringify({
        source_id: params.source_id,
        target_id: params.target_id ?? null,
        detail_url: params.detail_url ?? null,
        play_url: params.play_url ?? null,
        page: params.page ?? 1,
        sort: params.sort ?? 'hot',
      }),
      signal: options?.signal,
    })
  },

  fetchOnlineDanmaku(
    params: {
      source_id: string
      danmaku_id?: string | null
      play_url?: string | null
      detail_url?: string | null
      target_id?: string | null
      group_name?: string | null
    },
    options?: { signal?: AbortSignal },
  ): Promise<PluginDanmakuResponseDto> {
    return requestJson('/video/online/danmaku', {
      method: 'POST',
      body: JSON.stringify({
        source_id: params.source_id,
        danmaku_id: params.danmaku_id ?? null,
        play_url: params.play_url ?? null,
        detail_url: params.detail_url ?? null,
        target_id: params.target_id ?? null,
        group_name: params.group_name ?? null,
      }),
      signal: options?.signal,
    })
  },

  searchOnlineDanmaku(
    params: {
      title: string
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

  getLocalXmlDanmaku(
    videoId: string,
    options?: { signal?: AbortSignal },
  ): Promise<LocalVideoXmlDanmakuDto> {
    return requestJson(`/video/videos/${encodeURIComponent(videoId)}/danmaku`, {
      signal: options?.signal,
    })
  },

  uploadLocalXmlDanmaku(videoId: string, file: File): Promise<LocalVideoXmlDanmakuDto> {
    const form = new FormData()
    form.append('file', file)
    return requestJson(`/video/videos/${encodeURIComponent(videoId)}/danmaku`, {
      method: 'POST',
      body: form,
    })
  },

  deleteLocalXmlDanmaku(videoId: string): Promise<void> {
    return requestJson(`/video/videos/${encodeURIComponent(videoId)}/danmaku`, {
      method: 'DELETE',
    })
  },
}

export const musicInteractionsApi = {
  fetchOnlineComments(
    params: {
      source_id: string
      target_id?: string | null
      track_id?: string | null
      detail_url?: string | null
      page?: number
      sort?: 'hot' | 'latest'
    },
    options?: { signal?: AbortSignal },
  ): Promise<PluginCommentsResponseDto> {
    return requestJson('/music/online/comments', {
      method: 'POST',
      body: JSON.stringify({
        source_id: params.source_id,
        target_id: params.target_id ?? null,
        track_id: params.track_id ?? null,
        detail_url: params.detail_url ?? null,
        page: params.page ?? 1,
        sort: params.sort ?? 'hot',
      }),
      signal: options?.signal,
    })
  },

  fetchOnlineDanmaku(
    params: {
      source_id: string
      target_id?: string | null
      detail_url?: string | null
    },
    options?: { signal?: AbortSignal },
  ): Promise<PluginDanmakuResponseDto> {
    return requestJson('/music/online/danmaku', {
      method: 'POST',
      body: JSON.stringify({
        source_id: params.source_id,
        target_id: params.target_id ?? null,
        detail_url: params.detail_url ?? null,
      }),
      signal: options?.signal,
    })
  },
}

export const comicInteractionsApi = {
  fetchOnlineComments(
    params: {
      source_id: string
      target_id?: string | null
      detail_url?: string | null
      chapter_url?: string | null
      page?: number
      sort?: 'hot' | 'latest'
    },
    options?: { signal?: AbortSignal },
  ): Promise<PluginCommentsResponseDto> {
    return requestJson('/comic/online/comments', {
      method: 'POST',
      body: JSON.stringify({
        source_id: params.source_id,
        target_id: params.target_id ?? null,
        detail_url: params.detail_url ?? null,
        chapter_url: params.chapter_url ?? null,
        page: params.page ?? 1,
        sort: params.sort ?? 'hot',
      }),
      signal: options?.signal,
    })
  },

  fetchOnlineDanmaku(
    params: {
      source_id: string
      target_id?: string | null
      detail_url?: string | null
      chapter_url?: string | null
    },
    options?: { signal?: AbortSignal },
  ): Promise<PluginDanmakuResponseDto> {
    return requestJson('/comic/online/danmaku', {
      method: 'POST',
      body: JSON.stringify({
        source_id: params.source_id,
        target_id: params.target_id ?? null,
        detail_url: params.detail_url ?? null,
        chapter_url: params.chapter_url ?? null,
      }),
      signal: options?.signal,
    })
  },
}

export const bookInteractionsApi = {
  fetchOnlineComments(
    params: {
      source_id: string
      target_id?: string | null
      detail_url?: string | null
      chapter_url?: string | null
      page?: number
      sort?: 'hot' | 'latest'
    },
    options?: { signal?: AbortSignal },
  ): Promise<PluginCommentsResponseDto> {
    return requestJson('/book/online/comments', {
      method: 'POST',
      body: JSON.stringify({
        source_id: params.source_id,
        target_id: params.target_id ?? null,
        detail_url: params.detail_url ?? null,
        chapter_url: params.chapter_url ?? null,
        page: params.page ?? 1,
        sort: params.sort ?? 'hot',
      }),
      signal: options?.signal,
    })
  },
}
