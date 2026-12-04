import { computed, onBeforeUnmount, ref, watch } from 'vue'
import {
  bookInteractionsApi,
  interactionsApi,
  type InteractionTargetScope,
} from '@/api/interactions'
import type { PluginCommentsLoader } from '@/components/interactions'
import type { ContinuousChapterSection } from '@/domains/book/readers/useContinuousChapterReader'

const BADGES_PREF_KEY = 'xmedia.book.paragraph_comment_badges'

function loadBadgesPref(): boolean {
  if (typeof window === 'undefined') return true
  try {
    const raw = window.localStorage.getItem(BADGES_PREF_KEY)
    return raw !== 'false'
  } catch {
    return true
  }
}

export interface BookCommentDrawerTarget {
  mode: 'chapter' | 'paragraph'
  pos: number
  chapterIndex: number
  subKey: string
  chapterTitle: string
  chapterUrl?: string | null
  paragraphIndex?: number
  paragraphText?: string
}

export interface UseBookReaderCommentsOptions {
  getScope: () => InteractionTargetScope
  getTargetKey: () => string
  getSubKeyForChapter: (pos: number, chapterIndex: number) => string
  getPluginSourceId?: () => string | null
  getPluginSourceName?: () => string
  getDetailUrl?: () => string | null
  getChapterUrlForPos?: (pos: number, chapterIndex: number) => string | null
}

export function useBookReaderComments(options: UseBookReaderCommentsOptions) {
  const showParagraphBadges = ref(loadBadgesPref())
  const paragraphCountsByPos = ref<Record<number, Record<string, number>>>({})
  const drawerTarget = ref<BookCommentDrawerTarget | null>(null)

  const fetchedKeys = new Set<string>()
  const activeAborts = new Set<AbortController>()
  let lastTargetKey = ''

  watch(showParagraphBadges, (val) => {
    if (typeof window === 'undefined') return
    try {
      window.localStorage.setItem(BADGES_PREF_KEY, val ? 'true' : 'false')
    } catch {
      // ignore storage failure
    }
  })

  function abortAll(): void {
    for (const c of activeAborts) {
      c.abort()
    }
    activeAborts.clear()
  }

  function resetCounts(): void {
    abortAll()
    fetchedKeys.clear()
    paragraphCountsByPos.value = {}
  }

  function fetchChapterParagraphCounts(pos: number, chapterIndex: number): void {
    const targetKey = options.getTargetKey()
    if (!targetKey || !showParagraphBadges.value) return
    if (targetKey !== lastTargetKey) {
      lastTargetKey = targetKey
      resetCounts()
    }
    const scope = options.getScope()
    const subKey = options.getSubKeyForChapter(pos, chapterIndex)
    const cacheKey = `${scope}|${targetKey}|${subKey}`
    if (fetchedKeys.has(cacheKey)) return
    fetchedKeys.add(cacheKey)

    const controller = new AbortController()
    activeAborts.add(controller)
    void interactionsApi
      .listComments(
        {
          media_kind: 'book',
          target_scope: scope,
          target_key: targetKey,
          sub_key: subKey,
          anchor_type: 'paragraph',
          page: 1,
          page_size: 1,
        },
        { signal: controller.signal },
      )
      .then((res) => {
        if (options.getTargetKey() !== targetKey) return
        paragraphCountsByPos.value = {
          ...paragraphCountsByPos.value,
          [pos]: { ...(res.anchor_counts ?? {}) },
        }
      })
      .catch(() => {
        fetchedKeys.delete(cacheKey)
      })
      .finally(() => {
        activeAborts.delete(controller)
      })
  }

  function syncLoadedChapters(chapters: readonly ContinuousChapterSection[]): void {
    const targetKey = options.getTargetKey()
    if (!targetKey) return
    if (targetKey !== lastTargetKey) {
      lastTargetKey = targetKey
      resetCounts()
    }
    if (!showParagraphBadges.value) return
    for (const ch of chapters) {
      fetchChapterParagraphCounts(ch.pos, ch.chapterIndex)
    }
  }

  function openChapterComments(params: {
    pos: number
    chapterIndex: number
    chapterTitle: string
  }): void {
    drawerTarget.value = {
      mode: 'chapter',
      pos: params.pos,
      chapterIndex: params.chapterIndex,
      subKey: options.getSubKeyForChapter(params.pos, params.chapterIndex),
      chapterTitle: params.chapterTitle,
      chapterUrl: options.getChapterUrlForPos?.(params.pos, params.chapterIndex) ?? null,
    }
  }

  function openParagraphComments(params: {
    pos: number
    chapterIndex: number
    chapterTitle: string
    paragraphIndex: number
    paragraphText: string
  }): void {
    drawerTarget.value = {
      mode: 'paragraph',
      pos: params.pos,
      chapterIndex: params.chapterIndex,
      subKey: options.getSubKeyForChapter(params.pos, params.chapterIndex),
      chapterTitle: params.chapterTitle,
      chapterUrl: options.getChapterUrlForPos?.(params.pos, params.chapterIndex) ?? null,
      paragraphIndex: params.paragraphIndex,
      paragraphText: params.paragraphText,
    }
  }

  function handleLocalCountChange(nextCount: number): void {
    const target = drawerTarget.value
    if (!target || target.mode !== 'paragraph' || target.paragraphIndex === undefined) return
    const key = String(target.paragraphIndex)
    const prevMap = paragraphCountsByPos.value[target.pos] ?? {}
    if (prevMap[key] === nextCount) return
    const updatedMap = { ...prevMap }
    if (nextCount > 0) {
      updatedMap[key] = nextCount
    } else {
      delete updatedMap[key]
    }
    paragraphCountsByPos.value = {
      ...paragraphCountsByPos.value,
      [target.pos]: updatedMap,
    }
  }

  function toggleParagraphBadges(): void {
    showParagraphBadges.value = !showParagraphBadges.value
  }

  const chapterPluginCommentsLoader = computed<PluginCommentsLoader | null>(() => {
    const target = drawerTarget.value
    if (!target || target.mode !== 'chapter') return null
    const sourceId = options.getPluginSourceId?.()
    if (!sourceId) return null
    const detailUrl = options.getDetailUrl?.() ?? null
    const chapterUrl = target.chapterUrl ?? null
    if (!detailUrl && !chapterUrl) return null
    return ({ page, sort, signal }) =>
      bookInteractionsApi.fetchOnlineComments(
        {
          source_id: sourceId,
          detail_url: detailUrl,
          chapter_url: chapterUrl,
          page,
          sort,
        },
        { signal },
      )
  })

  onBeforeUnmount(() => {
    abortAll()
  })

  return {
    showParagraphBadges,
    paragraphCountsByPos,
    drawerTarget,
    chapterPluginCommentsLoader,
    syncLoadedChapters,
    resetCounts,
    openChapterComments,
    openParagraphComments,
    handleLocalCountChange,
    toggleParagraphBadges,
  }
}
