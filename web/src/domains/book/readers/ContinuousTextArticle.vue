<script setup lang="ts">
import { computed, ref } from 'vue'
import {
  LuChevronLeft,
  LuChevronRight,
  LuList,
  LuRefreshCw,
  LuRepeat,
} from 'vue-icons-plus/lu'
import { MediaErrorState } from '@/components/domain'
import { MdButton, MdIconButton, MdSkeleton } from '@/components/ui'
import { useReaderAppearance } from '@/domains/book/composables/useReaderAppearance'
import { useBookI18n as useI18n } from '@/domains/book/i18n'
import type { ContinuousChapterSection } from './useContinuousChapterReader'

const props = withDefaults(
  defineProps<{
    chapters: readonly ContinuousChapterSection[]
    activePos: number
    totalChapters: number
    loading?: boolean
    loadingLabel?: string
    errorMsg?: string | null
    appendingNext?: boolean
    appendError?: string | null
    hasPrev?: boolean
    hasNext?: boolean
    prevChapterTitle?: string | null
    nextChapterTitle?: string | null
    showChapterRefetch?: boolean
    showSwitchSourceOnError?: boolean
    showTocButton?: boolean
  }>(),
  {
    loading: false,
    loadingLabel: '',
    errorMsg: null,
    appendingNext: false,
    appendError: null,
    hasPrev: false,
    hasNext: false,
    prevChapterTitle: null,
    nextChapterTitle: null,
    showChapterRefetch: false,
    showSwitchSourceOnError: false,
    showTocButton: false,
  },
)

const emit = defineEmits<{
  scroll: []
  'hide-hud': []
  retry: []
  'retry-append': []
  'prev-chapter': []
  'next-chapter': []
  'refetch-chapter': [pos: number]
  'open-toc': []
  'switch-source': []
}>()

const { t } = useI18n()
const appearance = useReaderAppearance()

const scrollContainerRef = ref<HTMLElement | null>(null)
let lastHudScrollTop = 0

function onContainerScroll(): void {
  emit('scroll')
  const el = scrollContainerRef.value
  if (!el) return
  const cur = el.scrollTop
  if (Math.abs(cur - lastHudScrollTop) > 48) {
    lastHudScrollTop = cur
    emit('hide-hud')
  }
}

const scrollAreaStyle = computed(() => ({
  paddingLeft: `calc(var(--safe-area-left) + ${appearance.marginLeftPx.value}px * var(--reader-inline-margin-scale, 1))`,
  paddingRight: `calc(var(--safe-area-right) + ${appearance.marginRightPx.value}px * var(--reader-inline-margin-scale, 1))`,
}))

const outerMarginStyle = computed(() => ({
  backgroundColor: appearance.resolvedBgColor.value,
  color: appearance.resolvedTextColor.value,
  paddingTop: appearance.hasTopToolbar.value
    ? `${appearance.marginTopPx.value}px`
    : `calc(var(--safe-area-top) + ${appearance.marginTopPx.value}px)`,
  paddingBottom: appearance.hasBottomToolbar.value
    ? `${appearance.marginBottomPx.value}px`
    : `calc(var(--safe-area-bottom) + ${appearance.marginBottomPx.value}px)`,
}))

const articleStyle = computed(() => ({
  fontFamily: appearance.fontStack.value,
}))

const paragraphContainerStyle = computed(() => ({
  fontSize: `${appearance.fontSizePx.value}px`,
  fontWeight: appearance.fontWeight.value,
  lineHeight: String(appearance.lineHeight.value),
  letterSpacing: `${appearance.letterSpacingEm.value}em`,
  textAlign: appearance.textAlign.value,
}))

const paragraphItemStyle = computed(() => ({
  textIndent: `${appearance.paragraphIndentEm.value}em`,
  marginBottom: `${appearance.paragraphSpacingPx.value}px`,
}))

const chapterTitleStyle = computed(() => ({
  fontSize: `${appearance.chapterFontSizePx.value}px`,
}))

const chapterTitlePadClass = computed(() => {
  if (!props.showChapterRefetch) return ''
  if (appearance.chapterAlign.value === 'center') return 'px-9'
  if (appearance.chapterAlign.value === 'right') return 'pl-9'
  return 'pr-9'
})

defineExpose({
  scrollContainerRef,
})
</script>

<template>
  <div
    class="h-full w-full overflow-hidden transition-colors duration-150 ease-standard"
    :style="outerMarginStyle"
  >
    <div
      ref="scrollContainerRef"
      class="h-full w-full overflow-x-hidden overflow-y-auto pt-4 pb-8"
      :style="scrollAreaStyle"
      @scroll.passive="onContainerScroll"
    >
      <div class="mx-auto w-full max-w-4xl" :style="articleStyle">
      <!-- Primary Loading -->
      <div
        v-if="loading"
        class="mx-auto flex max-w-2xl flex-col gap-4 py-12"
        aria-busy="true"
      >
        <MdSkeleton variant="text" width="42%" height="26px" />
        <div class="space-y-3 pt-2">
          <MdSkeleton variant="text" width="100%" height="16px" />
          <MdSkeleton variant="text" width="96%" height="16px" />
          <MdSkeleton variant="text" width="92%" height="16px" />
          <MdSkeleton variant="text" width="84%" height="16px" />
        </div>
        <span class="text-body-small pt-2 text-center text-on-surface-variant">
          {{ loadingLabel || t('reader.loadingBook') }}
        </span>
      </div>

      <!-- Primary Error -->
      <MediaErrorState
        v-else-if="errorMsg"
        :title="t('reader.loadFailedTitle')"
        :message="errorMsg"
        :retry-label="t('reader.retry')"
        class="my-12"
        @retry="emit('retry')"
      >
        <template v-if="showSwitchSourceOnError" #action>
          <MdButton variant="tonal" :icon="LuRepeat" @click="emit('switch-source')">
            {{ t('reader.trySwitchSource') }}
          </MdButton>
        </template>
      </MediaErrorState>

      <!-- Continuous Chapter Sections -->
      <article v-else-if="chapters.length > 0" class="pb-12">
        <section
          v-for="(item, itemIdx) in chapters"
          :key="`ch-${item.pos}-${item.chapterIndex}`"
          :data-chapter-pos="item.pos"
          :style="itemIdx > 0 ? { marginTop: `${Math.max(24, appearance.chapterSpacingPx.value * 2)}px` } : undefined"
          :class="itemIdx > 0 ? 'pt-4' : ''"
        >
          <header
            class="group/ch relative pt-2"
            :style="{
              textAlign: appearance.chapterAlign.value,
              marginBottom: `${appearance.chapterSpacingPx.value}px`,
            }"
          >
            <span
              v-if="item.volumeTitle && appearance.chapterShowVolume.value"
              class="text-label-small mb-1.5 inline-block rounded-corner-full bg-current/10 px-2.5 py-0.5 opacity-80"
            >
              {{ item.volumeTitle }}
            </span>

            <h1
              class="leading-snug font-semibold tracking-tight"
              :class="chapterTitlePadClass"
              :style="chapterTitleStyle"
            >
              {{ item.title }}
            </h1>

            <MdIconButton
              v-if="showChapterRefetch"
              variant="standard"
              size="sm"
              :icon="LuRefreshCw"
              :aria-label="t('reader.refetchChapter')"
              :tooltip="t('reader.refetchChapter')"
              class="absolute top-1.5 opacity-35 transition-opacity hover:opacity-100 group-hover/ch:opacity-80"
              :class="appearance.chapterAlign.value === 'right' ? 'left-0' : 'right-0'"
              @click="emit('refetch-chapter', item.pos)"
            />
          </header>

          <div
            v-if="item.paragraphs.length > 0"
            class="select-text"
            :style="paragraphContainerStyle"
          >
            <p
              v-for="(para, idx) in item.paragraphs"
              :key="`p-${item.pos}-${idx}`"
              class="break-words last:!mb-0"
              :style="paragraphItemStyle"
            >
              {{ para }}
            </p>
          </div>

          <p
            v-else
            class="text-body-small py-12 text-center text-on-surface-variant"
          >
            {{ t('reader.emptyChapterContent') }}
          </p>
        </section>

        <!-- Continuous Scroll Auto-Append Status -->
        <div class="mt-10 flex flex-col items-center gap-3 text-body-small text-on-surface-variant">
          <div v-if="appendingNext" class="py-2 text-on-surface-variant">
            <span>{{ t('reader.loadingNextChapter') }}</span>
          </div>

          <div
            v-else-if="appendError"
            role="alert"
            class="flex flex-wrap items-center justify-center gap-2 rounded-corner-md bg-error-container px-4 py-2.5 text-on-error-container"
          >
            <span>{{ t('reader.appendErrorPrefix', { error: appendError }) }}</span>
            <MdButton variant="filled" @click="emit('retry-append')">
              {{ t('reader.retry') }}
            </MdButton>
          </div>

          <span v-else-if="!hasNext" class="py-1 opacity-75">
            {{ t('reader.endOfBook') }}
          </span>
        </div>

        <!-- Chapter Navigation Footer (Two-Column Tonal Cards) -->
        <div class="mt-8 border-t border-outline-variant/25 pt-6 select-none">
          <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <button
              type="button"
              :disabled="!hasPrev"
              class="md-state flex min-h-16 flex-col justify-center gap-1 rounded-corner-lg-increased border border-outline-variant/25 bg-on-surface/[0.04] px-4 py-3 text-left transition-colors hover:bg-on-surface/[0.08] disabled:cursor-not-allowed disabled:opacity-40 cursor-pointer"
              @click="emit('prev-chapter')"
            >
              <span class="text-label-small inline-flex items-center gap-1 font-medium text-primary">
                <LuChevronLeft class="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                <span>{{ t('reader.prevChapter') }}</span>
              </span>
              <span
                v-if="prevChapterTitle"
                class="text-title-small line-clamp-2 text-on-surface"
              >
                {{ prevChapterTitle }}
              </span>
            </button>

            <button
              type="button"
              :disabled="!hasNext || appendingNext"
              class="md-state flex min-h-16 flex-col justify-center gap-1 rounded-corner-lg-increased border border-outline-variant/25 bg-on-surface/[0.04] px-4 py-3 text-left sm:items-end sm:text-right transition-colors hover:bg-on-surface/[0.08] disabled:cursor-not-allowed disabled:opacity-40 cursor-pointer"
              @click="emit('next-chapter')"
            >
              <span class="text-label-small inline-flex items-center gap-1 font-medium text-primary">
                <span>{{ t('reader.nextChapter') }}</span>
                <LuChevronRight class="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
              </span>
              <span
                v-if="nextChapterTitle"
                class="text-title-small line-clamp-2 text-on-surface"
              >
                {{ nextChapterTitle }}
              </span>
            </button>
          </div>

          <div
            v-if="showTocButton || totalChapters > 0"
            class="mt-3 flex items-center justify-center gap-3"
          >
            <MdButton
              v-if="showTocButton"
              variant="text"
              size="sm"
              :icon="LuList"
              @click="emit('open-toc')"
            >
              {{ t('reader.toc') }}
            </MdButton>
            <span
              v-if="totalChapters > 0"
              class="text-label-small tabular-nums text-on-surface-variant"
            >
              {{ activePos + 1 }} / {{ totalChapters }}
            </span>
          </div>
        </div>
      </article>
      </div>
    </div>
  </div>
</template>
