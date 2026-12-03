import { computed, reactive, toValue, type Component, type CSSProperties, type MaybeRefOrGetter, type WritableComputedRef } from 'vue'
import { LuBookOpen, LuFilm, LuImage, LuMusic } from 'vue-icons-plus/lu'
import type { MediaKind } from '@/types/api'

export type MediaItemCardAspectPreset = 'poster' | 'square' | 'video'
export type MediaItemCardAspect = MediaItemCardAspectPreset | (string & {})
export type AspectBucket = 'landscape' | 'square' | 'portrait'
export type MediaItemCardLayout = 'vertical' | 'horizontal'
export type MediaItemCoverStyle = 'plain' | 'book' | 'album'
export type LibraryViewMode = 'grid' | 'list'

export interface ParsedCoverAspect {
  /** Canonical ratio string, e.g. `'16:9'`, `'9:16'`, `'4:3'`, `'3:4'`, `'2:3'`, `'1:1'`. */
  canonical: string
  /** CSS `aspect-ratio` property value, e.g. `'16 / 9'`. */
  cssValue: string
  /** Numeric `width / height` ratio. */
  ratio: number
  /** Orientation bucket driving grid density, scroller width, and hero layout. */
  bucket: AspectBucket
}

const ASPECT_PRESETS: Record<MediaItemCardAspectPreset, ParsedCoverAspect> = {
  poster: { canonical: '2:3', cssValue: '2 / 3', ratio: 2 / 3, bucket: 'portrait' },
  square: { canonical: '1:1', cssValue: '1 / 1', ratio: 1, bucket: 'square' },
  video: { canonical: '16:9', cssValue: '16 / 9', ratio: 16 / 9, bucket: 'landscape' },
}

function classifyAspectBucket(ratio: number): AspectBucket {
  if (ratio >= 1.18) return 'landscape'
  if (ratio <= 0.85) return 'portrait'
  return 'square'
}

function formatAspectDim(v: number): string {
  if (Math.abs(Math.round(v) - v) < 1e-6) {
    return String(Math.round(v))
  }
  return v.toFixed(3).replace(/0+$/, '').replace(/\.$/, '')
}

/**
 * Validates and parses a semantic aspect preset (`'poster' | 'square' | 'video'`) or a custom
 * `'W:H'` / `'W/H'` aspect ratio string within `[0.4, 2.5]`.
 */
export function parseCoverAspect(raw?: string | null): ParsedCoverAspect | null {
  if (typeof raw !== 'string') return null
  const trimmed = raw.trim()
  if (!trimmed || trimmed.length > 24) return null

  const lower = trimmed.toLowerCase()
  if (lower === 'poster' || lower === 'square' || lower === 'video') {
    return ASPECT_PRESETS[lower]
  }

  const m = /^(\d+(?:\.\d+)?)\s*[:/]\s*(\d+(?:\.\d+)?)$/.exec(trimmed)
  if (!m) return null
  const w = Number(m[1])
  const h = Number(m[2])
  if (!Number.isFinite(w) || !Number.isFinite(h) || w <= 0 || h <= 0) return null
  const ratio = w / h
  if (ratio < 0.4 || ratio > 2.5) return null

  const wStr = formatAspectDim(w)
  const hStr = formatAspectDim(h)
  return {
    canonical: `${wStr}:${hStr}`,
    cssValue: `${wStr} / ${hStr}`,
    ratio,
    bucket: classifyAspectBucket(ratio),
  }
}

export function normalizeCoverAspect(raw?: string | null): string | null {
  return parseCoverAspect(raw)?.canonical ?? null
}

export function resolveCoverAspect(
  aspect?: MediaItemCardAspect | null,
  fallback: MediaItemCardAspectPreset = 'poster',
): ParsedCoverAspect {
  return parseCoverAspect(aspect) ?? ASPECT_PRESETS[fallback]
}

export function isLandscapeAspect(aspect?: MediaItemCardAspect | null): boolean {
  return resolveCoverAspect(aspect).bucket === 'landscape'
}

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
  const parsed = resolveCoverAspect(aspect)
  if (parsed.canonical === '1:1') return 'aspect-square'
  if (parsed.canonical === '16:9') return 'aspect-video'
  if (parsed.canonical === '2:3') return 'aspect-[2/3]'
  if (parsed.canonical === '3:4') return 'aspect-[3/4]'
  if (parsed.canonical === '4:3') return 'aspect-[4/3]'
  return ''
}

export function aspectStyleFor(aspect: MediaItemCardAspect): CSSProperties {
  const parsed = resolveCoverAspect(aspect)
  return { aspectRatio: parsed.cssValue }
}

export function fixedHeightThumbStyleFor(
  aspect: MediaItemCardAspect,
  heightPx: number,
): CSSProperties {
  const parsed = resolveCoverAspect(aspect)
  const widthPx = Math.max(24, Math.round(heightPx * parsed.ratio))
  return {
    width: `${widthPx}px`,
    height: `${heightPx}px`,
  }
}

export function mediaGridClassFor(aspect: MediaItemCardAspect): string {
  const parsed = resolveCoverAspect(aspect)
  if (parsed.ratio >= 1.45) {
    return 'grid grid-cols-2 gap-2.5 sm:grid-cols-3 sm:gap-3.5 lg:grid-cols-4 xl:grid-cols-5'
  }
  if (parsed.bucket === 'landscape') {
    return 'grid grid-cols-2 gap-3.5 sm:grid-cols-2 md:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5'
  }
  if (parsed.bucket === 'square') {
    return 'grid grid-cols-2 gap-3.5 sm:grid-cols-3 sm:gap-4 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6'
  }
  return 'grid grid-cols-3 gap-3 sm:grid-cols-4 sm:gap-4 md:grid-cols-5 lg:grid-cols-6 xl:grid-cols-7'
}

export function mediaScrollerItemClassFor(aspect: MediaItemCardAspect): string {
  const parsed = resolveCoverAspect(aspect)
  if (parsed.ratio >= 1.45) {
    return 'w-56 shrink-0 sm:w-64 md:w-72'
  }
  if (parsed.bucket === 'landscape') {
    return 'w-44 shrink-0 sm:w-48 md:w-52'
  }
  if (parsed.bucket === 'square') {
    return 'w-36 shrink-0 sm:w-40 md:w-44'
  }
  return 'w-32 shrink-0 sm:w-36 md:w-40'
}

export function mediaBannerItemClassFor(aspect: MediaItemCardAspect): string {
  const parsed = resolveCoverAspect(aspect)
  if (parsed.ratio >= 1.45) {
    return 'w-64 shrink-0 sm:w-72'
  }
  if (parsed.bucket === 'landscape') {
    return 'w-52 shrink-0 sm:w-60'
  }
  return 'snap-start'
}
