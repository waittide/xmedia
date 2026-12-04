<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import {
  LuChevronLeft,
  LuChevronRight,
  LuList,
  LuMessageSquare,
  LuRefreshCw,
  LuRepeat,
} from 'vue-icons-plus/lu'
import { MediaErrorState } from '@/components/domain'
import {
  Button,
  Skeleton,
} from '@/components/ui'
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
    enableParagraphComments?: boolean
    paragraphCountsByPos?: Record<number, Record<string, number>>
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
    enableParagraphComments: false,
    paragraphCountsByPos: () => ({}),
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
const { t: globalT } = useGlobalI18n()

function paragraphCommentCount(pos: number, idx: number): number {
  return props.paragraphCountsByPos?.[pos]?.[String(idx)] ?? 0
}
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

<template><div
    class="h-full w-full overflow-hidden transition-colors duration-150"
    :style="outerMarginStyle"
  >
    <div
      ref="scrollContainerRef"
      class="h-full w-full overflow-x-hidden overflow-y-auto pt-4 pb-8"
      :style="scrollAreaStyle"
      @scroll.passive="onContainerScroll"
    >
      <div class="mx-auto w-full max-w-4xl" :style="articleStyle">
      <!-- Primary Loading --><div
        v-if="loading"
        class="mx-auto flex max-w-2xl flex-col gap-4 py-12"
        aria-busy="true"
      >
        <Skeleton :style="{ width: '42%', height: '26px' }" /><div class="space-y-3 pt-2">
          <Skeleton :style="{ width: '100%', height: '16px' }" /><Skeleton :style="{ width: '96%', height: '16px' }" /><Skeleton :style="{ width: '92%', height: '16px' }" /><Skeleton :style="{ width: '84%', height: '16px' }" />
        </div><span class="text-xs pt-2 text-center text-muted-foreground">
          {{ loadingLabel || t('reader.loadingBook') }}
        </span>
      </div><!-- Primary Error --><MediaErrorState
        v-else-if="errorMsg"
        :title="t('reader.loadFailedTitle')"
        :message="errorMsg"
        :retry-label="t('reader.retry')"
        class="my-12"
        @retry="emit('retry')"
      >
        <template v-if="showSwitchSourceOnError" #action>
          <Button variant="secondary" @click="emit('switch-source')"><component :is="LuRepeat" class="size-4 shrink-0" aria-hidden="true" />{{ t('reader.trySwitchSource') }}</Button>
        </template>
      </MediaErrorState><!-- Continuous Chapter Sections --><article v-else-if="chapters.length > 0" class="pb-12">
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
              class="text-[11px] font-medium mb-1.5 inline-block rounded-full bg-current/10 px-2.5 py-0.5 opacity-80"
            >
              {{ item.volumeTitle }}
            </span><h1
              class="leading-snug font-semibold tracking-tight"
              :class="chapterTitlePadClass"
              :style="chapterTitleStyle"
            >
              {{ item.title }}
            </h1><Button variant="ghost" size="icon-sm" :title="t('reader.refetchChapter')" v-if="showChapterRefetch" :aria-label="t('reader.refetchChapter')" @click="emit('refetch-chapter', item.pos)" class="absolute top-1.5 opacity-35 transition-opacity hover:opacity-100 group-hover/ch:opacity-80" :class="appearance.chapterAlign.value === 'right' ? 'left-0' : 'right-0'"><component :is="LuRefreshCw" class="size-4" aria-hidden="true" /></Button>
          </header><div
            v-if="item.paragraphs.length > 0"
            class="select-text"
            :style="paragraphContainerStyle"
          >
            <p
              v-for="(para, idx) in item.paragraphs"
              :key="`p-${item.pos}-${idx}`"
              class="group/p break-words last:!mb-0"
              :style="paragraphItemStyle"
            >
              <span>{{ para }}</span><button
                v-if="enableParagraphComments"
                type="button"
                data-immersive-ignore
                style="text-indent: 0"
                :aria-label="
                  paragraphCommentCount(item.pos, idx) > 0
                    ? globalT('interactions.bookParagraphBadgeAria', {
                        count: paragraphCommentCount(item.pos, idx),
                      })
                    : globalT('interactions.bookParagraphAddAria')
                "
                :title="
                  paragraphCommentCount(item.pos, idx) > 0
                    ? globalT('interactions.bookParagraphBadgeAria', {
                        count: paragraphCommentCount(item.pos, idx),
                      })
                    : globalT('interactions.bookParagraphAddAria')
                "
                class="ml-1.5 inline-flex cursor-pointer items-center gap-0.5 align-middle select-none transition-opacity"
                :class="
                  paragraphCommentCount(item.pos, idx) > 0
                    ? 'rounded-full border border-current/25 bg-current/[0.08] px-1.5 py-0.5 font-sans text-[11px] leading-none font-medium tabular-nums opacity-80 hover:opacity-100'
                    : 'rounded-full p-0.5 opacity-18 hover:opacity-85 group-hover/p:opacity-55 focus-visible:opacity-100'
                "
                @click.stop="
                  emit('open-paragraph-comments', {
                    pos: item.pos,
                    chapterIndex: item.chapterIndex,
                    chapterTitle: item.title,
                    paragraphIndex: idx,
                    paragraphText: para,
                  })
                "
              >
                <LuMessageSquare class="size-2.5 shrink-0" aria-hidden="true" /><span
                  v-if="paragraphCommentCount(item.pos, idx) > 0"
                >
                  {{ paragraphCommentCount(item.pos, idx) }}
                </span>
              </button>
            </p>
            <div v-if="enableParagraphComments" class="mt-4 flex justify-end select-none" data-immersive-ignore>
              <button
                type="button"
                data-immersive-ignore
                class="inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-current/15 bg-current/[0.04] px-3 py-1 font-sans text-xs font-medium opacity-65 transition-opacity hover:opacity-100"
                @click.stop="
                  emit('open-chapter-comments', {
                    pos: item.pos,
                    chapterIndex: item.chapterIndex,
                    chapterTitle: item.title,
                  })
                "
              >
                <LuMessageSquare class="size-3.5 shrink-0" aria-hidden="true" /><span>{{ globalT('interactions.bookChapterComments') }}</span>
              </button>
            </div>
          </div><p
            v-else
            class="text-xs py-12 text-center text-muted-foreground"
          >
            {{ t('reader.emptyChapterContent') }}
          </p>
        </section><!-- Continuous Scroll Auto-Append Status --><div class="mt-10 flex flex-col items-center gap-3 text-xs text-muted-foreground">
          <div v-if="appendingNext" class="py-2 text-muted-foreground">
            <span>{{ t('reader.loadingNextChapter') }}</span>
          </div><div
            v-else-if="appendError"
            role="alert"
            class="flex flex-wrap items-center justify-center gap-2 rounded-md bg-destructive/15 px-4 py-2.5 text-destructive"
          >
            <span>{{ t('reader.appendErrorPrefix', { error: appendError }) }}</span><Button @click="emit('retry-append')">{{ t('reader.retry') }}</Button>
          </div><span v-else-if="!hasNext" class="py-1 opacity-75">
            {{ t('reader.endOfBook') }}
          </span>
        </div><!-- Chapter Navigation Footer (Two-Column Tonal Cards) --><div class="mt-8 border-t border-border/25 pt-6 select-none">
          <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <button
              type="button"
              :disabled="!hasPrev"
              class="flex min-h-16 flex-col justify-center gap-1 rounded-xl border border-border/25 bg-foreground/[0.04] px-4 py-3 text-left transition-colors hover:bg-foreground/[0.08] disabled:cursor-not-allowed disabled:opacity-40 cursor-pointer"
              @click="emit('prev-chapter')"
            >
              <span class="text-[11px] font-medium inline-flex items-center gap-1 font-medium text-primary">
                <LuChevronLeft class="h-3.5 w-3.5 shrink-0" aria-hidden="true" /><span>{{ t('reader.prevChapter') }}</span>
              </span><span
                v-if="prevChapterTitle"
                class="text-sm font-medium line-clamp-2 text-foreground"
              >
                {{ prevChapterTitle }}
              </span>
            </button><button
              type="button"
              :disabled="!hasNext || appendingNext"
              class="flex min-h-16 flex-col justify-center gap-1 rounded-xl border border-border/25 bg-foreground/[0.04] px-4 py-3 text-left sm:items-end sm:text-right transition-colors hover:bg-foreground/[0.08] disabled:cursor-not-allowed disabled:opacity-40 cursor-pointer"
              @click="emit('next-chapter')"
            >
              <span class="text-[11px] font-medium inline-flex items-center gap-1 font-medium text-primary">
                <span>{{ t('reader.nextChapter') }}</span><LuChevronRight class="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
              </span><span
                v-if="nextChapterTitle"
                class="text-sm font-medium line-clamp-2 text-foreground"
              >
                {{ nextChapterTitle }}
              </span>
            </button>
          </div><div
            v-if="showTocButton || totalChapters > 0"
            class="mt-3 flex items-center justify-center gap-3"
          >
            <Button variant="ghost" size="sm" v-if="showTocButton" @click="emit('open-toc')"><component :is="LuList" class="size-4 shrink-0" aria-hidden="true" />{{ t('reader.toc') }}</Button><span
              v-if="totalChapters > 0"
              class="text-[11px] font-medium tabular-nums text-muted-foreground"
            >
              {{ activePos + 1 }} / {{ totalChapters }}
            </span>
          </div>
        </div>
      </article>
      </div>
    </div>
  </div></template>
