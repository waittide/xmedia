<script setup lang="ts">
import { computed, defineAsyncComponent, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import {
  LuBookmark,
  LuChevronLeft,
  LuChevronRight,
  LuImage,
  LuList,
  LuMaximize2,
  LuMoveHorizontal,
  LuRepeat,
  LuSlidersHorizontal,
  LuVolume2,
  LuVolumeX,
  LuZoomIn,
  LuZoomOut,
} from 'vue-icons-plus/lu'
import {
  ImmersiveMediaTemplate,
  MediaErrorState,
  type ImmersiveTapMode,
} from '@/components/domain'
import {
  ImageLightbox,
  MdButton,
  MdCircularProgress,
  MdIconButton,
  MdSegmentedButton,
  MdTextField,
  type SegmentedOption,
} from '@/components/ui'
import { navigateBackOrFallback } from '@/composables/useBrowseSessionCache'
import {
  hasActiveOverlayFocus,
  isEditableInputElement,
  useHeldTurnGate,
} from '@/composables/usePageFocusOwnership'
import { api } from '@/domains/book/api'
import BookSourceSwitchDialog from '@/domains/book/components/BookSourceSwitchDialog.vue'
import BookBookmarksSheet from '@/domains/book/components/reader/BookBookmarksSheet.vue'
import BookIllustrationsSheet from '@/domains/book/components/reader/BookIllustrationsSheet.vue'
import BookTocDrawer from '@/domains/book/components/reader/BookTocDrawer.vue'
import BookTtsBar from '@/domains/book/components/reader/BookTtsBar.vue'
import BookTypographySheet from '@/domains/book/components/reader/BookTypographySheet.vue'
import ReaderStatusToolbar from '@/domains/book/components/reader/ReaderStatusToolbar.vue'
import { useBookTts } from '@/domains/book/composables/useBookTts'
import { useReaderAppearance } from '@/domains/book/composables/useReaderAppearance'
import { useBookI18n as useI18n } from '@/domains/book/i18n'
import { onlineBookApi, type AggregatedSearchItemDto } from '@/domains/book/onlineApi'
import type { ReaderLiveStatus } from '@/domains/book/readerSchemes'
import type { EpubIllustrationItem } from '@/domains/book/readers/EpubReader.vue'
import type { PdfFitMode, PdfReaderState } from '@/domains/book/readers/PdfReader.vue'
import {
  isTextChapterBookFormat,
  type Bookmark,
  type BookSummaryDto,
  type ReadingLocation,
  type TocItem,
} from '@/domains/book/types'
import { formatProgressPercentValue } from '@/domains/book/utils/bookVm'
import { sendKeepalivePutJson } from '@/domains/shared/keepalive'
import { itemRoute, libraryRoute } from '@/sources'
import { useAuthStore } from '@/stores/auth'
import { useSnackbarStore } from '@/stores/snackbar'
import { usePreferencesStore } from '@/stores/preferences'

const EpubReader = defineAsyncComponent(() => import('@/domains/book/readers/EpubReader.vue'))
const TxtReader = defineAsyncComponent(() => import('@/domains/book/readers/TxtReader.vue'))
const PdfReader = defineAsyncComponent(() => import('@/domains/book/readers/PdfReader.vue'))
const TrackedOnlineReader = defineAsyncComponent(
  () => import('@/domains/book/readers/TrackedOnlineReader.vue'),
)

interface BasicReaderHandle {
  navigateTo: (target: string, scrollRatio?: number) => Promise<void>
  getSpeakableParagraphs?: () => string[]
  goNextChapter?: () => Promise<boolean>
}

interface PagedReaderHandle extends BasicReaderHandle {
  prevPage: () => Promise<void>
  nextPage: () => Promise<void>
}

interface EpubReaderHandle extends PagedReaderHandle {
  listIllustrations: (tocItems: TocItem[]) => Promise<EpubIllustrationItem[]>
}

interface PdfReaderHandle extends PagedReaderHandle {
  goToPage: (page: number) => Promise<void>
  zoomIn: () => Promise<void>
  zoomOut: () => Promise<void>
  applyFitMode: (mode: 'width' | 'page') => Promise<void>
}

interface TrackedReaderHandle extends BasicReaderHandle {
  reload: () => Promise<void>
}

type ReaderSheet = 'toc' | 'bookmarks' | 'illustrations' | 'typography' | null

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const authStore = useAuthStore()
const preferencesStore = usePreferencesStore()
const snackbarStore = useSnackbarStore()
const readerAppearance = useReaderAppearance()
const pdfTurnGate = useHeldTurnGate(100)

const bookId = computed(() => String(route.params.id ?? ''))
const book = ref<BookSummaryDto | null>(null)
const toc = ref<TocItem[]>([])
const bookmarks = ref<Bookmark[]>([])
const illustrations = ref<EpubIllustrationItem[]>([])
const illustrationsLoading = ref(false)
const highestUnlockedChapterIndex = ref(0)
const initialLocation = ref<ReadingLocation | null>(null)
const currentLocation = ref<ReadingLocation | null>(null)
const childStatus = ref<Partial<ReaderLiveStatus>>({})
const loading = ref(true)
const loadError = ref<string | null>(null)

const hudVisible = ref(true)
const activeSheet = ref<ReaderSheet>(null)
const switchSourceOpen = ref(false)
const switchingSourceKey = ref<string | null>(null)
const lightboxSrc = ref<string | null>(null)
const lightboxAlt = ref('')

const tts = useBookTts()

function openLightbox(src: string, alt = ''): void {
  lightboxSrc.value = src
  lightboxAlt.value = alt
}

function closeLightbox(): void {
  lightboxSrc.value = null
  lightboxAlt.value = ''
}

function activeSpeakableHandle(): BasicReaderHandle | null {
  if (!book.value || isPdf.value) return null
  if (book.value.online_tracking) return trackedRef.value
  if (book.value.format === 'epub') return epubRef.value
  return txtRef.value
}

async function waitForNextSpeakableParagraphs(
  handle: BasicReaderHandle,
): Promise<string[] | null> {
  for (let attempt = 0; attempt < 16; attempt += 1) {
    if (disposed || !tts.isActive.value) return null
    await nextTick()
    const nextParagraphs = handle.getSpeakableParagraphs?.() ?? []
    if (nextParagraphs.length > 0) return nextParagraphs
    await new Promise((resolve) => setTimeout(resolve, 50))
  }
  return null
}

function startTtsFromActiveReader(): boolean {
  const handle = activeSpeakableHandle()
  const paragraphs = handle?.getSpeakableParagraphs?.() ?? []
  if (paragraphs.length === 0) {
    snackbarStore.show(t('reader.ttsNoContent'))
    return false
  }
  return tts.start({
    paragraphs,
    onQueueComplete: async () => {
      if (disposed || !tts.isActive.value || !handle) return null
      const moved = await handle.goNextChapter?.()
      if (!moved || disposed || !tts.isActive.value) return null
      return waitForNextSpeakableParagraphs(handle)
    },
  })
}

function toggleTts(): void {
  if (tts.isActive.value) {
    tts.stop()
    return
  }
  startTtsFromActiveReader()
}

const pdfState = ref<PdfReaderState>({
  currentPage: 1,
  totalPages: 1,
  scale: 1,
  fitMode: 'width',
})
const pdfPageInput = ref('1')

const immersiveRef = ref<InstanceType<typeof ImmersiveMediaTemplate> | null>(null)
const epubRef = ref<EpubReaderHandle | null>(null)
const txtRef = ref<BasicReaderHandle | null>(null)
const pdfRef = ref<PdfReaderHandle | null>(null)
const trackedRef = ref<TrackedReaderHandle | null>(null)

const isPdf = computed(() => Boolean(book.value && !book.value.online_tracking && book.value.format === 'pdf'))
const isLocalEpub = computed(() =>
  Boolean(book.value && !book.value.online_tracking && book.value.format === 'epub'),
)
const isPaginatedEpub = computed(
  () => isLocalEpub.value && preferencesStore.reader.flow === 'paginated',
)

const ambientProgressWidth = computed(() => {
  const raw = currentLocation.value?.progress_percent ?? 0
  if (!Number.isFinite(raw) || raw <= 0) return '0%'
  return `${Math.min(100, Math.max(0.5, raw))}%`
})

const centerTapMode = computed<ImmersiveTapMode>(() =>
  isPdf.value || isPaginatedEpub.value ? 'center-zone' : 'full-stage',
)

const progressSubtitle = computed(() => {
  if (!currentLocation.value) return ''
  const pctText = `${formatProgressPercentValue(currentLocation.value.progress_percent)}%`
  if (isPdf.value && pdfState.value.totalPages > 0) {
    return `${pdfState.value.currentPage} / ${pdfState.value.totalPages} · ${pctText}`
  }
  return pctText
})

const liveReaderStatus = computed<ReaderLiveStatus>(() => {
  const b = book.value
  const cs = childStatus.value
  const loc = currentLocation.value
  let fallbackChapterTitle: string | null = null
  let fallbackVolumeTitle: string | null = null
  if (toc.value.length > 0 && loc) {
    const chIdx = cs.chapterIndex ?? loc.chapter_index
    const matchedIdx = toc.value.findIndex(
      (item) => item.href === loc.locator || (typeof chIdx === 'number' && item.index === chIdx),
    )
    if (matchedIdx >= 0) {
      const matched = toc.value[matchedIdx]!
      fallbackChapterTitle = matched.title
      if (matched.level > 0) {
        for (let i = matchedIdx - 1; i >= 0; i -= 1) {
          if (toc.value[i]!.level === 0) {
            fallbackVolumeTitle = toc.value[i]!.title
            break
          }
        }
      }
    }
  }

  return {
    bookTitle: b?.metadata.title || '',
    volumeTitle: cs.volumeTitle ?? fallbackVolumeTitle,
    chapterTitle: cs.chapterTitle ?? fallbackChapterTitle,
    chapterIndex: cs.chapterIndex ?? loc?.chapter_index ?? null,
    totalChapters:
      cs.totalChapters ??
      b?.online_tracking?.total_chapters ??
      b?.metadata.chapter_count ??
      (toc.value.length > 0 ? toc.value.length : null),
    chapterPage: cs.chapterPage ?? null,
    chapterTotalPages: cs.chapterTotalPages ?? null,
    chapterPercent: cs.chapterPercent ?? null,
    bookPage: cs.bookPage ?? loc?.page_number ?? null,
    bookTotalPages: cs.bookTotalPages ?? b?.metadata.page_count ?? null,
    bookPercent: cs.bookPercent ?? loc?.progress_percent ?? null,
  }
})

function handleChildStatusUpdate(patch: Partial<ReaderLiveStatus>): void {
  childStatus.value = { ...childStatus.value, ...patch }
}

const sheetTitle = computed(() => {
  if (activeSheet.value === 'toc') return `${t('reader.toc')} (${toc.value.length})`
  if (activeSheet.value === 'bookmarks') return `${t('reader.bookmarks')} (${bookmarks.value.length})`
  if (activeSheet.value === 'illustrations') {
    return illustrations.value.length > 0
      ? `${t('reader.illustrations')} (${illustrations.value.length})`
      : t('reader.illustrations')
  }
  if (activeSheet.value === 'typography') return t('reader.typography')
  return ''
})

const sheetSubtitle = computed(() => {
  if (activeSheet.value === 'typography') return t('reader.typographySubtitle')
  if (activeSheet.value === 'illustrations') return t('reader.illustrationsSubtitle')
  return ''
})

const pdfFitOptions = computed<SegmentedOption<'width' | 'page'>[]>(() => [
  { value: 'width', label: t('reader.fitWidth'), icon: LuMoveHorizontal },
  { value: 'page', label: t('reader.fitPage'), icon: LuMaximize2 },
])

interface PendingProgressPayload {
  progress_percent: number
  locator: string
  chapter_index?: number | null
  page_number?: number | null
  scroll_ratio?: number | null
}

let saveTimer: ReturnType<typeof setTimeout> | null = null
let pendingProgress: { bookId: string; payload: PendingProgressPayload } | null = null
let disposed = false
let loadSeq = 0
let lastSaveErrorToastAt = 0

function reportProgressSaveError(err: unknown): void {
  const now = Date.now()
  if (now - lastSaveErrorToastAt < 8000) return
  lastSaveErrorToastAt = now
  snackbarStore.show({
    message: err instanceof Error ? err.message : String(err),
    tone: 'error',
  })
}

function parseFiniteQueryNumber(raw: unknown): number | null {
  if (typeof raw !== 'string' || !raw.trim()) return null
  const num = Number(raw)
  return Number.isFinite(num) ? num : null
}

async function flushPendingProgress(useKeepalive = false): Promise<void> {
  if (saveTimer) {
    clearTimeout(saveTimer)
    saveTimer = null
  }
  if (!pendingProgress) return
  const { bookId: targetBookId, payload } = pendingProgress
  pendingProgress = null
  if (!targetBookId) return
  if (useKeepalive) {
    sendKeepalivePutJson(`/api/v1/book/books/${encodeURIComponent(targetBookId)}/progress`, payload)
    return
  }
  await api.saveProgress(targetBookId, payload).catch((err) => {
    reportProgressSaveError(err)
  })
}

function handlePageHide(): void {
  void flushPendingProgress(true)
}

async function loadBook(id: string): Promise<void> {
  const seq = ++loadSeq
  loading.value = true
  loadError.value = null
  book.value = null
  toc.value = []
  bookmarks.value = []
  illustrations.value = []
  illustrationsLoading.value = false
  highestUnlockedChapterIndex.value = 0
  initialLocation.value = null
  currentLocation.value = null
  childStatus.value = {}
  activeSheet.value = null

  if (!id) {
    loadError.value = t('detail.notFound')
    loading.value = false
    return
  }

  try {
    const [b, progress, bms] = await Promise.all([
      api.getBook(id),
      api.getProgress(id),
      api.listBookmarks(id),
    ])
    if (disposed || seq !== loadSeq) return

    book.value = b
    bookmarks.value = bms
    if (!b.online_tracking) {
      const loadedToc = await api.getToc(id).catch(() => [])
      if (disposed || seq !== loadSeq) return
      toc.value = loadedToc
    }

    const queryLocator = typeof route.query.locator === 'string' ? route.query.locator : null
    if (queryLocator) {
      initialLocation.value = {
        progress_percent: progress?.location.progress_percent ?? 0,
        locator: queryLocator,
        chapter_index: parseFiniteQueryNumber(route.query.chapter),
        page_number: parseFiniteQueryNumber(route.query.page),
        scroll_ratio: parseFiniteQueryNumber(route.query.ratio),
      }
    } else {
      initialLocation.value = progress?.location ?? b.progress ?? null
    }
    currentLocation.value = initialLocation.value
    const initChapter = initialLocation.value?.chapter_index
    if (typeof initChapter === 'number' && Number.isFinite(initChapter) && initChapter > 0) {
      highestUnlockedChapterIndex.value = initChapter
    }
  } catch (err) {
    if (disposed || seq !== loadSeq) return
    loadError.value = err instanceof Error ? err.message : String(err)
  } finally {
    if (!disposed && seq === loadSeq) {
      loading.value = false
    }
  }
}

async function ensureIllustrationsLoaded(): Promise<void> {
  if (!isLocalEpub.value || illustrationsLoading.value || illustrations.value.length > 0) return
  if (!epubRef.value) return
  const targetBookId = bookId.value
  illustrationsLoading.value = true
  try {
    const extracted = await epubRef.value.listIllustrations(toc.value)
    if (!disposed && bookId.value === targetBookId) {
      illustrations.value = extracted
    }
  } finally {
    if (!disposed && bookId.value === targetBookId) {
      illustrationsLoading.value = false
    }
  }
}

watch(activeSheet, (sheet) => {
  if (sheet === 'illustrations') {
    void ensureIllustrationsLoaded()
  }
})

watch(switchSourceOpen, (open, wasOpen) => {
  if (!open && wasOpen) {
    immersiveRef.value?.reclaimFocus('overlay-close')
  }
})

function toggleSheet(sheet: Exclude<ReaderSheet, null>): void {
  activeSheet.value = activeSheet.value === sheet ? null : sheet
}

function handleReaderKeydown(ev: KeyboardEvent): void {
  if (isEditableInputElement(ev.target) || ev.metaKey || ev.ctrlKey || ev.altKey) return
  if (switchSourceOpen.value || hasActiveOverlayFocus()) return
  const lower = ev.key.toLowerCase()
  if (lower === 'b') {
    ev.preventDefault()
    toggleSheet('bookmarks')
  } else if (lower === 't') {
    ev.preventDefault()
    toggleSheet('toc')
  } else if (lower === 'g' && isLocalEpub.value) {
    ev.preventDefault()
    toggleSheet('illustrations')
  } else if (isPdf.value && activeSheet.value === null) {
    if (ev.key === 'PageUp' || (ev.key === ' ' && ev.shiftKey)) {
      ev.preventDefault()
      pdfTurnGate.runTurn(ev, () => pdfRef.value?.prevPage())
    } else if (ev.key === 'PageDown' || (ev.key === ' ' && !ev.shiftKey)) {
      ev.preventDefault()
      pdfTurnGate.runTurn(ev, () => pdfRef.value?.nextPage())
    }
  }
}

async function exitReader(): Promise<void> {
  await flushPendingProgress()
  const currentId = bookId.value
  navigateBackOrFallback(
    router,
    currentId
      ? itemRoute({ scope: 'local', domain: 'book', id: currentId })
      : libraryRoute('book'),
    { replaceFallback: true },
  )
}

function handleTapPrev(): void {
  if (isPdf.value) {
    void pdfRef.value?.prevPage()
  } else if (isPaginatedEpub.value) {
    void epubRef.value?.prevPage()
  }
}

function handleTapNext(): void {
  if (isPdf.value) {
    void pdfRef.value?.nextPage()
  } else if (isPaginatedEpub.value) {
    void epubRef.value?.nextPage()
  }
}

function handlePdfStateChange(state: PdfReaderState): void {
  pdfState.value = state
  pdfPageInput.value = String(state.currentPage)
}

function handlePdfPageSubmit(): void {
  const parsed = Number.parseInt(pdfPageInput.value, 10)
  if (!Number.isFinite(parsed) || parsed < 1) {
    pdfPageInput.value = String(pdfState.value.currentPage)
    return
  }
  void pdfRef.value?.goToPage(parsed)
}

function handlePdfFitChange(mode: PdfFitMode): void {
  if (mode === 'width' || mode === 'page') {
    void pdfRef.value?.applyFitMode(mode)
  }
}

function handleProgressUpdate(payload: PendingProgressPayload): void {
  const currentId = bookId.value
  if (!currentId) return
  if (
    typeof payload.chapter_index === 'number' &&
    Number.isFinite(payload.chapter_index) &&
    payload.chapter_index > highestUnlockedChapterIndex.value
  ) {
    highestUnlockedChapterIndex.value = payload.chapter_index
  }
  currentLocation.value = {
    progress_percent: payload.progress_percent,
    locator: payload.locator,
    chapter_index: payload.chapter_index ?? null,
    page_number: payload.page_number ?? null,
    scroll_ratio: payload.scroll_ratio ?? null,
  }

  pendingProgress = { bookId: currentId, payload }
  if (saveTimer) clearTimeout(saveTimer)
  saveTimer = setTimeout(() => {
    saveTimer = null
    const toSave = pendingProgress
    pendingProgress = null
    if (toSave) {
      void api.saveProgress(toSave.bookId, toSave.payload).catch((err) => {
        reportProgressSaveError(err)
      })
    }
  }, 600)
}

async function jumpToTarget(hrefOrLocator: string, scrollRatio = 0): Promise<void> {
  activeSheet.value = null
  if (book.value?.online_tracking) {
    await trackedRef.value?.navigateTo(hrefOrLocator, scrollRatio)
  } else if (book.value?.format === 'epub') {
    await epubRef.value?.navigateTo(hrefOrLocator)
  } else if (book.value && isTextChapterBookFormat(book.value.format)) {
    await txtRef.value?.navigateTo(hrefOrLocator, scrollRatio)
  } else if (book.value?.format === 'pdf') {
    await pdfRef.value?.navigateTo(hrefOrLocator)
  }
}

async function handleAddBookmark(label: string): Promise<void> {
  if (!currentLocation.value || !bookId.value) return
  const loc = currentLocation.value
  const defaultTitle = `${formatProgressPercentValue(loc.progress_percent)}% · ${book.value?.metadata.title ?? ''}`
  try {
    const created = await api.createBookmark(bookId.value, {
      title: label.trim() || defaultTitle,
      progress_percent: loc.progress_percent,
      locator: loc.locator,
      chapter_index: loc.chapter_index,
      page_number: loc.page_number,
      scroll_ratio: loc.scroll_ratio,
    })
    bookmarks.value = [created, ...bookmarks.value]
    snackbarStore.show(t('reader.bookmarkAdded'))
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}

async function handleRemoveBookmark(bmId: string): Promise<void> {
  try {
    await api.deleteBookmark(bmId)
    bookmarks.value = bookmarks.value.filter((b) => b.id !== bmId)
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}

async function handleSwitchTrackedSource(
  item: AggregatedSearchItemDto,
  clearCache: boolean,
): Promise<void> {
  const targetBook = book.value
  if (!targetBook?.online_tracking || switchingSourceKey.value !== null) return
  const targetId = targetBook.id
  const key = `${item.source_id}:${item.book.book_url}`
  switchingSourceKey.value = key
  try {
    const detailRes = await onlineBookApi.fetchBookInfo(item.source_id, item.book.book_url, {
      name: item.book.name,
      author: item.book.author,
      book_url: item.book.book_url,
      toc_url: '',
      cover_url: item.book.cover_url,
      intro: item.book.intro,
    })
    const tocUrl = detailRes.detail.toc_url?.trim() || ''
    if (!tocUrl) {
      throw new Error(t('online.switchSourceNoToc'))
    }
    const res = await onlineBookApi.switchTrackedSource(targetId, {
      source_id: item.source_id,
      book_url: item.book.book_url,
      toc_url: tocUrl,
      cover_url: detailRes.detail.cover_url ?? item.book.cover_url,
      intro: detailRes.detail.intro ?? item.book.intro,
      last_chapter: detailRes.detail.last_chapter ?? item.book.last_chapter,
      clear_cache: clearCache,
    })
    switchSourceOpen.value = false
    activeSheet.value = null
    snackbarStore.show(
      t('online.trackedSwitchSuccess', {
        source: res.source_name || item.source_name,
        count: res.total_chapters,
      }),
    )
    await trackedRef.value?.reload()
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    switchingSourceKey.value = null
  }
}

onMounted(() => {
  disposed = false
  window.addEventListener('keydown', handleReaderKeydown)
  window.addEventListener('pagehide', handlePageHide)
  void loadBook(bookId.value)
})

watch(bookId, (nextId, prevId) => {
  if (nextId === prevId) return
  void flushPendingProgress().finally(() => {
    if (!disposed) {
      void loadBook(nextId)
    }
  })
})

onBeforeUnmount(() => {
  disposed = true
  loadSeq += 1
  window.removeEventListener('keydown', handleReaderKeydown)
  window.removeEventListener('pagehide', handlePageHide)
  void flushPendingProgress()
})
</script>

<template>
  <ImmersiveMediaTemplate
    ref="immersiveRef"
    v-model:hud-visible="hudVisible"
    v-model:active-sheet="activeSheet"
    :title="book?.metadata.title || ''"
    :subtitle="progressSubtitle"
    stage-bg-class="bg-surface text-on-surface"
    :style="!isPdf ? readerAppearance.stageStyle.value : undefined"
    :auto-hide="true"
    :lock-hud="loading || Boolean(loadError) || switchSourceOpen"
    :center-tap-mode="centerTapMode"
    :back-label="t('reader.backToBook')"
    :sheet-title="sheetTitle"
    :sheet-subtitle="sheetSubtitle"
    sheet-size="sm"
    :escape-to-exit="true"
    @back="exitReader"
    @tap-prev="handleTapPrev"
    @tap-next="handleTapNext"
  >
    <!-- Top HUD Right Controls (<= 4 controls + built-in Back = <= 5 total) -->
    <template #header-controls>
      <MdIconButton
        size="sm"
        variant="standard"
        :selected="activeSheet === 'toc'"
        :icon="LuList"
        :aria-label="t('reader.toc')"
        :tooltip="t('reader.toc')"
        @click="toggleSheet('toc')"
      />

      <MdIconButton
        size="sm"
        variant="standard"
        :selected="activeSheet === 'bookmarks'"
        :icon="LuBookmark"
        :aria-label="t('reader.bookmarks')"
        :tooltip="t('reader.bookmarks')"
        @click="toggleSheet('bookmarks')"
      />

      <MdIconButton
        v-if="isLocalEpub"
        size="sm"
        variant="standard"
        :selected="activeSheet === 'illustrations'"
        :icon="LuImage"
        :aria-label="t('reader.illustrations')"
        :tooltip="t('reader.illustrations')"
        @click="toggleSheet('illustrations')"
      />

      <MdIconButton
        v-if="!isPdf && tts.isAvailable.value"
        size="sm"
        variant="standard"
        :selected="tts.isActive.value"
        :icon="tts.isActive.value ? LuVolumeX : LuVolume2"
        :aria-label="tts.isActive.value ? t('reader.ttsStop') : t('reader.ttsStart')"
        :tooltip="tts.isActive.value ? t('reader.ttsStop') : t('reader.ttsStart')"
        @click="toggleTts"
      />

      <MdIconButton
        v-if="!isPdf"
        size="sm"
        variant="standard"
        :selected="activeSheet === 'typography'"
        :icon="LuSlidersHorizontal"
        :aria-label="t('reader.typography')"
        :tooltip="t('reader.typography')"
        @click="toggleSheet('typography')"
      />
    </template>

    <!-- Main Reader Stage -->
    <div v-if="loading" class="flex h-full flex-col items-center justify-center gap-3 text-on-surface-variant">
      <MdCircularProgress indeterminate :size="32" :stroke-width="3" />
      <span class="text-body-small">{{ t('reader.loadingBook') }}</span>
    </div>

    <div v-else-if="loadError" class="flex h-full items-center justify-center px-6">
      <MediaErrorState
        :title="t('reader.loadFailedTitle')"
        :message="loadError"
        :retry-label="t('reader.retry')"
        class="max-w-md"
        @retry="loadBook(bookId)"
      >
        <template #action>
          <MdButton variant="tonal" @click="exitReader">
            {{ t('reader.backToBook') }}
          </MdButton>
        </template>
      </MediaErrorState>
    </div>

    <template v-else-if="book">
      <PdfReader
        v-if="isPdf"
        :key="`pdf-${bookId}`"
        ref="pdfRef"
        :book-id="bookId"
        :initial-location="initialLocation"
        @progress="handleProgressUpdate"
        @state-change="handlePdfStateChange"
      />
      <div v-else class="flex h-full w-full flex-col overflow-hidden">
        <ReaderStatusToolbar position="top" :status="liveReaderStatus" />
        <div class="relative min-h-0 flex-1 overflow-hidden">
          <TrackedOnlineReader
            v-if="book.online_tracking"
            :key="`tracked-${bookId}`"
            ref="trackedRef"
            :book-id="bookId"
            :initial-location="initialLocation"
            @progress="handleProgressUpdate"
            @status="handleChildStatusUpdate"
            @toc-loaded="toc = $event"
            @switch-source="switchSourceOpen = true"
            @hide-hud="!activeSheet && !switchSourceOpen && immersiveRef?.hideHud()"
          />
          <EpubReader
            v-else-if="book.format === 'epub'"
            :key="`epub-${bookId}`"
            ref="epubRef"
            :book-id="bookId"
            :initial-location="initialLocation"
            :hud-visible="hudVisible"
            @progress="handleProgressUpdate"
            @status="handleChildStatusUpdate"
            @toggle-hud="immersiveRef?.toggleHud()"
            @reclaim-focus="immersiveRef?.reclaimFocus('iframe-escape')"
            @open-image="openLightbox"
          />
          <TxtReader
            v-else-if="isTextChapterBookFormat(book.format)"
            :key="`txt-${bookId}`"
            ref="txtRef"
            :book-id="bookId"
            :initial-location="initialLocation"
            @progress="handleProgressUpdate"
            @status="handleChildStatusUpdate"
            @hide-hud="!activeSheet && immersiveRef?.hideHud()"
          />
        </div>
        <div
          v-if="tts.isActive.value"
          class="pointer-events-none px-3 pb-2"
        >
          <BookTtsBar
            :snapshot="tts.snapshot.value"
            :voices="tts.voices.value"
            :engines="tts.engines.value"
            @toggle-play="tts.togglePlayPause()"
            @prev="tts.prevSegment()"
            @next="tts.nextSegment()"
            @cycle-rate="tts.cycleRate()"
            @select-voice="tts.setVoice($event)"
            @select-engine="tts.selectEngine($event)"
            @stop="tts.stop()"
          />
        </div>
        <ReaderStatusToolbar position="bottom" :status="liveReaderStatus" />
      </div>
    </template>

    <!-- Floating Auto-Hide Bottom Control Bar (PDF only) -->
    <template v-if="isPdf" #footer>
      <div class="mx-auto flex max-w-3xl flex-wrap items-center justify-between gap-1.5 sm:gap-2">
        <div class="flex items-center gap-0.5 sm:gap-1">
          <MdIconButton
            size="sm"
            variant="standard"
            :icon="LuChevronLeft"
            :disabled="pdfState.currentPage <= 1"
            :aria-label="t('reader.prevPage')"
            @click="pdfRef?.prevPage()"
          />
          <form class="flex items-center gap-1 sm:gap-1.5" @submit.prevent="handlePdfPageSubmit">
            <div class="w-13 sm:w-16">
              <MdTextField
                v-model="pdfPageInput"
                type="number"
                size="sm"
                min="1"
                :max="pdfState.totalPages"
                :aria-label="t('reader.page')"
              />
            </div>
            <span class="text-label-medium whitespace-nowrap tabular-nums text-on-surface-variant">
              / {{ pdfState.totalPages }}
            </span>
          </form>
          <MdIconButton
            size="sm"
            variant="standard"
            :icon="LuChevronRight"
            :disabled="pdfState.currentPage >= pdfState.totalPages"
            :aria-label="t('reader.nextPage')"
            @click="pdfRef?.nextPage()"
          />
        </div>

        <div class="flex items-center gap-0.5 sm:gap-1">
          <MdIconButton
            size="sm"
            variant="standard"
            :icon="LuZoomOut"
            :aria-label="t('reader.zoomOut')"
            @click="pdfRef?.zoomOut()"
          />
          <span class="text-label-medium hidden w-12 text-center font-mono tabular-nums text-on-surface sm:inline-block">
            {{ Math.round(pdfState.scale * 100) }}%
          </span>
          <MdIconButton
            size="sm"
            variant="standard"
            :icon="LuZoomIn"
            :aria-label="t('reader.zoomIn')"
            @click="pdfRef?.zoomIn()"
          />
        </div>

        <MdSegmentedButton
          :model-value="pdfState.fitMode === 'page' ? 'page' : 'width'"
          :options="pdfFitOptions"
          size="sm"
          :show-check="false"
          @update:model-value="handlePdfFitChange"
        />
      </div>
    </template>

    <!-- Single Mutually-Exclusive Sheet (TOC / Bookmarks / Typography) -->
    <template
      v-if="activeSheet === 'toc' && book?.online_tracking && authStore.isAdmin"
      #sheet-header-actions
    >
      <MdButton
        variant="tonal"
        :icon="LuRepeat"
        @click="
          activeSheet = null;
          switchSourceOpen = true
        "
      >
        {{ t('online.switchSource') }}
      </MdButton>
    </template>

    <template #sheet>
      <BookTocDrawer
        v-if="activeSheet === 'toc'"
        :items="toc"
        :active-href="currentLocation?.locator"
        searchable
        @select="jumpToTarget"
      />

      <BookBookmarksSheet
        v-else-if="activeSheet === 'bookmarks'"
        :bookmarks="bookmarks"
        @add="handleAddBookmark"
        @select="jumpToTarget"
        @remove="handleRemoveBookmark"
      />

      <BookIllustrationsSheet
        v-else-if="activeSheet === 'illustrations'"
        :items="illustrations"
        :loading="illustrationsLoading"
        :max-unlocked-chapter-index="highestUnlockedChapterIndex"
        @select="jumpToTarget"
      />

      <BookTypographySheet
        v-else-if="activeSheet === 'typography'"
        :show-flow-mode="Boolean(book && book.format === 'epub' && !book.online_tracking)"
      />
    </template>

    <template #overlay>
      <div
        v-if="book && !loading && !loadError && !hudVisible"
        aria-hidden="true"
        class="pointer-events-none fixed right-0 bottom-0 left-0 z-10 h-0.5 bg-on-surface/8"
      >
        <div
          class="h-full bg-primary/55 transition-[width] duration-300 ease-standard"
          :style="{ width: ambientProgressWidth }"
        />
      </div>

      <BookSourceSwitchDialog
        v-if="book?.online_tracking"
        :open="switchSourceOpen"
        :book-title="book.metadata.title"
        :current-source-id="book.online_tracking.source_id"
        :current-book-url="book.online_tracking.book_url"
        :switching-key="switchingSourceKey"
        show-clear-cache-option
        @close="switchSourceOpen = false"
        @select="handleSwitchTrackedSource"
      />

      <ImageLightbox
        :src="lightboxSrc"
        :alt="lightboxAlt"
        @close="closeLightbox"
      />
    </template>
  </ImmersiveMediaTemplate>
</template>
