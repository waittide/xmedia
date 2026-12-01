<script setup lang="ts">
import { computed, ref } from 'vue'
import {
  LuCheckCircle2,
  LuChevronLeft,
  LuChevronRight,
  LuList,
  LuRefreshCw,
  LuRepeat,
} from 'vue-icons-plus/lu'
import { MediaErrorState } from '@/components/domain'
import { MdButton, MdCircularProgress, MdIconButton } from '@/components/ui'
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
    cachedSummary?: string | null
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
    cachedSummary: null,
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

const chapterHeaderAlignClass = computed(() => {
  if (appearance.chapterAlign.value === 'center') return 'text-center items-center'
  if (appearance.chapterAlign.value === 'right') return 'text-right items-end'
  return 'text-left items-start'
})

const chapterBadgesAlignClass = computed(() => {
  if (appearance.chapterAlign.value === 'center') return 'justify-center'
  if (appearance.chapterAlign.value === 'right') return 'justify-end'
  return 'justify-start'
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
        class="flex flex-col items-center justify-center gap-3 py-24 text-on-surface-variant"
      >
        <MdCircularProgress indeterminate :size="32" :stroke-width="3" />
        <span class="text-body-small">{{ loadingLabel || t('reader.loadingBook') }}</span>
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
            class="flex items-start justify-between gap-3 rounded-corner-lg bg-on-surface/[0.04] px-4 py-3.5"
            :style="{ marginBottom: `${appearance.chapterSpacingPx.value}px` }"
          >
            <div class="flex min-w-0 flex-1 flex-col" :class="chapterHeaderAlignClass">
              <div
                class="flex flex-wrap items-center gap-2 text-label-medium text-primary"
                :class="chapterBadgesAlignClass"
              >
                <span
                  v-if="item.volumeTitle && appearance.chapterShowVolume.value"
                  class="rounded-corner-full bg-primary-container px-2.5 py-0.5 text-on-primary-container"
                >
                  {{ item.volumeTitle }}
                </span>
                <span v-if="totalChapters > 0" class="tabular-nums text-on-surface-variant">
                  {{
                    t('reader.chapterIndicator', {
                      current: item.pos + 1,
                      total: totalChapters,
                    })
                  }}
                </span>
                <span
                  v-if="cachedSummary"
                  class="inline-flex items-center gap-1 text-on-surface-variant"
                >
                  <LuCheckCircle2 class="h-3.5 w-3.5 text-primary" aria-hidden="true" />
                  <span>{{ cachedSummary }}</span>
                </span>
              </div>

              <h1
                class="mt-2 leading-snug tracking-tight"
                :style="chapterTitleStyle"
              >
                {{ item.title }}
              </h1>
            </div>

            <MdIconButton
              v-if="showChapterRefetch"
              variant="standard"
              size="sm"
              :icon="LuRefreshCw"
              :aria-label="t('reader.refetchChapter')"
              :tooltip="t('reader.refetchChapter')"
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
          <div v-if="appendingNext" class="flex items-center gap-2 py-2">
            <MdCircularProgress indeterminate :size="18" :stroke-width="2.5" />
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
