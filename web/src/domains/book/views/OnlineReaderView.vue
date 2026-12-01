<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import {
  LuBookMarked,
  LuDownload,
  LuList,
  LuMoreVertical,
  LuRefreshCw,
  LuRepeat,
  LuSlidersHorizontal,
  LuVolume2,
  LuVolumeX,
} from 'vue-icons-plus/lu'
import { ImmersiveMediaTemplate } from '@/components/domain'
import { MdButton, MdIconButton, MdMenu, MdMenuItem } from '@/components/ui'
import BookSourceSwitchDialog from '@/domains/book/components/BookSourceSwitchDialog.vue'
import OnlineDownloadModal from '@/domains/book/components/OnlineDownloadModal.vue'
import { useOnlineReader } from '@/domains/book/components/online-reader/useOnlineReader'
import BookTocDrawer from '@/domains/book/components/reader/BookTocDrawer.vue'
import BookTtsBar from '@/domains/book/components/reader/BookTtsBar.vue'
import BookTypographySheet from '@/domains/book/components/reader/BookTypographySheet.vue'
import ReaderStatusToolbar from '@/domains/book/components/reader/ReaderStatusToolbar.vue'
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

const activeSheet = computed<string | null>({
  get: () =>
    activeOverlay.value === 'toc' || activeOverlay.value === 'typography'
      ? activeOverlay.value
      : null,
  set: (val) => {
    if (val === 'toc' || val === 'typography') {
      activeOverlay.value = val
    } else if (activeOverlay.value === 'toc' || activeOverlay.value === 'typography') {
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
  return ''
})

const sheetSubtitle = computed(() =>
  activeSheet.value === 'typography' ? t('reader.typographySubtitle') : '',
)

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

<template>
  <ImmersiveMediaTemplate
    v-model:hud-visible="hudVisible"
    v-model:active-sheet="activeSheet"
    :title="readerCtx?.name || ''"
    :subtitle="headerSubtitle"
    stage-bg-class="bg-surface text-on-surface"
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
      <MdButton
        v-if="readerCtx"
        variant="tonal"
        size="sm"
        :icon="LuBookMarked"
        :loading="savingShelf"
        :aria-label="globalT('pool.bindBtn')"
        :title="globalT('pool.bindBtn')"
        class="px-2.5 sm:px-4"
        @click="handleSaveToShelf"
      >
        <span class="hidden sm:inline">{{ globalT('pool.bindBtn') }}</span>
      </MdButton>

      <MdIconButton
        size="sm"
        variant="standard"
        :selected="activeOverlay === 'toc'"
        :icon="LuList"
        :aria-label="t('reader.toc')"
        :tooltip="t('reader.toc')"
        @click="openOverlay('toc')"
      />

      <MdIconButton
        v-if="tts.isAvailable.value"
        size="sm"
        variant="standard"
        :selected="tts.isActive.value"
        :icon="tts.isActive.value ? LuVolumeX : LuVolume2"
        :aria-label="tts.isActive.value ? t('reader.ttsStop') : t('reader.ttsStart')"
        :tooltip="tts.isActive.value ? t('reader.ttsStop') : t('reader.ttsStart')"
        @click="toggleTts"
      />

      <MdIconButton
        size="sm"
        variant="standard"
        :selected="activeOverlay === 'typography'"
        :icon="LuSlidersHorizontal"
        :aria-label="t('reader.typography')"
        :tooltip="t('reader.typography')"
        @click="openOverlay('typography')"
      />

      <MdMenu placement="bottom-end" :aria-label="t('detail.moreActions')">
        <template #trigger="{ toggle, triggerAttrs }">
          <MdIconButton
            v-bind="triggerAttrs"
            size="sm"
            variant="standard"
            :icon="LuMoreVertical"
            :aria-label="t('detail.moreActions')"
            :tooltip="t('detail.moreActions')"
            @click="toggle"
          />
        </template>

        <MdMenuItem
          :icon="LuRefreshCw"
          :label="t('online.refreshChapter')"
          :disabled="loadingContent"
          @select="openChapter(activeIndex, true)"
        />
        <MdMenuItem
          :icon="LuRepeat"
          :label="t('online.switchSource')"
          @select="openOverlay('switch-source')"
        />
        <MdMenuItem
          :icon="LuDownload"
          :label="t('online.downloadPack')"
          @select="openOverlay('download')"
        />
      </MdMenu>
    </template>

    <div class="flex h-full w-full flex-col overflow-hidden">
      <ReaderStatusToolbar
        v-if="readerCtx && !combinedLoading && !errorMsg"
        position="top"
        :status="liveStatus"
      />
      <div class="relative min-h-0 flex-1 overflow-hidden">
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
          @scroll="handleContentScroll"
          @hide-hud="!activeOverlay && !combinedLoading && !errorMsg && (hudVisible = false)"
          @retry="handleRetryPrimary"
          @retry-append="appendNextChapter"
          @prev-chapter="prevReadableIndex !== null && openChapter(prevReadableIndex)"
          @next-chapter="nextAppendableIndex !== null && openChapter(nextAppendableIndex)"
          @open-toc="openOverlay('toc')"
          @switch-source="openOverlay('switch-source')"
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
      <ReaderStatusToolbar
        v-if="readerCtx && !combinedLoading && !errorMsg"
        position="bottom"
        :status="liveStatus"
      />
    </div>

    <template v-if="activeSheet === 'toc'" #sheet-header-actions>
      <MdButton variant="tonal" :icon="LuRepeat" @click="openOverlay('switch-source')">
        {{ t('online.switchSource') }}
      </MdButton>
    </template>

    <template #sheet>
      <BookTocDrawer
        v-if="activeSheet === 'toc'"
        :items="tocItems"
        :active-href="activeTocHref"
        searchable
        @select="selectTocHref"
      />

      <BookTypographySheet v-else-if="activeSheet === 'typography'" />
    </template>

    <template #overlay>
      <BookSourceSwitchDialog
        :open="activeOverlay === 'switch-source'"
        :book-title="readerCtx?.name || ''"
        :current-source-id="readerCtx?.sourceId"
        :current-book-url="readerCtx?.bookUrl"
        :switching-key="switchingKey"
        @close="closeOverlay"
        @select="(item) => handleSelectAltSource(item)"
      />

      <OnlineDownloadModal
        :open="activeOverlay === 'download'"
        :target="downloadTarget"
        @close="closeOverlay"
      />
    </template>
  </ImmersiveMediaTemplate>
</template>
