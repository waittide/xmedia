<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import {
  parseChapterIndexFromLocator,
  trackedChaptersToTocItems,
  useOnlineChapterReaderState,
} from '@/domains/book/composables/useOnlineChapterReaderState'
import { useBookI18n as useI18n } from '@/domains/book/i18n'
import {
  onlineBookApi,
  type TrackedChapterMetaDto,
  type TrackedChapterResponseDto,
} from '@/domains/book/onlineApi'
import type { ReaderLiveStatus } from '@/domains/book/readerSchemes'
import type { ReadingLocation, TocItem } from '@/domains/book/types'
import { useAuthStore } from '@/stores/auth'
import ContinuousTextArticle from './ContinuousTextArticle.vue'
import {
  parseTextParagraphs,
  type ContinuousChapterSection,
} from './useContinuousChapterReader'

const props = withDefaults(
  defineProps<{
    bookId: string
    initialLocation: ReadingLocation | null
    enableParagraphComments?: boolean
    paragraphCountsByPos?: Record<number, Record<string, number>>
  }>(),
  {
    enableParagraphComments: false,
    paragraphCountsByPos: () => ({}),
  },
)

const emit = defineEmits<{
  progress: [
    payload: {
      progress_percent: number
      locator: string
      chapter_index?: number | null
      scroll_ratio?: number | null
    },
  ]
  status: [payload: Partial<ReaderLiveStatus>]
  'toc-loaded': [items: TocItem[]]
  'switch-source': []
  'hide-hud': []
  'loaded-chapters-change': [chapters: readonly ContinuousChapterSection[]]
  'open-paragraph-comments': [
    payload: {
      pos: number
      chapterIndex: number
      chapterTitle: string
      paragraphIndex: number
      paragraphText: string
    },
  ]
  'open-chapter-comments': [payload: { pos: number; chapterIndex: number; chapterTitle: string }]
}>()

const { t } = useI18n()
const authStore = useAuthStore()

const articleRef = ref<InstanceType<typeof ContinuousTextArticle> | null>(null)
const scrollContainerRef = computed<HTMLElement | null>(
  () => articleRef.value?.scrollContainerRef ?? null,
)

const chapters = ref<TrackedChapterMetaDto[]>([])
const totalCount = ref(0)
const tocLoadFailed = ref(false)
const preloadedSet = new Set<number>()
const inflightChapters = new Map<string, Promise<TrackedChapterResponseDto>>()

function findPosByChapterIndex(chapterIdx: number): number {
  if (chapters.value.length === 0) return 0
  const exact = chapters.value.findIndex((c) => c.index === chapterIdx)
  if (exact >= 0) return exact
  return Math.min(chapters.value.length - 1, Math.max(0, chapterIdx))
}

function fetchTrackedChapterDedup(
  targetBookId: string,
  chapterIdx: number,
  forceRefresh: boolean,
): Promise<TrackedChapterResponseDto> {
  const key = `${targetBookId}:${chapterIdx}`
  if (!forceRefresh) {
    const existing = inflightChapters.get(key)
    if (existing) return existing
  }
  const req = onlineBookApi
    .getTrackedChapter(targetBookId, chapterIdx, forceRefresh)
    .then((res) => {
      if (!isUnmounted() && props.bookId === targetBookId) {
        totalCount.value = res.total_chapters
        const entry = chapters.value.find((c) => c.index === chapterIdx)
        if (entry) entry.cached = true
      }
      return res
    })
    .finally(() => {
      if (inflightChapters.get(key) === req) {
        inflightChapters.delete(key)
      }
    })
  inflightChapters.set(key, req)
  return req
}

function preloadUpcoming(currentPos: number, targetBookId: string): void {
  const total = chapters.value.length
  for (const offset of [1, 2]) {
    const nextPos = currentPos + offset
    if (nextPos >= total) continue
    const nextCh = chapters.value[nextPos]
    if (!nextCh) continue
    const nextChapterIdx = nextCh.index
    if (preloadedSet.has(nextChapterIdx)) continue
    if (nextCh.cached) {
      preloadedSet.add(nextChapterIdx)
      continue
    }
    preloadedSet.add(nextChapterIdx)
    void fetchTrackedChapterDedup(targetBookId, nextChapterIdx, false).catch(() => {
      if (props.bookId === targetBookId) {
        preloadedSet.delete(nextChapterIdx)
      }
    })
  }
}

const {
  reader,
  loadingToc,
  tocError,
  combinedLoading,
  combinedErrorMsg,
  beginTocLoad,
  isCurrentTocSeq,
  isUnmounted,
} = useOnlineChapterReaderState({
  scrollContainerRef,
  getPrevPos: (fromPos) => (fromPos > 0 ? fromPos - 1 : null),
  getNextPos: (fromPos) => (fromPos + 1 < chapters.value.length ? fromPos + 1 : null),
  fetchChapter: async (pos, { forceRefresh }): Promise<ContinuousChapterSection | null> => {
    const targetChapter = chapters.value[pos]
    if (!targetChapter) return null
    const targetBookId = props.bookId
    const res = await fetchTrackedChapterDedup(targetBookId, targetChapter.index, forceRefresh)
    if (isUnmounted() || props.bookId !== targetBookId) return null

    return {
      pos,
      chapterIndex: targetChapter.index,
      title:
        res.title || targetChapter.title || t('reader.chapterTitleFallback', { index: pos + 1 }),
      paragraphs: parseTextParagraphs(res.content),
      cached: res.cached,
    }
  },
  onPrefetch: (pos) => preloadUpcoming(pos, props.bookId),
  onMetrics: (m) => {
    const total = Math.max(1, chapters.value.length || totalCount.value || 1)
    const bookTotalPages = Math.max(m.chapterTotalPages, Math.round(total * m.avgPagesPerChapter))
    const bookPage = Math.min(
      bookTotalPages,
      Math.max(1, Math.round(m.pos * m.avgPagesPerChapter) + m.chapterPage),
    )
    const ratio =
      m.chapterTotalPages > 1 ? (m.chapterPage - 1) / (m.chapterTotalPages - 1) : 1
    const bookPct = Math.min(100, Math.max(0, ((m.pos + ratio) / total) * 100))
    emit('status', {
      chapterTitle: m.chapterTitle,
      volumeTitle: m.volumeTitle ?? null,
      chapterIndex: m.pos,
      totalChapters: total,
      chapterPage: m.chapterPage,
      chapterTotalPages: m.chapterTotalPages,
      chapterPercent: m.chapterPercent,
      bookPage,
      bookTotalPages,
      bookPercent: Number(bookPct.toFixed(2)),
    })
  },
  onProgress: ({ pos, chapter, scrollRatio }) => {
    const total = Math.max(1, chapters.value.length || totalCount.value || 1)
    const pct = Math.min(100, Math.max(0, ((pos + scrollRatio) / total) * 100))
    emit('progress', {
      progress_percent: pct,
      locator: `chapter:${chapter.chapterIndex}`,
      chapter_index: chapter.chapterIndex,
      scroll_ratio: scrollRatio,
    })
  },
})

async function loadInitial(): Promise<void> {
  const targetBookId = props.bookId
  const seq = beginTocLoad()
  tocLoadFailed.value = false
  try {
    const tocRes = await onlineBookApi.getTrackedToc(targetBookId, false)
    if (!isCurrentTocSeq(seq) || props.bookId !== targetBookId) return

    chapters.value = tocRes.chapters
    totalCount.value = tocRes.total_chapters
    emit('toc-loaded', trackedChaptersToTocItems(tocRes.chapters))

    if (tocRes.chapters.length === 0) {
      tocLoadFailed.value = true
      tocError.value = t('reader.trackedEmptyToc')
      return
    }

    const initialChapterIdx = parseChapterIndexFromLocator(
      props.initialLocation?.locator,
      props.initialLocation?.chapter_index,
    )
    const initialPos = findPosByChapterIndex(initialChapterIdx)
    loadingToc.value = false
    await reader.openChapter(initialPos, {
      scrollRatio: props.initialLocation?.scroll_ratio ?? 0,
    })
  } catch (err) {
    if (!isCurrentTocSeq(seq) || props.bookId !== targetBookId) return
    tocLoadFailed.value = true
    tocError.value = err instanceof Error ? err.message : String(err)
  } finally {
    if (isCurrentTocSeq(seq)) {
      loadingToc.value = false
    }
  }
}

function handleRetry(): void {
  if (tocLoadFailed.value || chapters.value.length === 0) {
    void loadInitial()
  } else {
    void reader.openChapter(reader.activePos.value, { forceRefresh: true })
  }
}

async function navigateTo(target: string, scrollRatio = 0): Promise<void> {
  const idx = parseChapterIndexFromLocator(target, null)
  const pos = findPosByChapterIndex(idx)
  await reader.openChapter(pos, { scrollRatio })
}

async function reload(): Promise<void> {
  preloadedSet.clear()
  await loadInitial()
}

watch(
  () => props.bookId,
  (nextId, prevId) => {
    if (nextId === prevId) return
    reader.flushProgress()
    preloadedSet.clear()
    chapters.value = []
    void loadInitial()
  },
)

onMounted(() => {
  void loadInitial()
})

const prevChapterTitle = computed(() => {
  const prev = reader.prevPos.value
  return prev !== null ? (chapters.value[prev]?.title ?? null) : null
})

const nextChapterTitle = computed(() => {
  const next = reader.nextAppendablePos.value
  return next !== null ? (chapters.value[next]?.title ?? null) : null
})

function getSpeakableParagraphs(): string[] {
  const active =
    reader.loadedChapters.value.find((ch) => ch.pos === reader.activePos.value) ??
    reader.loadedChapters.value[0]
  if (!active) return []
  return [active.title, ...active.paragraphs].filter((s) => s.trim().length > 0)
}

async function goNextChapter(): Promise<boolean> {
  const next = reader.nextAppendablePos.value
  if (next === null) return false
  await reader.openChapter(next)
  return true
}

watch(
  () => reader.loadedChapters.value,
  (chs) => {
    emit('loaded-chapters-change', chs)
  },
  { immediate: true },
)

defineExpose({ navigateTo, reload, getSpeakableParagraphs, goNextChapter })
</script>

<template><ContinuousTextArticle
    ref="articleRef"
    :chapters="reader.loadedChapters.value"
    :active-pos="reader.activePos.value"
    :total-chapters="chapters.length"
    :loading="combinedLoading"
    :loading-label="loadingToc ? t('reader.loadingToc') : t('reader.loadingContent')"
    :error-msg="combinedErrorMsg"
    :appending-next="reader.appendingNext.value"
    :append-error="reader.appendError.value"
    :has-prev="reader.prevPos.value !== null"
    :has-next="reader.nextAppendablePos.value !== null"
    :prev-chapter-title="prevChapterTitle"
    :next-chapter-title="nextChapterTitle"
    :enable-paragraph-comments="enableParagraphComments"
    :paragraph-counts-by-pos="paragraphCountsByPos"
    show-chapter-refetch
    :show-switch-source-on-error="authStore.isAdmin"
    @scroll="reader.handleScroll()"
    @hide-hud="emit('hide-hud')"
    @retry="handleRetry"
    @retry-append="reader.appendNextChapter()"
    @prev-chapter="reader.prevPos.value !== null && reader.openChapter(reader.prevPos.value)"
    @next-chapter="
      reader.nextAppendablePos.value !== null && reader.openChapter(reader.nextAppendablePos.value)
    "
    @refetch-chapter="reader.openChapter($event, { forceRefresh: true })"
    @switch-source="emit('switch-source')"
    @open-paragraph-comments="emit('open-paragraph-comments', $event)"
    @open-chapter-comments="emit('open-chapter-comments', $event)"
  /></template>
