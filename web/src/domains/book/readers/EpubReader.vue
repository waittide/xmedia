<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import ePub, { type Book, type Rendition } from 'epubjs'
import { LuChevronLeft, LuChevronRight } from 'vue-icons-plus/lu'
import { getActiveAuthHeader } from '@/api/appHost'
import { MediaErrorState } from '@/components/domain'
import { MdCircularProgress, MdIconButton } from '@/components/ui'
import {
  hasActiveOverlayFocus,
  isEditableInputElement,
  resolveDirectionalTurn,
  useHeldTurnGate,
} from '@/composables/usePageFocusOwnership'
import { api } from '@/domains/book/api'
import { useReaderAppearance } from '@/domains/book/composables/useReaderAppearance'
import { useBookI18n as useI18n } from '@/domains/book/i18n'
import type { ReaderLiveStatus } from '@/domains/book/readerSchemes'
import type { ReadingLocation, TocItem } from '@/domains/book/types'
import { usePreferencesStore } from '@/stores/preferences'

export interface EpubIllustrationItem {
  id: string
  src: string
  alt: string
  chapterIndex: number
  chapterTitle: string
  sectionHref: string
}
import {
  buildUploadedFontFaceCss,
  ensureCustomFontsLoaded,
  hostSystemFonts,
  uploadedFonts,
} from '@/theme/customFonts'

const LOCATIONS_CACHE_PREFIX = 'xmedia.epub.locations:'
const LOCATIONS_INDEX_KEY = 'xmedia.epub.locations.__index'
const MAX_CACHED_BOOKS = 12
const MAX_LOCATIONS_GENERATE_BYTES = 2 * 1024 * 1024
const SWIPE_THRESHOLD_PX = 48

const props = withDefaults(
  defineProps<{
    bookId: string
    initialLocation: ReadingLocation | null
    hudVisible?: boolean
  }>(),
  {
    hudVisible: true,
  },
)

const emit = defineEmits<{
  progress: [
    payload: {
      progress_percent: number
      locator: string
      chapter_index?: number | null
      page_number?: number | null
      scroll_ratio?: number | null
    },
  ]
  status: [payload: Partial<ReaderLiveStatus>]
  'toggle-hud': []
  'reclaim-focus': []
  'open-image': [src: string, alt: string]
}>()

const { t } = useI18n()
const preferencesStore = usePreferencesStore()
const appearance = useReaderAppearance()
const turnGate = useHeldTurnGate(110)

const mountEl = ref<HTMLElement | null>(null)
const loading = ref(true)
const errorMsg = ref('')

let book: Book | null = null
let cachedIllustrations: EpubIllustrationItem[] | null = null
let cachedIllustrationsPromise: Promise<EpubIllustrationItem[]> | null = null
let rendition: Rendition | null = null
let locationsReady = false
let lastKnownCfi = ''
let unmounted = false
let renderSeq = 0
let fetchAbortController: AbortController | null = null
let touchStartX = 0
let touchStartY = 0
let touchSwipeActive = false

interface EpubLocationsWithCache {
  generate(chars?: number): Promise<string[]>
  percentageFromCfi(cfi: string): number
  locationFromCfi?: (cfi: string) => number
  length?: () => number
  load?: (locations: string) => void
  save?: () => string
}

interface EpubSpineSectionLike {
  index?: number
  href?: string
  url?: string
  canonical?: string
}

interface EpubArchiveLike {
  getText?: (url: string) => Promise<string>
  createUrl?: (url: string, options: { base64: boolean }) => Promise<string>
}

interface EpubBookWithSpine extends Book {
  archive?: EpubArchiveLike
  path?: {
    resolve?: (path: string, absolute?: boolean) => string
  }
  spine?: {
    spineItems?: EpubSpineSectionLike[]
    length?: number
  }
}

interface EpubContentViewLike {
  document?: Document | null
}

interface EpubRenditionWithOff extends Rendition {
  off?: (event: string, handler: (...args: unknown[]) => void) => void
  currentLocation?: () => EpubRelocatedLocation | undefined
  getContents?: () => EpubContentViewLike[] | EpubContentViewLike
  hooks?: {
    content?: {
      register?: (cb: (contents: EpubContentViewLike) => void) => void
    }
  }
}

function buildLocationsCacheKey(bookId: string, byteLength: number): string {
  return `${LOCATIONS_CACHE_PREFIX}${bookId}:${byteLength}`
}

function readCachedLocations(key: string): string | null {
  try {
    return localStorage.getItem(key)
  } catch {
    return null
  }
}

function writeCachedLocations(key: string, serialized: string): void {
  try {
    let index: string[] = []
    try {
      const raw = localStorage.getItem(LOCATIONS_INDEX_KEY)
      if (raw) {
        const parsed = JSON.parse(raw)
        if (Array.isArray(parsed)) {
          index = parsed.filter((k): k is string => typeof k === 'string')
        }
      }
    } catch {
      index = []
    }

    const nextIndex = [key, ...index.filter((k) => k !== key)]
    while (nextIndex.length > MAX_CACHED_BOOKS) {
      const evicted = nextIndex.pop()
      if (evicted) {
        try {
          localStorage.removeItem(evicted)
        } catch {
          // ignore
        }
      }
    }

    try {
      localStorage.setItem(key, serialized)
      localStorage.setItem(LOCATIONS_INDEX_KEY, JSON.stringify(nextIndex))
    } catch {
      while (nextIndex.length > 1) {
        const evicted = nextIndex.pop()
        if (evicted) {
          try {
            localStorage.removeItem(evicted)
          } catch {
            // ignore
          }
        }
      }
      try {
        localStorage.setItem(key, serialized)
        localStorage.setItem(LOCATIONS_INDEX_KEY, JSON.stringify(nextIndex))
      } catch {
        // ignore if still too large for localStorage
      }
    }
  } catch {
    // ignore storage errors
  }
}

function syncIframeCustomFonts(doc: Document | null | undefined): void {
  if (!doc || !doc.head) return
  const css = buildUploadedFontFaceCss(uploadedFonts.value)
  let styleEl = doc.head.querySelector<HTMLStyleElement>('style[data-xmedia-custom-fonts]')
  if (!css) {
    styleEl?.remove()
    return
  }
  if (!styleEl) {
    styleEl = doc.createElement('style')
    styleEl.setAttribute('data-xmedia-custom-fonts', 'true')
    doc.head.appendChild(styleEl)
  }
  if (styleEl.textContent !== css) {
    styleEl.textContent = css
  }
}

function syncActiveRenditionCustomFonts(): void {
  const r = rendition as EpubRenditionWithOff | null
  const rawContents = r?.getContents?.()
  if (Array.isArray(rawContents)) {
    for (const item of rawContents) {
      syncIframeCustomFonts(item?.document)
    }
  } else if (rawContents && typeof rawContents === 'object') {
    syncIframeCustomFonts(rawContents.document)
  }
  const iframes = mountEl.value?.querySelectorAll('iframe')
  if (iframes) {
    for (const frame of iframes) {
      try {
        syncIframeCustomFonts(frame.contentDocument)
      } catch {
        // ignore cross-origin or detached iframe errors
      }
    }
  }
}

function applyRenditionTheme(): void {
  if (!rendition) return
  syncActiveRenditionCustomFonts()
  const bg = appearance.resolvedBgColor.value
  const fg = appearance.resolvedTextColor.value
  const linkColor = appearance.resolvedLinkColor.value
  const fontStack = appearance.fontStack.value
  const fontSize = appearance.fontSizePx.value
  const fontWeight = appearance.fontWeight.value
  const lineHeight = appearance.lineHeight.value
  const textAlign = appearance.textAlign.value
  const letterSpacing = appearance.letterSpacingEm.value
  const paragraphIndent = appearance.paragraphIndentEm.value
  const paragraphSpacing = appearance.paragraphSpacingPx.value
  const chapterSpacing = appearance.chapterSpacingPx.value
  const chapterAlign = appearance.chapterAlign.value
  const chapterFontSize = appearance.chapterFontSizePx.value

  rendition.themes.default({
    html: {
      'overflow-x': 'hidden !important',
      'max-width': '100% !important',
    },
    body: {
      background: `${bg} !important`,
      color: `${fg} !important`,
      'font-family': `${fontStack} !important`,
      'font-size': `${fontSize}px !important`,
      'font-weight': `${fontWeight} !important`,
      'line-height': `${lineHeight} !important`,
      'letter-spacing': `${letterSpacing}em !important`,
      'overflow-x': 'hidden !important',
      'max-width': '100% !important',
      margin: '0 !important',
      padding: '0 !important',
    },
    'img, svg, video, table': {
      'max-width': '100% !important',
      height: 'auto !important',
    },
    img: {
      cursor: 'zoom-in',
    },
    p: {
      color: `${fg} !important`,
      'font-family': `${fontStack} !important`,
      'font-size': `${fontSize}px !important`,
      'font-weight': `${fontWeight} !important`,
      'line-height': `${lineHeight} !important`,
      'letter-spacing': `${letterSpacing}em !important`,
      'text-align': `${textAlign} !important`,
      'text-indent': `${paragraphIndent}em !important`,
      'margin-top': '0 !important',
      'margin-bottom': `${paragraphSpacing}px !important`,
    },
    'li, blockquote, dd, dt': {
      color: `${fg} !important`,
      'font-family': `${fontStack} !important`,
      'font-size': `${fontSize}px !important`,
      'font-weight': `${fontWeight} !important`,
      'line-height': `${lineHeight} !important`,
      'letter-spacing': `${letterSpacing}em !important`,
    },
    'div, span, section, article, h3, h4, h5, h6': {
      color: `${fg} !important`,
      'font-family': `${fontStack} !important`,
      'line-height': `${lineHeight} !important`,
      'letter-spacing': `${letterSpacing}em !important`,
    },
    'h1, h2': {
      color: `${fg} !important`,
      'font-family': `${fontStack} !important`,
      'font-size': `${chapterFontSize}px !important`,
      'text-align': `${chapterAlign} !important`,
      'margin-bottom': `${chapterSpacing}px !important`,
      'line-height': '1.35 !important',
    },
    a: {
      color: `${linkColor} !important`,
    },
  })
}

function handleRenditionClick(...args: unknown[]): void {
  const ev = args[0] as MouseEvent | undefined
  if (!ev) return
  const target = ev.target as HTMLElement | null
  if (target?.closest('a, button, input, select, textarea')) return
  const img = target?.closest('img') as HTMLImageElement | null
  if (img && img.src) {
    ev.preventDefault?.()
    ev.stopPropagation?.()
    emit('open-image', img.src, img.alt || '')
    return
  }
  const doc = target?.ownerDocument
  const sel = doc?.getSelection?.()
  if (sel && sel.toString().trim().length > 0) return

  if (preferencesStore.reader.flow !== 'paginated') {
    emit('toggle-hud')
    return
  }

  const width = doc?.defaultView?.innerWidth || window.innerWidth
  if (width <= 0) {
    emit('toggle-hud')
    return
  }
  const ratio = ev.clientX / width
  if (ratio < 0.25) {
    void prevPage()
  } else if (ratio > 0.75) {
    void nextPage()
  } else {
    emit('toggle-hud')
  }
  emit('reclaim-focus')
}

function handleRenditionTouchStart(...args: unknown[]): void {
  const ev = args[0] as TouchEvent | undefined
  if (!ev || (ev.touches && ev.touches.length !== 1)) {
    touchSwipeActive = false
    return
  }
  const touch = ev.changedTouches?.[0] ?? ev.touches?.[0]
  if (!touch) return
  touchStartX = touch.screenX
  touchStartY = touch.screenY
  touchSwipeActive = true
}

function handleRenditionTouchEnd(...args: unknown[]): void {
  if (!touchSwipeActive) return
  touchSwipeActive = false
  if (preferencesStore.reader.flow !== 'paginated') return
  const ev = args[0] as TouchEvent | undefined
  if (!ev || (ev.touches && ev.touches.length > 0)) return
  const target = ev.target as HTMLElement | null
  const sel = target?.ownerDocument?.getSelection?.()?.toString().trim()
  if (sel && sel.length > 0) return
  const touch = ev.changedTouches?.[0]
  if (!touch) return
  const dx = touch.screenX - touchStartX
  const dy = touch.screenY - touchStartY
  if (Math.abs(dx) >= SWIPE_THRESHOLD_PX && Math.abs(dx) > Math.abs(dy) * 1.4) {
    if (dx > 0) {
      void prevPage()
    } else {
      void nextPage()
    }
  }
}

function destroyRendition(): void {
  const r = rendition as EpubRenditionWithOff | null
  if (r && typeof r.off === 'function') {
    r.off('keydown', handleRenditionKeydown)
    r.off('relocated', handleRelocated)
    r.off('click', handleRenditionClick)
    r.off('touchstart', handleRenditionTouchStart)
    r.off('touchend', handleRenditionTouchEnd)
  }
  rendition?.destroy()
  rendition = null
}

async function mountRendition(target?: string): Promise<void> {
  if (!book || !mountEl.value || unmounted) return
  const seq = ++renderSeq
  destroyRendition()

  const isScrolled = preferencesStore.reader.flow === 'scrolled'
  const localRendition = book.renderTo(mountEl.value, {
    width: '100%',
    height: '100%',
    manager: isScrolled ? 'continuous' : 'default',
    flow: isScrolled ? 'scrolled' : 'paginated',
    spread: 'none',
    allowScriptedContent: false,
  })
  rendition = localRendition

  ;(localRendition as EpubRenditionWithOff).hooks?.content?.register?.((contents) => {
    syncIframeCustomFonts(contents?.document)
  })
  localRendition.on('keydown', handleRenditionKeydown)
  localRendition.on('click', handleRenditionClick)
  localRendition.on('touchstart', handleRenditionTouchStart)
  localRendition.on('touchend', handleRenditionTouchEnd)
  applyRenditionTheme()

  await localRendition.display(target || undefined)
  if (unmounted || seq !== renderSeq) {
    if (rendition === localRendition) {
      destroyRendition()
    } else {
      const r = localRendition as EpubRenditionWithOff
      if (typeof r.off === 'function') {
        r.off('keydown', handleRenditionKeydown)
        r.off('click', handleRenditionClick)
        r.off('touchstart', handleRenditionTouchStart)
        r.off('touchend', handleRenditionTouchEnd)
      }
      localRendition.destroy()
    }
    return
  }

  localRendition.on('relocated', handleRelocated)
  emit('reclaim-focus')
}

async function navigateTo(hrefOrCfi: string): Promise<void> {
  if (!rendition) return
  const clean = hrefOrCfi.replace(/^OEBPS\//i, '')
  try {
    await rendition.display(hrefOrCfi)
  } catch {
    await rendition.display(clean)
  }
}

async function prevPage(): Promise<void> {
  await rendition?.prev()
}

async function nextPage(): Promise<void> {
  await rendition?.next()
}

function isDocumentRtl(): boolean {
  const pkgDir = (
    book as { packaging?: { metadata?: { direction?: string } } } | null
  )?.packaging?.metadata?.direction
  return pkgDir === 'rtl'
}

function handleKeydown(ev: KeyboardEvent): void {
  if (ev.metaKey || ev.ctrlKey || ev.altKey) return
  if (isEditableInputElement(ev.target)) return
  if (hasActiveOverlayFocus()) return
  if (preferencesStore.reader.flow !== 'paginated') return

  const dir = resolveDirectionalTurn(ev, isDocumentRtl())
  if (!dir) return
  ev.preventDefault()
  turnGate.runTurn(ev, () => (dir === 'prev' ? prevPage() : nextPage()))
}

const FORWARDED_IFRAME_KEYS = new Set(['Escape', 'b', 'B', 't', 'T', 'g', 'G'])

function handleRenditionKeydown(...args: unknown[]): void {
  const raw = args[0]
  if (!raw || typeof raw !== 'object' || !('key' in raw)) return
  const ev = raw as KeyboardEvent
  if (ev.metaKey || ev.ctrlKey || ev.altKey) return
  if (isEditableInputElement(ev.target)) return

  if (FORWARDED_IFRAME_KEYS.has(ev.key) && typeof window !== 'undefined') {
    ev.preventDefault()
    emit('reclaim-focus')
    window.dispatchEvent(
      new KeyboardEvent('keydown', {
        key: ev.key,
        code: ev.code,
        shiftKey: ev.shiftKey,
        bubbles: true,
        cancelable: true,
      }),
    )
    return
  }

  handleKeydown(ev)
}

interface EpubRelocatedLocation {
  start?: {
    cfi?: string
    href?: string
    index?: number
    percentage?: number
    displayed?: {
      page?: number
      total?: number
    }
  }
}

function getSpineLength(): number {
  const spine = (book as EpubBookWithSpine | null)?.spine
  if (!spine) return 0
  if (Array.isArray(spine.spineItems) && spine.spineItems.length > 0) {
    return spine.spineItems.length
  }
  return typeof spine.length === 'number' && spine.length > 0 ? spine.length : 0
}

function estimateSpineProgress(loc: EpubRelocatedLocation): number {
  const spineLength = getSpineLength()
  if (spineLength <= 0) return 0
  const rawIdx = loc.start?.index
  const chapterIdx =
    typeof rawIdx === 'number' && Number.isFinite(rawIdx)
      ? Math.min(spineLength - 1, Math.max(0, rawIdx))
      : 0
  const displayed = loc.start?.displayed
  const page =
    displayed && typeof displayed.page === 'number' && displayed.page >= 1 ? displayed.page : 1
  const total =
    displayed && typeof displayed.total === 'number' && displayed.total >= 1 ? displayed.total : 1
  const chapterFraction = Math.min(1, Math.max(0, page / total))
  const raw = ((chapterIdx + chapterFraction) / spineLength) * 100
  if (!Number.isFinite(raw) || raw <= 0) return 0
  return Math.min(100, Math.max(0.01, Number(raw.toFixed(2))))
}

function emitLocationProgress(loc: EpubRelocatedLocation | undefined): void {
  const cfi = loc?.start?.cfi
  if (!cfi) return
  lastKnownCfi = cfi
  const chapterIndex =
    typeof loc?.start?.index === 'number' && Number.isFinite(loc.start.index)
      ? loc.start.index
      : null

  let pct = 0
  if (locationsReady && book) {
    const fromCfi = book.locations.percentageFromCfi(cfi) * 100
    if (Number.isFinite(fromCfi) && fromCfi > 0) {
      pct = fromCfi
    }
  }
  if (pct <= 0) {
    const rawPct = (loc?.start?.percentage ?? 0) * 100
    if (Number.isFinite(rawPct) && rawPct > 0) {
      pct = rawPct
    }
  }
  if (pct <= 0) {
    pct = estimateSpineProgress(loc ?? {})
  }
  if (!Number.isFinite(pct) || pct < 0) pct = 0
  if (pct > 0 && pct < 0.01) pct = 0.01

  const normPct = Math.min(100, Math.max(0, Number(pct.toFixed(2))))
  const displayed = loc?.start?.displayed
  const chPage =
    displayed && typeof displayed.page === 'number' && displayed.page >= 1 ? displayed.page : 1
  const chTotal =
    displayed && typeof displayed.total === 'number' && displayed.total >= 1 ? displayed.total : 1
  const chPct = chTotal > 1 ? Math.round(((chPage - 1) / (chTotal - 1)) * 100) : 100
  const spineLen = getSpineLength()

  let bookPage: number | null = null
  let bookTotalPages: number | null = null
  if (locationsReady && book) {
    const locs = book.locations as unknown as EpubLocationsWithCache
    const totalLocs = typeof locs.length === 'function' ? locs.length() : 0
    const curLoc = typeof locs.locationFromCfi === 'function' ? locs.locationFromCfi(cfi) : -1
    if (totalLocs > 0 && curLoc >= 0) {
      bookTotalPages = totalLocs
      bookPage = Math.min(totalLocs, curLoc + 1)
    }
  }
  if (bookTotalPages === null && spineLen > 0) {
    bookTotalPages = Math.max(chTotal, spineLen * chTotal)
    bookPage = Math.min(bookTotalPages, Math.max(1, (chapterIndex ?? 0) * chTotal + chPage))
  }

  let matchedChapterTitle: string | null = null
  let matchedVolumeTitle: string | null = null
  const navToc = (book as unknown as { navigation?: { toc?: Array<{ label?: string; href?: string; subitems?: Array<{ label?: string; href?: string }> }> } } | null)?.navigation?.toc
  const rawHref = (loc?.start?.href ?? '').split('#')[0] ?? ''
  if (rawHref && Array.isArray(navToc)) {
    for (const entry of navToc) {
      const eHref = (entry.href ?? '').split('#')[0] ?? ''
      if (eHref && (rawHref.endsWith(eHref) || eHref.endsWith(rawHref))) {
        matchedChapterTitle = entry.label?.trim() || null
        break
      }
      if (Array.isArray(entry.subitems)) {
        const sub = entry.subitems.find((s) => {
          const sh = (s.href ?? '').split('#')[0] ?? ''
          return Boolean(sh && (rawHref.endsWith(sh) || sh.endsWith(rawHref)))
        })
        if (sub) {
          matchedVolumeTitle = entry.label?.trim() || null
          matchedChapterTitle = sub.label?.trim() || null
          break
        }
      }
    }
  }

  emit('status', {
    ...(matchedChapterTitle ? { chapterTitle: matchedChapterTitle } : {}),
    ...(matchedVolumeTitle ? { volumeTitle: matchedVolumeTitle } : {}),
    chapterIndex,
    totalChapters: spineLen > 0 ? spineLen : null,
    chapterPage: chPage,
    chapterTotalPages: chTotal,
    chapterPercent: chPct,
    bookPage,
    bookTotalPages,
    bookPercent: normPct,
  })

  emit('progress', {
    progress_percent: normPct,
    locator: cfi,
    chapter_index: chapterIndex,
  })
}

function handleRelocated(...args: unknown[]): void {
  if (unmounted) return
  emitLocationProgress(args[0] as EpubRelocatedLocation | undefined)
}

async function loadEpub(): Promise<void> {
  fetchAbortController?.abort()
  const controller = new AbortController()
  fetchAbortController = controller
  loading.value = true
  errorMsg.value = ''
  cachedIllustrations = null
  cachedIllustrationsPromise = null
  try {
    const resp = await fetch(api.fileUrl(props.bookId), {
      credentials: 'include',
      headers: getActiveAuthHeader(),
      signal: controller.signal,
    })
    if (unmounted || controller.signal.aborted) return
    if (!resp.ok) {
      throw new Error(`HTTP ${resp.status}`)
    }
    const buffer = await resp.arrayBuffer()
    if (unmounted || !mountEl.value) return

    const localBook = ePub(buffer)
    await localBook.ready
    if (unmounted || !mountEl.value) {
      localBook.destroy()
      return
    }
    book = localBook

    const cacheKey = buildLocationsCacheKey(props.bookId, buffer.byteLength)
    const cachedLocations = readCachedLocations(cacheKey)
    const locationsApi = localBook.locations as unknown as EpubLocationsWithCache
    if (cachedLocations && typeof locationsApi.load === 'function') {
      try {
        locationsApi.load(cachedLocations)
        locationsReady = true
      } catch {
        locationsReady = false
      }
    }

    const startTarget = props.initialLocation?.locator || undefined
    await mountRendition(startTarget)
    if (unmounted) {
      destroyRendition()
      localBook.destroy()
      if (book === localBook) book = null
      return
    }
    loading.value = false

    // Self-heal saved progress records that have a locator but 0% progress (e.g. large EPUBs)
    if (startTarget && !(props.initialLocation && props.initialLocation.progress_percent > 0)) {
      const current = (rendition as EpubRenditionWithOff | null)?.currentLocation?.()
      if (current?.start?.cfi) {
        emitLocationProgress(current)
      }
    }

    // Skip full-book locations.generate on huge EPUBs (> 2 MiB) to avoid freezing UI / overflowing localStorage;
    // spine-based progress estimation already reports smooth instant progress.
    if (!locationsReady && buffer.byteLength <= MAX_LOCATIONS_GENERATE_BYTES) {
      const currentBook = localBook
      const currentLocations = currentBook.locations as unknown as EpubLocationsWithCache
      void currentBook.locations
        .generate(1200)
        .then(() => {
          if (unmounted || book !== currentBook) return
          locationsReady = true
          try {
            const serialized =
              typeof currentLocations.save === 'function' ? currentLocations.save() : ''
            if (serialized) {
              writeCachedLocations(cacheKey, serialized)
            }
          } catch {
            // ignore
          }
          if (lastKnownCfi) {
            const pct = currentBook.locations.percentageFromCfi(lastKnownCfi) * 100
            if (Number.isFinite(pct) && pct > 0) {
              const current = (rendition as EpubRenditionWithOff | null)?.currentLocation?.()
              const chapterIndex =
                typeof current?.start?.index === 'number' && Number.isFinite(current.start.index)
                  ? current.start.index
                  : null
              emit('progress', {
                progress_percent: Math.min(100, Math.max(0.01, Number(pct.toFixed(2)))),
                locator: lastKnownCfi,
                chapter_index: chapterIndex,
              })
            }
          }
        })
        .catch(() => {})
    }
  } catch (err) {
    destroyRendition()
    book?.destroy()
    book = null
    if (
      unmounted ||
      controller.signal.aborted ||
      (err instanceof Error && err.name === 'AbortError')
    ) {
      return
    }
    errorMsg.value = err instanceof Error ? err.message : String(err)
    loading.value = false
  }
}

function normalizeEpubHref(href: string): string {
  return href
    .split('#')[0]!
    .replace(/^\/+/, '')
    .replace(/^OEBPS\//i, '')
    .trim()
}

function buildTocTitleLookup(items: TocItem[]): Map<string, string> {
  const map = new Map<string, string>()
  for (const item of items) {
    const clean = normalizeEpubHref(item.href || '')
    if (clean && item.title?.trim() && !map.has(clean)) {
      map.set(clean, item.title.trim())
    }
  }
  return map
}

async function readArchiveText(
  activeBook: EpubBookWithSpine,
  candidates: string[],
): Promise<string | null> {
  if (!activeBook.archive?.getText) return null
  for (const candidate of candidates) {
    if (!candidate) continue
    try {
      const text = await activeBook.archive.getText(candidate)
      if (typeof text === 'string' && text.length > 0) return text
    } catch {
      // try next path representation
    }
  }
  return null
}

async function createArchiveImageUrl(
  activeBook: EpubBookWithSpine,
  archivePath: string,
): Promise<string | null> {
  if (!activeBook.archive?.createUrl) return null
  const normalized = archivePath.startsWith('/') ? archivePath : `/${archivePath}`
  const candidates = [normalized, normalized.slice(1)]
  for (const candidate of candidates) {
    try {
      const url = await activeBook.archive.createUrl(candidate, { base64: false })
      if (url) return url
    } catch {
      // try alternate archive path form
    }
  }
  return null
}

async function listIllustrations(tocItems: TocItem[] = []): Promise<EpubIllustrationItem[]> {
  if (cachedIllustrations) return cachedIllustrations
  if (cachedIllustrationsPromise) return cachedIllustrationsPromise
  const activeBook = book as EpubBookWithSpine | null
  if (!activeBook?.archive) return []

  cachedIllustrationsPromise = (async () => {
    const spineItems = activeBook.spine?.spineItems ?? []
    const titleLookup = buildTocTitleLookup(tocItems)
    const results: EpubIllustrationItem[] = []
    const seenInChapter = new Set<string>()
    const parser = typeof DOMParser !== 'undefined' ? new DOMParser() : null
    if (!parser) return results

    for (let i = 0; i < spineItems.length; i += 1) {
      if (unmounted || book !== activeBook) break
      const sec = spineItems[i]
      if (!sec?.href) continue
      const chapterIndex = typeof sec.index === 'number' ? sec.index : i
      const resolvedUrl =
        sec.url || sec.canonical || activeBook.path?.resolve?.(sec.href, true) || `/${sec.href}`
      const cleanHref = normalizeEpubHref(sec.href)
      const chapterTitle =
        titleLookup.get(cleanHref) ||
        titleLookup.get(normalizeEpubHref(resolvedUrl)) ||
        t('reader.chapterTitleFallback', { index: chapterIndex + 1 })

      const xhtml = await readArchiveText(activeBook, [
        resolvedUrl,
        resolvedUrl.replace(/^\/+/, ''),
        `/${sec.href.replace(/^\/+/, '')}`,
        sec.href,
      ])
      if (!xhtml) continue

      let doc = parser.parseFromString(xhtml, 'application/xhtml+xml')
      if (doc.querySelector('parsererror')) {
        doc = parser.parseFromString(xhtml, 'text/html')
      }

      const basePath = resolvedUrl.startsWith('/') ? resolvedUrl : `/${resolvedUrl}`
      const nodes = Array.from(doc.querySelectorAll('img, image'))
      for (const node of nodes) {
        const rawSrc =
          node.getAttribute('src') ||
          node.getAttribute('href') ||
          node.getAttribute('xlink:href') ||
          ''
        const trimmed = rawSrc.trim()
        if (!trimmed || trimmed.startsWith('data:') || /^https?:/i.test(trimmed)) continue

        const widthAttr = Number.parseInt(node.getAttribute('width') || '', 10)
        const heightAttr = Number.parseInt(node.getAttribute('height') || '', 10)
        if (
          (Number.isFinite(widthAttr) && widthAttr > 0 && widthAttr < 48) ||
          (Number.isFinite(heightAttr) && heightAttr > 0 && heightAttr < 48)
        ) {
          continue
        }

        let resolvedImgPath = ''
        try {
          resolvedImgPath = decodeURIComponent(
            new URL(trimmed, `https://epub.local${basePath}`).pathname,
          )
        } catch {
          continue
        }
        const dedupeKey = `${chapterIndex}:${resolvedImgPath}`
        if (seenInChapter.has(dedupeKey)) continue
        seenInChapter.add(dedupeKey)

        const blobUrl = await createArchiveImageUrl(activeBook, resolvedImgPath)
        if (!blobUrl) continue

        const alt = (node.getAttribute('alt') || node.getAttribute('aria-label') || '').trim()
        results.push({
          id: `${chapterIndex}:${results.length}:${resolvedImgPath}`,
          src: blobUrl,
          alt,
          chapterIndex,
          chapterTitle,
          sectionHref: sec.href,
        })
      }
    }

    if (!unmounted && book === activeBook) {
      cachedIllustrations = results
    }
    return results
  })().finally(() => {
    cachedIllustrationsPromise = null
  })

  return cachedIllustrationsPromise
}

function getSpeakableParagraphs(): string[] {
  const r = rendition as EpubRenditionWithOff | null
  if (!r || typeof r.getContents !== 'function') return []
  const raw = r.getContents()
  const list = Array.isArray(raw) ? raw : raw ? [raw] : []
  const paragraphs: string[] = []
  for (const view of list) {
    const body = view?.document?.body
    if (!body) continue
    const blocks = body.querySelectorAll('h1, h2, h3, h4, p, li, blockquote')
    if (blocks.length > 0) {
      for (const el of Array.from(blocks)) {
        const text = (el.textContent || '').replace(/\s+/g, ' ').trim()
        if (text) paragraphs.push(text)
      }
    } else {
      const text = (body.innerText || body.textContent || '').trim()
      if (text) {
        for (const line of text.split(/\r?\n+/)) {
          const clean = line.trim()
          if (clean) paragraphs.push(clean)
        }
      }
    }
  }
  return paragraphs
}

async function goNextChapter(): Promise<boolean> {
  if (!rendition) return false
  const prevCfi = lastKnownCfi
  await nextPage()
  return Boolean(lastKnownCfi && lastKnownCfi !== prevCfi)
}

defineExpose({
  navigateTo,
  prevPage,
  nextPage,
  listIllustrations,
  getSpeakableParagraphs,
  goNextChapter,
})

onMounted(() => {
  unmounted = false
  window.addEventListener('keydown', handleKeydown)
  void ensureCustomFontsLoaded()
  void loadEpub()
})

watch(
  () => [
    appearance.resolvedBgColor.value,
    appearance.resolvedTextColor.value,
    appearance.resolvedLinkColor.value,
    appearance.fontStack.value,
    appearance.fontSizePx.value,
    appearance.fontWeight.value,
    appearance.lineHeight.value,
    appearance.textAlign.value,
    appearance.letterSpacingEm.value,
    appearance.paragraphIndentEm.value,
    appearance.paragraphSpacingPx.value,
    appearance.chapterSpacingPx.value,
    appearance.chapterAlign.value,
    appearance.chapterFontSizePx.value,
    uploadedFonts.value,
    hostSystemFonts.value,
  ],
  () => {
    applyRenditionTheme()
  },
)

watch(
  () => [
    appearance.marginTopPx.value,
    appearance.marginBottomPx.value,
    appearance.marginLeftPx.value,
    appearance.marginRightPx.value,
    appearance.hasTopToolbar.value,
    appearance.hasBottomToolbar.value,
    preferencesStore.reader.toolbar.font_size,
  ],
  () => {
    if (!rendition || !mountEl.value) return
    requestAnimationFrame(() => {
      if (!rendition || !mountEl.value) return
      const rect = mountEl.value.getBoundingClientRect()
      if (rect.width > 0 && rect.height > 0 && typeof rendition.resize === 'function') {
        rendition.resize(rect.width, rect.height)
      }
    })
  },
)

watch(
  () => preferencesStore.reader.flow,
  () => {
    if (!book || !mountEl.value || loading.value) return
    const resumeTarget = lastKnownCfi || props.initialLocation?.locator || undefined
    void mountRendition(resumeTarget).catch(() => {})
  },
)

onBeforeUnmount(() => {
  unmounted = true
  renderSeq += 1
  fetchAbortController?.abort()
  fetchAbortController = null
  window.removeEventListener('keydown', handleKeydown)
  destroyRendition()
  book?.destroy()
  book = null
})
</script>

<template>
  <div
    class="relative flex h-full w-full items-center justify-center overflow-hidden transition-colors duration-150 ease-standard"
    :style="appearance.viewportFrameStyle.value"
  >
    <div
      v-if="loading"
      class="flex flex-col items-center justify-center gap-3 text-on-surface-variant"
    >
      <MdCircularProgress indeterminate :size="32" :stroke-width="3" />
      <span class="text-body-small">{{ t('reader.loadingBook') }}</span>
    </div>

    <MediaErrorState
      v-else-if="errorMsg"
      :title="t('reader.loadFailedTitle')"
      :message="errorMsg"
      :retry-label="t('reader.retry')"
      class="max-w-md"
      @retry="loadEpub"
    />

    <div ref="mountEl" class="h-full w-full max-w-5xl" />

    <!-- Subtle Desktop Edge Page-Turn Controls (hidden on mobile & when HUD is idle) -->
    <template v-if="preferencesStore.reader.flow === 'paginated' && !loading && !errorMsg">
      <div
        :aria-hidden="!hudVisible"
        :inert="!hudVisible"
        class="pointer-events-none fixed inset-y-0 left-3 hidden items-center transition-opacity duration-200 ease-standard sm:flex"
        :class="hudVisible ? 'opacity-100' : 'opacity-0'"
      >
        <MdIconButton
          variant="tonal"
          :icon="LuChevronLeft"
          :aria-label="t('reader.prevPage')"
          :tooltip="t('reader.prevPage')"
          class="shadow-elevation-1"
          :class="hudVisible ? 'pointer-events-auto' : 'pointer-events-none'"
          @click.stop="prevPage"
        />
      </div>

      <div
        :aria-hidden="!hudVisible"
        :inert="!hudVisible"
        class="pointer-events-none fixed inset-y-0 right-3 hidden items-center transition-opacity duration-200 ease-standard sm:flex"
        :class="hudVisible ? 'opacity-100' : 'opacity-0'"
      >
        <MdIconButton
          variant="tonal"
          :icon="LuChevronRight"
          :aria-label="t('reader.nextPage')"
          :tooltip="t('reader.nextPage')"
          class="shadow-elevation-1"
          :class="hudVisible ? 'pointer-events-auto' : 'pointer-events-none'"
          @click.stop="nextPage"
        />
      </div>
    </template>
  </div>
</template>

<style scoped>
:deep(.epub-container) {
  overflow-x: hidden !important;
}
</style>
