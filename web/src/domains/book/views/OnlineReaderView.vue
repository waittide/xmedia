<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import {
  LuBookMarked,
  LuDownload,
  LuList,
  LuMessageSquare,
  LuMoreVertical,
  LuRefreshCw,
  LuRepeat,
  LuSlidersHorizontal,
  LuVolume2,
  LuVolumeX,
} from 'vue-icons-plus/lu'
import { ImmersiveMediaTemplate } from '@/components/domain'
import { CommentsPanel } from '@/components/interactions'
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui'
import BookSourceSwitchDialog from '@/domains/book/components/BookSourceSwitchDialog.vue'
import OnlineDownloadModal from '@/domains/book/components/OnlineDownloadModal.vue'
import { useOnlineReader } from '@/domains/book/components/online-reader/useOnlineReader'
import BookTocDrawer from '@/domains/book/components/reader/BookTocDrawer.vue'
import BookTtsBar from '@/domains/book/components/reader/BookTtsBar.vue'
import BookTypographySheet from '@/domains/book/components/reader/BookTypographySheet.vue'
import ReaderStatusToolbar from '@/domains/book/components/reader/ReaderStatusToolbar.vue'
import { useBookReaderComments } from '@/domains/book/composables/useBookReaderComments'
import { useBookTts } from '@/domains/book/composables/useBookTts'
import { useReaderAppearance } from '@/domains/book/composables/useReaderAppearance'
import { useSnackbarStore } from '@/stores/snackbar'
import { useBookI18n as useI18n } from '@/domains/book/i18n'
import ContinuousTextArticle from '@/domains/book/readers/ContinuousTextArticle.vue'

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
const readerAppearance = useReaderAppearance()
const snackbarStore = useSnackbarStore()
const tts = useBookTts()

const articleRef = ref<InstanceType<typeof ContinuousTextArticle> | null>(null)
const contentScrollRef = computed<HTMLElement | null>(
  () => articleRef.value?.scrollContainerRef ?? null,
)
const hudVisible = ref(true)

const {
  readerCtx,
  liveStatus,
  chapters,
  tocItems,
  activeTocHref,
  activeIndex,
  loadedChapters,
  loadingToc,
  loadingContent,
  combinedLoading,
  appendingNext,
  appendError,
  errorMsg,
  savingShelf,
  activeOverlay,
  switchingKey,
  currentChapter,
  chapterTitle,
  contentCached,
  prevReadableIndex,
  nextAppendableIndex,
  downloadTarget,
  openOverlay,
  closeOverlay,
  loadTocAndOpen,
  openChapter,
  selectTocHref,
  appendNextChapter,
  handleContentScroll,
  handleSaveToShelf,
  handleSelectAltSource,
  handleBackToCatalog,
} = useOnlineReader(contentScrollRef)

const bookInteractionKey = computed(() => {
  const ctx = readerCtx.value
  if (!ctx?.sourceId || !ctx.bookUrl) return ''
  return `${ctx.sourceId}::${ctx.bookUrl}`
})

const bookComments = useBookReaderComments({
  getScope: () => 'online',
  getTargetKey: () => bookInteractionKey.value,
  getSubKeyForChapter: (_pos, chapterIndex) => `ch:${chapterIndex}`,
  getPluginSourceId: () => readerCtx.value?.sourceId ?? null,
  getPluginSourceName: () => readerCtx.value?.sourceName ?? '',
  getDetailUrl: () => readerCtx.value?.bookUrl ?? null,
  getChapterUrlForPos: (pos) => chapters.value[pos]?.url ?? null,
})

watch(
  () => [loadedChapters.value, bookInteractionKey.value, bookComments.showParagraphBadges.value],
  () => {
    bookComments.syncLoadedChapters(loadedChapters.value)
  },
  { immediate: true },
)

function openActiveChapterComments(): void {
  const active = loadedChapters.value.find((c) => c.pos === activeIndex.value) ?? loadedChapters.value[0]
  bookComments.openChapterComments({
    pos: active?.pos ?? activeIndex.value,
    chapterIndex: active?.chapterIndex ?? activeIndex.value,
    chapterTitle: active?.title || chapterTitle.value || readerCtx.value?.name || '',
  })
  openOverlay('comments')
}

function handleOpenParagraphComments(payload: {
  pos: number
  chapterIndex: number
  chapterTitle: string
  paragraphIndex: number
  paragraphText: string
}): void {
  bookComments.openParagraphComments(payload)
  openOverlay('comments')
}

function handleOpenSectionChapterComments(payload: {
  pos: number
  chapterIndex: number
  chapterTitle: string
}): void {
  bookComments.openChapterComments(payload)
  openOverlay('comments')
}

const activeSheet = computed<string | null>({
  get: () =>
    activeOverlay.value === 'toc' ||
    activeOverlay.value === 'typography' ||
    activeOverlay.value === 'comments'
      ? activeOverlay.value
      : null,
  set: (val) => {
    if (val === 'toc' || val === 'typography' || val === 'comments') {
      activeOverlay.value = val
    } else if (
      activeOverlay.value === 'toc' ||
      activeOverlay.value === 'typography' ||
      activeOverlay.value === 'comments'
    ) {
      activeOverlay.value = null
    }
  },
})

const headerSubtitle = computed(() => {
  const parts: string[] = []
  if (chapterTitle.value) parts.push(chapterTitle.value)
  if (chapters.value.length > 0) parts.push(`${activeIndex.value + 1} / ${chapters.value.length}`)
  if (readerCtx.value?.sourceName) parts.push(readerCtx.value.sourceName)
  if (contentCached.value) parts.push(t('online.cachedTag'))
  return parts.join(' · ')
})

const sheetTitle = computed(() => {
  if (activeSheet.value === 'toc') return `${t('reader.toc')} (${chapters.value.length})`
  if (activeSheet.value === 'typography') return t('reader.typography')
  if (activeSheet.value === 'comments') {
    const target = bookComments.drawerTarget.value
    if (target?.mode === 'paragraph' && target.paragraphIndex !== undefined) {
      return `${globalT('interactions.bookParagraphComments')} · ${globalT('interactions.bookParagraphLabel', { index: target.paragraphIndex + 1 })}`
    }
    return globalT('interactions.bookChapterComments')
  }
  return ''
})

const sheetSubtitle = computed(() => {
  if (activeSheet.value === 'typography') return t('reader.typographySubtitle')
  if (activeSheet.value === 'comments') {
    return bookComments.drawerTarget.value?.chapterTitle || chapterTitle.value || ''
  }
  return ''
})

const prevChapterTitle = computed(() =>
  prevReadableIndex.value !== null ? (chapters.value[prevReadableIndex.value]?.title ?? null) : null,
)

const nextChapterTitle = computed(() =>
  nextAppendableIndex.value !== null
    ? (chapters.value[nextAppendableIndex.value]?.title ?? null)
    : null,
)

let readerDisposed = false
onBeforeUnmount(() => {
  readerDisposed = true
})

function extractActiveChapterParagraphs(targetPos?: number): string[] {
  const pos = targetPos ?? activeIndex.value
  const active =
    loadedChapters.value.find((ch) => ch.pos === pos) ?? loadedChapters.value[0]
  if (!active || active.paragraphs.length === 0) return []
  return [active.title, ...active.paragraphs].filter((s) => s.trim().length > 0)
}

function startTtsForActiveChapter(): boolean {
  const paragraphs = extractActiveChapterParagraphs()
  if (paragraphs.length === 0) {
    snackbarStore.show(t('reader.ttsNoContent'))
    return false
  }
  return tts.start({
    paragraphs,
    onQueueComplete: async () => {
      if (readerDisposed || !tts.isActive.value) return null
      const nextIdx = nextAppendableIndex.value
      if (nextIdx === null) return null
      await openChapter(nextIdx)
      for (let attempt = 0; attempt < 16; attempt += 1) {
        if (readerDisposed || !tts.isActive.value) return null
        await nextTick()
        const nextParagraphs = extractActiveChapterParagraphs(nextIdx)
        if (nextParagraphs.length > 0) return nextParagraphs
        await new Promise((resolve) => setTimeout(resolve, 50))
      }
      return null
    },
  })
}

function toggleTts(): void {
  if (tts.isActive.value) {
    tts.stop()
    return
  }
  startTtsForActiveChapter()
}

function handleRetryPrimary(): void {
  if (currentChapter.value) {
    void openChapter(activeIndex.value, true)
  } else {
    void loadTocAndOpen(activeIndex.value)
  }
}
</script>

<template><ImmersiveMediaTemplate
    v-model:hud-visible="hudVisible"
    v-model:active-sheet="activeSheet"
    :title="readerCtx?.name || ''"
    :subtitle="headerSubtitle"
    stage-bg-class="bg-background text-foreground"
    :style="readerAppearance.stageStyle.value"
    :auto-hide="true"
    :lock-hud="
      combinedLoading ||
      Boolean(errorMsg) ||
      activeOverlay === 'switch-source' ||
      activeOverlay === 'download'
    "
    center-tap-mode="full-stage"
    :back-label="t('reader.backToBook')"
    :sheet-title="sheetTitle"
    :sheet-subtitle="sheetSubtitle"
    sheet-size="sm"
    :escape-to-exit="true"
    @back="handleBackToCatalog"
  >
    <template #header-controls>
      <Button variant="secondary" size="sm" v-if="readerCtx" :loading="savingShelf" :aria-label="globalT('pool.bindBtn')" :title="globalT('pool.bindBtn')" @click="handleSaveToShelf" class="px-2.5 sm:px-4"><component :is="LuBookMarked" v-if="!(savingShelf)" class="size-4 shrink-0" aria-hidden="true" /><span class="hidden sm:inline">{{ globalT('pool.bindBtn') }}</span></Button><Button variant="ghost" size="icon-sm" :title="t('reader.toc')" :aria-label="t('reader.toc')" @click="openOverlay('toc')" :class="(activeOverlay === 'toc') ? 'bg-accent text-accent-foreground' : ''"><component :is="LuList" class="size-4" aria-hidden="true" /></Button><Button v-if="bookInteractionKey" variant="ghost" size="icon-sm" :title="globalT('interactions.bookChapterComments')" :aria-label="globalT('interactions.bookChapterComments')" @click="openActiveChapterComments" :class="(activeOverlay === 'comments') ? 'bg-accent text-accent-foreground' : ''"><component :is="LuMessageSquare" class="size-4" aria-hidden="true" /></Button><Button variant="ghost" size="icon-sm" :title="tts.isActive.value ? t('reader.ttsStop') : t('reader.ttsStart')" v-if="tts.isAvailable.value" :aria-label="tts.isActive.value ? t('reader.ttsStop') : t('reader.ttsStart')" @click="toggleTts" :class="(tts.isActive.value) ? 'bg-accent text-accent-foreground' : ''"><component :is="tts.isActive.value ? LuVolumeX : LuVolume2" class="size-4" aria-hidden="true" /></Button><Button variant="ghost" size="icon-sm" :title="t('reader.typography')" :aria-label="t('reader.typography')" @click="openOverlay('typography')" :class="(activeOverlay === 'typography') ? 'bg-accent text-accent-foreground' : ''"><component :is="LuSlidersHorizontal" class="size-4" aria-hidden="true" /></Button><DropdownMenu><DropdownMenuTrigger as-child><Button variant="ghost" size="icon-sm" :title="t('detail.moreActions')" :aria-label="t('detail.moreActions')"><component :is="LuMoreVertical" class="size-4" aria-hidden="true" /></Button></DropdownMenuTrigger><DropdownMenuContent align="end" side="bottom"><DropdownMenuItem :disabled="loadingContent" @select="openChapter(activeIndex, true)"><component :is="LuRefreshCw" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('online.refreshChapter') }}</span></DropdownMenuItem><DropdownMenuItem @select="openOverlay('switch-source')"><component :is="LuRepeat" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('online.switchSource') }}</span></DropdownMenuItem><DropdownMenuItem @select="bookComments.toggleParagraphBadges()"><component :is="LuMessageSquare" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ bookComments.showParagraphBadges.value ? globalT('interactions.bookHideParagraphBadges') : globalT('interactions.bookShowParagraphBadges') }}</span></DropdownMenuItem><DropdownMenuItem @select="openOverlay('download')"><component :is="LuDownload" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('online.downloadPack') }}</span></DropdownMenuItem></DropdownMenuContent></DropdownMenu>
    </template><div class="flex h-full w-full flex-col overflow-hidden">
      <ReaderStatusToolbar
        v-if="readerCtx && !combinedLoading && !errorMsg"
        position="top"
        :status="liveStatus"
      /><div class="relative min-h-0 flex-1 overflow-hidden">
        <ContinuousTextArticle
          ref="articleRef"
          :chapters="loadedChapters"
          :active-pos="activeIndex"
          :total-chapters="chapters.length"
          :loading="combinedLoading"
          :loading-label="loadingToc ? t('reader.loadingToc') : t('reader.loadingContent')"
          :error-msg="errorMsg"
          :appending-next="appendingNext"
          :append-error="appendError"
          :has-prev="prevReadableIndex !== null"
          :has-next="nextAppendableIndex !== null"
          :prev-chapter-title="prevChapterTitle"
          :next-chapter-title="nextChapterTitle"
          show-toc-button
          show-switch-source-on-error
          :enable-paragraph-comments="Boolean(bookInteractionKey) && bookComments.showParagraphBadges.value"
          :paragraph-counts-by-pos="bookComments.paragraphCountsByPos.value"
          @scroll="handleContentScroll"
          @hide-hud="!activeOverlay && !combinedLoading && !errorMsg && (hudVisible = false)"
          @retry="handleRetryPrimary"
          @retry-append="appendNextChapter"
          @prev-chapter="prevReadableIndex !== null && openChapter(prevReadableIndex)"
          @next-chapter="nextAppendableIndex !== null && openChapter(nextAppendableIndex)"
          @open-toc="openOverlay('toc')"
          @switch-source="openOverlay('switch-source')"
          @open-paragraph-comments="handleOpenParagraphComments"
          @open-chapter-comments="handleOpenSectionChapterComments"
        />
      </div><div
        v-if="tts.isActive.value"
        class="pointer-events-none pl-[calc(var(--safe-area-left)+0.75rem)] pr-[calc(var(--safe-area-right)+0.75rem)]"
        :class="readerAppearance.hasBottomToolbar.value ? 'pb-2' : 'pb-[calc(var(--safe-area-bottom)+0.5rem)]'"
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
      </div><ReaderStatusToolbar
        v-if="readerCtx && !combinedLoading && !errorMsg"
        position="bottom"
        :status="liveStatus"
      />
    </div><template v-if="activeSheet === 'toc' || activeSheet === 'comments'" #sheet-header-actions>
      <Button v-if="activeSheet === 'toc'" variant="secondary" @click="openOverlay('switch-source')"><component :is="LuRepeat" class="size-4 shrink-0" aria-hidden="true" />{{ t('online.switchSource') }}</Button><Button v-else-if="activeSheet === 'comments'" variant="ghost" size="sm" @click="bookComments.toggleParagraphBadges()">{{ bookComments.showParagraphBadges.value ? globalT('interactions.bookHideParagraphBadges') : globalT('interactions.bookShowParagraphBadges') }}</Button>
    </template><template #sheet>
      <BookTocDrawer
        v-if="activeSheet === 'toc'"
        :items="tocItems"
        :active-href="activeTocHref"
        searchable
        @select="selectTocHref"
      /><BookTypographySheet v-else-if="activeSheet === 'typography'" /><CommentsPanel
        v-else-if="activeSheet === 'comments' && bookInteractionKey && bookComments.drawerTarget.value"
        media-kind="book"
        target-scope="online"
        :target-key="bookInteractionKey"
        :sub-key="bookComments.drawerTarget.value.subKey"
        :anchor-type="bookComments.drawerTarget.value.mode === 'paragraph' ? 'paragraph' : 'none'"
        :anchor-value="bookComments.drawerTarget.value.anchorValue"
        :quote-snippet="bookComments.drawerTarget.value.mode === 'paragraph' ? (bookComments.drawerTarget.value.paragraphText ?? '') : ''"
        :plugin-loader="bookComments.chapterPluginCommentsLoader.value"
        :plugin-source-name="readerCtx?.sourceName ?? ''"
        :active="activeSheet === 'comments'"
        compact
        @local-count-change="bookComments.handleLocalCountChange"
      />
    </template><template #overlay>
      <BookSourceSwitchDialog
        :open="activeOverlay === 'switch-source'"
        :book-title="readerCtx?.name || ''"
        :current-source-id="readerCtx?.sourceId"
        :current-book-url="readerCtx?.bookUrl"
        :switching-key="switchingKey"
        @close="closeOverlay"
        @select="(item) => handleSelectAltSource(item)"
      /><OnlineDownloadModal
        :open="activeOverlay === 'download'"
        :target="downloadTarget"
        @close="closeOverlay"
      />
    </template>
  </ImmersiveMediaTemplate></template>
