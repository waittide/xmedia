<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { LuMic2, LuRotateCw } from 'vue-icons-plus/lu'
import {
  Button,
} from '@/components/ui'
import { useMusicI18n as useI18n } from '../i18n'
import { usePlayerStore } from '../player'

const props = defineProps<{
  showTranslation: boolean
  active: boolean
}>()

const { t } = useI18n()
const playerStore = usePlayerStore()

const lyricsContainerRef = ref<HTMLDivElement | null>(null)
const lineRefs = ref<(HTMLButtonElement | null)[]>([])
const autoScrollPaused = ref(false)
let autoScrollTimer: ReturnType<typeof setTimeout> | null = null

function clearAutoScrollPause(): void {
  autoScrollPaused.value = false
  if (autoScrollTimer) {
    clearTimeout(autoScrollTimer)
    autoScrollTimer = null
  }
}

function pauseAutoScroll(): void {
  autoScrollPaused.value = true
  if (autoScrollTimer) clearTimeout(autoScrollTimer)
  autoScrollTimer = setTimeout(() => {
    autoScrollPaused.value = false
    autoScrollTimer = null
  }, 4000)
}

function setLineRef(el: unknown, idx: number): void {
  lineRefs.value[idx] = el instanceof HTMLButtonElement ? el : null
}

const matchedTranslations = computed<Array<string | null>>(() => {
  const primary = playerStore.lyrics
  const translated = playerStore.translatedLyrics
  if (!primary?.synced || !translated?.lines.length) {
    return []
  }
  const tLines = translated.lines
  return primary.lines.map((line) => {
    let best: string | null = null
    let bestDiff = 450
    for (const candidate of tLines) {
      const diff = Math.abs(candidate.start_ms - line.start_ms)
      if (diff <= bestDiff && candidate.text.trim()) {
        bestDiff = diff
        best = candidate.text.trim()
      }
    }
    return best
  })
})

async function scrollToActiveLyric(behavior: ScrollBehavior = 'smooth'): Promise<void> {
  if (typeof document !== 'undefined' && document.hidden) return
  const activeIdx = playerStore.activeLyricIndex
  if (!props.active || activeIdx < 0 || autoScrollPaused.value) return
  await nextTick()
  if (typeof document !== 'undefined' && document.hidden) return
  const container = lyricsContainerRef.value
  const targetEl = lineRefs.value[activeIdx]
  if (!container || !targetEl) return
  const containerRect = container.getBoundingClientRect()
  const targetRect = targetEl.getBoundingClientRect()
  const nextScrollTop =
    container.scrollTop +
    (targetRect.top - containerRect.top) -
    container.clientHeight / 2 +
    targetRect.height / 2
  container.scrollTo({
    top: Math.max(0, nextScrollTop),
    behavior,
  })
}

watch(
  () => [playerStore.currentTrack?.id, playerStore.lyrics] as const,
  () => {
    lineRefs.value = []
    clearAutoScrollPause()
    if (lyricsContainerRef.value) {
      lyricsContainerRef.value.scrollTop = 0
    }
  },
)

watch(
  () => [playerStore.activeLyricIndex, props.active, playerStore.lyrics] as const,
  ([activeIdx, isActive]) => {
    if (!isActive || activeIdx < 0) return
    void scrollToActiveLyric('smooth')
  },
)

function handleLyricLineClick(startMs: number): void {
  clearAutoScrollPause()
  playerStore.seekTo(startMs / 1000)
}

onBeforeUnmount(clearAutoScrollPause)
</script>

<template><div
    ref="lyricsContainerRef"
    class="lyrics-feather min-h-0 flex-1 overflow-y-auto px-1 py-12 sm:px-4"
    @wheel.passive="pauseAutoScroll"
    @touchstart.passive="pauseAutoScroll"
  >
    <div
      v-if="playerStore.lyricsLoading"
      class="text-sm flex h-full items-center justify-center text-muted-foreground"
    >
      {{ t('common.loading') }}
    </div><!-- Synced Interactive Lyrics (MUST stay <button> for T1-F15-03) --><div
      v-else-if="
        playerStore.lyrics &&
        playerStore.lyrics.synced &&
        playerStore.lyrics.lines.length > 0
      "
      class="space-y-4 py-16"
    >
      <button
        v-for="(line, idx) in playerStore.lyrics.lines"
        :key="`${line.start_ms}-${idx}`"
        :ref="(el) => setLineRef(el, idx)"
        type="button"
        class="block w-full origin-left cursor-pointer rounded-md px-3 py-2 text-left transition-all duration-200 hover:bg-foreground/5 focus-visible:outline-2 focus-visible:outline-secondary"
        :class="idx === playerStore.activeLyricIndex ? 'scale-[1.03] text-xl font-semibold tracking-tight text-foreground sm:text-2xl font-semibold tracking-tight' : 'text-base font-semibold text-muted-foreground/80 hover:text-foreground sm:text-lg font-semibold'"
        @click="handleLyricLineClick(line.start_ms)"
      >
        <span class="block leading-snug">{{ line.text || '♪' }}</span><span
          v-if="showTranslation && matchedTranslations[idx]"
          class="mt-1 block text-sm leading-snug"
          :class="idx === playerStore.activeLyricIndex ? 'text-muted-foreground' : 'text-muted-foreground/75'"
        >
          {{ matchedTranslations[idx] }}
        </span>
      </button>
    </div><div
      v-else-if="playerStore.lyrics && playerStore.lyrics.plain_text"
      class="text-sm font-medium space-y-6 py-8 leading-loose whitespace-pre-line text-foreground/90"
    >
      <p>{{ playerStore.lyrics.plain_text }}</p><p
        v-if="showTranslation && playerStore.translatedLyrics?.plain_text"
        class="text-sm rounded-lg bg-card/60 p-4 text-muted-foreground"
      >
        {{ playerStore.translatedLyrics.plain_text }}
      </p>
    </div><div
      v-else
      class="text-sm flex h-full flex-col items-center justify-center gap-3 text-center text-muted-foreground"
    >
      <LuMic2 class="h-8 w-8 opacity-40" aria-hidden="true" /><p>{{ t('player.noLyrics') }}</p><Button variant="secondary" size="sm" v-if="playerStore.currentTrack" @click="playerStore.refreshCurrentLyrics()"><component :is="LuRotateCw" class="size-4 shrink-0" aria-hidden="true" />{{ t('player.matchOnlineLyricsBtn') }}</Button>
    </div>
  </div></template>

<style scoped>
.lyrics-feather {
  mask-image: linear-gradient(
    to bottom,
    transparent 0%,
    var(--md-sys-color-scrim) 10%,
    var(--md-sys-color-scrim) 90%,
    transparent 100%
  );
  -webkit-mask-image: linear-gradient(
    to bottom,
    transparent 0%,
    var(--md-sys-color-scrim) 10%,
    var(--md-sys-color-scrim) 90%,
    transparent 100%
  );
}
</style>
