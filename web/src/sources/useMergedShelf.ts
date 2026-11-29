import {
  computed,
  ref,
  toValue,
  watch,
  type ComputedRef,
  type MaybeRefOrGetter,
  type Ref,
} from 'vue'
import { withAuthToken } from '@/api/client'
import { invalidateHomeCache } from '@/config/homeCache'
import type { MediaKind } from '@/types/api'
import { getDomainPlugin, type MergedShelfView } from './domainRegistry'
import { onlineItemsApi } from './onlineItemsApi'
import { itemRoute, playRoute } from './routes'
import {
  isAvailabilityBlocked,
  onlineProgressToPlayPosition,
  type MediaItemVM,
  type OnlineItem,
  type SourceScope,
  type TrackedItemRef,
} from './types'
import { seedOnlineItemStateCache } from './useOnlineItemState'

export type { MergedShelfView } from './domainRegistry'

export interface UseMergedShelfOptions {
  limit?: number
  /** Filter by source scope. Default: `'all'`. */
  scope?: MaybeRefOrGetter<SourceScope | 'all'>
  /** Optional source ID filter when `includeOnline` is true. */
  sourceId?: MaybeRefOrGetter<string | null>
  /** Optional client-side keyword filter. */
  query?: MaybeRefOrGetter<string>
  /** Include persisted online & remote items from `/online/items`. Default: `false`. */
  includeOnline?: boolean
  /** Automatically fetch when inputs change. Default: `true`. */
  autoLoad?: boolean
}

export interface UseMergedShelfReturn {
  items: ComputedRef<MediaItemVM[]>
  loading: Ref<boolean>
  error: Ref<string | null>
  refresh: (force?: boolean) => Promise<void>
}

export function parseTimestampMs(raw: number | string | null | undefined): number {
  if (raw === null || raw === undefined) return 0
  if (typeof raw === 'number') {
    if (!Number.isFinite(raw) || raw <= 0) return 0
    return raw < 1e12 ? raw * 1000 : raw
  }
  const trimmed = raw.trim()
  if (!trimmed) return 0
  if (/^\d+$/.test(trimmed)) {
    const num = Number(trimmed)
    if (!Number.isFinite(num) || num <= 0) return 0
    return num < 1e12 ? num * 1000 : num
  }
  const parsed = Date.parse(trimmed)
  return Number.isFinite(parsed) ? parsed : 0
}

function resolveOnlineItemCover(item: OnlineItem): string | undefined {
  const raw = item.cover_url?.trim()
  if (!raw) return undefined
  if (raw.startsWith('/_app/') || raw.startsWith('/api/')) {
    return withAuthToken(raw)
  }
  if (item.source_kind === 'remote') {
    return raw
  }
  if (!/^https?:\/\//i.test(raw)) {
    return raw
  }
  const qs = new URLSearchParams({ url: raw, source_id: item.source_id })
  switch (item.media_kind) {
    case 'book':
      return withAuthToken(`/api/v1/book/online/cover-proxy?${qs.toString()}`)
    case 'comic':
      return withAuthToken(`/api/v1/comic/online/image-proxy?${qs.toString()}`)
    case 'music':
      return withAuthToken(`/api/v1/music/online/cover-proxy?${qs.toString()}`)
    case 'video':
      return withAuthToken(`/api/v1/video/online/cover-proxy?${qs.toString()}`)
  }
}

function extractExtraStringMap(extra: Record<string, unknown> | null | undefined): Record<string, string> | undefined {
  if (!extra || typeof extra !== 'object' || Array.isArray(extra)) return undefined
  const out: Record<string, string> = {}
  for (const [k, v] of Object.entries(extra)) {
    if (typeof v === 'string' && v.trim()) {
      out[k] = v.trim()
    }
  }
  return Object.keys(out).length > 0 ? out : undefined
}

function mapOnlineItemToVM(item: OnlineItem): MediaItemVM {
  const extraStr = extractExtraStringMap(item.extra)
  const cover = resolveOnlineItemCover(item)
  const ref: TrackedItemRef = {
    scope: item.source_kind,
    domain: item.media_kind,
    sourceId: item.source_id,
    ref: item.item_key,
    hints: {
      title: item.title,
      author: item.subtitle ?? undefined,
      cover,
      extra: extraStr,
    },
  }
  const pos = item.progress ? onlineProgressToPlayPosition(item.progress) : undefined
  const ratio = item.progress_ratio
  const progressPercent =
    ratio !== null && Number.isFinite(ratio)
      ? Math.min(100, Math.max(0, Math.round(ratio * 100)))
      : undefined
  const status = item.progress?.unit_title?.trim() || undefined

  return {
    ref,
    title: item.title,
    subtitle: item.subtitle ?? undefined,
    cover,
    badge: {
      source: item.source_name || undefined,
      sourceKind: item.source_kind,
      progressPercent,
      status,
      availability: item.availability,
      blocked: isAvailabilityBlocked(item.availability),
    },
    to: itemRoute(ref),
    playTo: playRoute(ref, pos ?? undefined),
    sortTimestamp: parseTimestampMs(item.progress_at ?? item.updated_at),
  }
}

export function useMergedShelf(
  domain: MaybeRefOrGetter<MediaKind>,
  view: MaybeRefOrGetter<MergedShelfView>,
  options: UseMergedShelfOptions = {},
): UseMergedShelfReturn {
  const autoLoad = options.autoLoad ?? true
  const includeOnline = options.includeOnline ?? false
  const limit = options.limit ?? 50

  const rawItems = ref<MediaItemVM[]>([])
  const loading = ref(false)
  const error = ref<string | null>(null)
  let reqSeq = 0

  const activeDomain = computed(() => toValue(domain))
  const activeView = computed(() => toValue(view))
  const activeScope = computed<SourceScope | 'all'>(() => toValue(options.scope) ?? 'all')
  const activeQuery = computed<string>(() => toValue(options.query)?.trim() ?? '')

  const items = computed<MediaItemVM[]>(() => rawItems.value)

  async function refresh(force = false): Promise<void> {
    const d = activeDomain.value
    const v = activeView.value
    const scope = activeScope.value
    const q = activeQuery.value
    const seq = ++reqSeq

    if (!includeOnline && scope !== 'all' && scope !== 'local') {
      rawItems.value = []
      error.value = null
      loading.value = false
      return
    }

    if (force) {
      invalidateHomeCache(d)
    }

    loading.value = true
    error.value = null

    try {
      const wantLocal = scope === 'all' || scope === 'local'
      const wantOnline = includeOnline && (scope === 'all' || scope === 'online' || scope === 'remote')
      const [localRes, onlineRes] = await Promise.allSettled([
        wantLocal ? getDomainPlugin(d).fetchLocalShelfItems(v, limit) : Promise.resolve<MediaItemVM[]>([]),
        wantOnline
          ? onlineItemsApi.list(d, {
              view: v === 'continue' ? 'history' : 'favorites',
              source_kind: scope === 'online' || scope === 'remote' ? scope : undefined,
              limit,
            })
          : Promise.resolve({ items: [] as OnlineItem[], total: 0 }),
      ])
      if (seq !== reqSeq) return

      const localItems = localRes.status === 'fulfilled' ? localRes.value : []
      const onlineDtos = onlineRes.status === 'fulfilled' ? onlineRes.value.items : []
      if (onlineDtos.length > 0) {
        seedOnlineItemStateCache(onlineDtos)
      }
      const onlineItems = onlineDtos.map(mapOnlineItemToVM)

      if (localRes.status === 'rejected' && onlineRes.status === 'rejected') {
        throw localRes.reason
      }

      const merged = [...localItems, ...onlineItems]
      const needle = q.toLowerCase()
      const filtered = needle
        ? merged.filter(
            (m) =>
              m.title.toLowerCase().includes(needle) ||
              (m.subtitle?.toLowerCase().includes(needle) ?? false) ||
              (m.badge?.source?.toLowerCase().includes(needle) ?? false),
          )
        : merged

      filtered.sort((a, b) => (b.sortTimestamp ?? 0) - (a.sortTimestamp ?? 0))
      rawItems.value = limit > 0 ? filtered.slice(0, limit) : filtered
    } catch (err) {
      if (seq !== reqSeq) return
      error.value = err instanceof Error ? err.message : String(err)
    } finally {
      if (seq === reqSeq) {
        loading.value = false
      }
    }
  }

  if (autoLoad) {
    watch(
      [activeDomain, activeView, activeScope, activeQuery],
      () => {
        void refresh()
      },
      { immediate: true },
    )
  }

  return {
    items,
    loading,
    error,
    refresh,
  }
}
