import { computed, onBeforeUnmount, ref, watch } from 'vue'
import {
  bookInteractionsApi,
  encodeBookParagraphAnchor,
  interactionsApi,
  resolveChapterParagraphAnchors,
  type InteractionTargetScope,
} from '@/api/interactions'
import type { PluginCommentsLoader } from '@/components/interactions'
import type { ContinuousChapterSection } from '@/domains/book/readers/useContinuousChapterReader'

const BADGES_PREF_KEY = 'xmedia.book.paragraph_comment_badges'

function loadBadgesPref(): boolean {
  if (typeof window === 'undefined') return true
  try {
    return window.localStorage.getItem(BADGES_PREF_KEY) !== 'false'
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
  anchorValue: string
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

  const resolvedAnchorValuesByPos = new Map<number, Record<number, string>>()
  const fetchedSubKeys = new Set<string>()
  let batchAbort: AbortController | null = null
  let lastTargetKey = ''

  watch(showParagraphBadges, (val) => {
    if (typeof window === 'undefined') return
    try {
      window.localStorage.setItem(BADGES_PREF_KEY, val ? 'true' : 'false')
    } catch {
      // ignore storage errors
    }
  })

  function resetCounts(): void {
    batchAbort?.abort()
    batchAbort = null
    fetchedSubKeys.clear()
    resolvedAnchorValuesByPos.clear()
    paragraphCountsByPos.value = {}
  }

  function syncLoadedChapters(chapters: readonly ContinuousChapterSection[]): void {
    const targetKey = options.getTargetKey()
    if (!targetKey) return
    if (targetKey !== lastTargetKey) {
      lastTargetKey = targetKey
      resetCounts()
    }
    if (!showParagraphBadges.value || chapters.length === 0) return

    const scope = options.getScope()
    const pending: Array<{ ch: ContinuousChapterSection; subKey: string; cacheKey: string }> = []
    for (const ch of chapters) {
      const subKey = options.getSubKeyForChapter(ch.pos, ch.chapterIndex)
      const cacheKey = `${scope}|${targetKey}|${subKey}`
      if (!fetchedSubKeys.has(cacheKey)) {
        fetchedSubKeys.add(cacheKey)
        pending.push({ ch, subKey, cacheKey })
      }
    }
    if (pending.length === 0) return

    batchAbort?.abort()
    const controller = new AbortController()
    batchAbort = controller

    void interactionsApi
      .batchAnchorCounts(
        {
          media_kind: 'book',
          target_scope: scope,
          target_key: targetKey,
          sub_keys: pending.map((p) => p.subKey),
          anchor_type: 'paragraph',
        },
        { signal: controller.signal },
      )
      .then((res) => {
        if (options.getTargetKey() !== targetKey) return
        const nextCounts = { ...paragraphCountsByPos.value }
        for (const { ch, subKey } of pending) {
          const resolved = resolveChapterParagraphAnchors(
            ch.paragraphs,
            res.counts_by_sub_key[subKey],
          )
          nextCounts[ch.pos] = resolved.counts
          resolvedAnchorValuesByPos.set(ch.pos, resolved.anchorValues)
        }
        paragraphCountsByPos.value = nextCounts
      })
      .catch((err) => {
        if (err instanceof Error && err.name === 'AbortError') return
        for (const { cacheKey } of pending) {
          fetchedSubKeys.delete(cacheKey)
        }
      })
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
      anchorValue: '',
    }
  }

  function openParagraphComments(params: {
    pos: number
    chapterIndex: number
    chapterTitle: string
    paragraphIndex: number
    paragraphText: string
  }): void {
    // Reuse matched existing DB anchor (preserving legacy numeric or migrated fingerprinted rows),
    // otherwise mint a drift-proof dual-factor "idx|fp8" anchor for newly commented paragraphs.
    const existingAnchor = resolvedAnchorValuesByPos.get(params.pos)?.[params.paragraphIndex]
    const anchorValue =
      existingAnchor || encodeBookParagraphAnchor(params.paragraphIndex, params.paragraphText)
    drawerTarget.value = {
      mode: 'paragraph',
      pos: params.pos,
      chapterIndex: params.chapterIndex,
      subKey: options.getSubKeyForChapter(params.pos, params.chapterIndex),
      chapterTitle: params.chapterTitle,
      chapterUrl: options.getChapterUrlForPos?.(params.pos, params.chapterIndex) ?? null,
      paragraphIndex: params.paragraphIndex,
      paragraphText: params.paragraphText,
      anchorValue,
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
      const anchors = resolvedAnchorValuesByPos.get(target.pos) ?? {}
      anchors[target.paragraphIndex] = target.anchorValue
      resolvedAnchorValuesByPos.set(target.pos, anchors)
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
    batchAbort?.abort()
    batchAbort = null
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
