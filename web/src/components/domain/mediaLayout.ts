import { computed, reactive, toValue, type Component, type MaybeRefOrGetter, type WritableComputedRef } from 'vue'
import { LuBookOpen, LuFilm, LuImage, LuMusic } from 'vue-icons-plus/lu'
import type { MediaKind } from '@/types/api'

export type MediaItemCardAspect = 'poster' | 'square' | 'video'
export type MediaItemCardLayout = 'vertical' | 'horizontal'
export type MediaItemCoverStyle = 'plain' | 'book' | 'album'
export type LibraryViewMode = 'grid' | 'list'

const LIBRARY_VIEW_MODE_STORAGE_KEY = 'xmedia.library_view_mode'

function loadStoredViewModes(): Partial<Record<MediaKind, LibraryViewMode>> {
  if (typeof window === 'undefined') return {}
  try {
    const raw = window.localStorage.getItem(LIBRARY_VIEW_MODE_STORAGE_KEY)
    if (!raw) return {}
    const parsed = JSON.parse(raw) as Record<string, unknown>
    const out: Partial<Record<MediaKind, LibraryViewMode>> = {}
    for (const k of ['book', 'comic', 'music', 'video'] as const) {
      if (parsed[k] === 'grid' || parsed[k] === 'list') {
        out[k] = parsed[k]
      }
    }
    return out
  } catch {
    return {}
  }
}

const storedViewModes = reactive<Partial<Record<MediaKind, LibraryViewMode>>>(
  loadStoredViewModes(),
)

function persistStoredViewModes(): void {
  if (typeof window === 'undefined') return
  try {
    window.localStorage.setItem(LIBRARY_VIEW_MODE_STORAGE_KEY, JSON.stringify(storedViewModes))
  } catch {
    // Ignore storage quota or private-mode failures
  }
}

export function useLibraryViewMode(
  domain: MaybeRefOrGetter<MediaKind>,
): WritableComputedRef<LibraryViewMode> {
  return computed<LibraryViewMode>({
    get: () => storedViewModes[toValue(domain)] ?? 'grid',
    set: (next) => {
      const normalized: LibraryViewMode = next === 'list' ? 'list' : 'grid'
      storedViewModes[toValue(domain)] = normalized
      persistStoredViewModes()
    },
  })
}

export function mediaListClass(): string {
  return 'grid grid-cols-1 gap-2 sm:gap-2.5'
}

export function resolveDomainAspect(
  domain: MediaKind,
  override?: MediaItemCardAspect,
): MediaItemCardAspect {
  if (override) return override
  if (domain === 'music') return 'square'
  if (domain === 'video') return 'video'
  return 'poster'
}

export function resolveDomainCoverStyle(
  domain: MediaKind,
  override?: MediaItemCoverStyle,
): MediaItemCoverStyle {
  if (override) return override
  if (domain === 'book' || domain === 'comic') return 'book'
  if (domain === 'music') return 'album'
  return 'plain'
}

export function resolveDomainIcon(domain: MediaKind, override?: Component): Component {
  if (override) return override
  switch (domain) {
    case 'comic':
      return LuImage
    case 'music':
      return LuMusic
    case 'video':
      return LuFilm
    case 'book':
    default:
      return LuBookOpen
  }
}

export function aspectClassFor(aspect: MediaItemCardAspect): string {
  switch (aspect) {
    case 'square':
      return 'aspect-square'
    case 'video':
      return 'aspect-video'
    case 'poster':
    default:
      return 'aspect-[2/3]'
  }
}

export function mediaGridClassFor(aspect: MediaItemCardAspect): string {
  if (aspect === 'video') {
    return 'grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4'
  }
  if (aspect === 'square') {
    return 'grid grid-cols-2 gap-3.5 sm:grid-cols-3 sm:gap-4 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6'
  }
  return 'grid grid-cols-3 gap-3 sm:grid-cols-4 sm:gap-4 md:grid-cols-5 lg:grid-cols-6 xl:grid-cols-7'
}
