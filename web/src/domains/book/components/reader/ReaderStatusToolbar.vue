<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { useReaderAppearance } from '@/domains/book/composables/useReaderAppearance'
import type { ReaderLiveStatus } from '@/domains/book/readerSchemes'
import { formatProgressPercentValue } from '@/domains/book/utils/bookVm'
import type { ReaderToolbarConfig, ReaderToolbarWidget } from '@/types/api'

interface BatteryManagerLike extends EventTarget {
  level: number
  charging: boolean
}

interface NavigatorWithBattery extends Navigator {
  getBattery?: () => Promise<BatteryManagerLike>
}

const props = withDefaults(
  defineProps<{
    position: 'top' | 'bottom'
    status: ReaderLiveStatus
    /** Optional override toolbar config (e.g. for live preview in settings). */
    toolbarOverride?: ReaderToolbarConfig | null
    previewMode?: boolean
  }>(),
  {
    toolbarOverride: null,
    previewMode: false,
  },
)

const appearance = useReaderAppearance()

const timeText = ref('')
const batteryText = ref('')
let clockTimer: ReturnType<typeof setInterval> | null = null
let batteryRef: BatteryManagerLike | null = null

function updateClock(): void {
  const now = new Date()
  const hh = String(now.getHours()).padStart(2, '0')
  const mm = String(now.getMinutes()).padStart(2, '0')
  timeText.value = `${hh}:${mm}`
}

function updateBatteryFromManager(mgr: BatteryManagerLike): void {
  const pct = Math.round(Math.min(1, Math.max(0, mgr.level)) * 100)
  batteryText.value = mgr.charging ? `⚡${pct}%` : `${pct}%`
}

const onBatteryChange = (): void => {
  if (batteryRef) updateBatteryFromManager(batteryRef)
}

onMounted(() => {
  updateClock()
  clockTimer = setInterval(updateClock, 15_000)

  if (props.previewMode) {
    batteryText.value = '86%'
    return
  }

  if (typeof navigator !== 'undefined') {
    const nav = navigator as NavigatorWithBattery
    if (typeof nav.getBattery === 'function') {
      void nav
        .getBattery()
        .then((mgr) => {
          batteryRef = mgr
          updateBatteryFromManager(mgr)
          mgr.addEventListener('levelchange', onBatteryChange)
          mgr.addEventListener('chargingchange', onBatteryChange)
        })
        .catch(() => {})
    }
  }
})

onBeforeUnmount(() => {
  if (clockTimer !== null) {
    clearInterval(clockTimer)
    clockTimer = null
  }
  if (batteryRef) {
    batteryRef.removeEventListener('levelchange', onBatteryChange)
    batteryRef.removeEventListener('chargingchange', onBatteryChange)
    batteryRef = null
  }
})

const effectiveToolbar = computed<ReaderToolbarConfig>(
  () => props.toolbarOverride ?? appearance.toolbar.value,
)

const leftWidgets = computed<ReaderToolbarWidget[]>(() =>
  props.position === 'top' ? effectiveToolbar.value.top_left : effectiveToolbar.value.bottom_left,
)
const centerWidgets = computed<ReaderToolbarWidget[]>(() =>
  props.position === 'top'
    ? effectiveToolbar.value.top_center
    : effectiveToolbar.value.bottom_center,
)
const rightWidgets = computed<ReaderToolbarWidget[]>(() =>
  props.position === 'top' ? effectiveToolbar.value.top_right : effectiveToolbar.value.bottom_right,
)

const isVisible = computed<boolean>(
  () =>
    Boolean(effectiveToolbar.value.enabled) &&
    (leftWidgets.value.length > 0 ||
      centerWidgets.value.length > 0 ||
      rightWidgets.value.length > 0),
)

function renderWidgetText(widget: ReaderToolbarWidget): string {
  const s = props.status
  const cfg = effectiveToolbar.value
  switch (widget) {
    case 'time':
      return timeText.value
    case 'battery':
      return batteryText.value || (props.previewMode ? '86%' : '')
    case 'chapter_progress': {
      if (cfg.chapter_progress_mode === 'pages') {
        if (
          typeof s.chapterPage === 'number' &&
          typeof s.chapterTotalPages === 'number' &&
          s.chapterTotalPages > 0
        ) {
          return `${s.chapterPage}/${s.chapterTotalPages}`
        }
      }
      if (typeof s.chapterPercent === 'number' && Number.isFinite(s.chapterPercent)) {
        return `${Math.round(Math.min(100, Math.max(0, s.chapterPercent)))}%`
      }
      return ''
    }
    case 'book_progress': {
      if (cfg.book_progress_mode === 'chapters') {
        if (
          typeof s.chapterIndex === 'number' &&
          typeof s.totalChapters === 'number' &&
          s.totalChapters > 0
        ) {
          return `${Math.min(s.totalChapters, Math.max(1, s.chapterIndex + 1))}/${s.totalChapters}`
        }
      } else if (cfg.book_progress_mode === 'pages') {
        if (
          typeof s.bookPage === 'number' &&
          typeof s.bookTotalPages === 'number' &&
          s.bookTotalPages > 0
        ) {
          return `${s.bookPage}/${s.bookTotalPages}`
        }
      }
      if (typeof s.bookPercent === 'number' && Number.isFinite(s.bookPercent)) {
        return `${formatProgressPercentValue(s.bookPercent)}%`
      }
      return ''
    }
    case 'chapter_title':
      return s.chapterTitle?.trim() || ''
    case 'volume_title':
      return s.volumeTitle?.trim() || ''
    case 'book_title':
      return s.bookTitle?.trim() || ''
  }
}

interface RenderedToken {
  widget: ReaderToolbarWidget
  text: string
  shrinkable: boolean
}

function resolveTokens(widgets: readonly ReaderToolbarWidget[]): RenderedToken[] {
  const out: RenderedToken[] = []
  for (const w of widgets) {
    const text = renderWidgetText(w)
    if (!text) continue
    out.push({
      widget: w,
      text,
      shrinkable: w === 'chapter_title' || w === 'volume_title' || w === 'book_title',
    })
  }
  return out
}

const leftTokens = computed(() => resolveTokens(leftWidgets.value))
const centerTokens = computed(() => resolveTokens(centerWidgets.value))
const rightTokens = computed(() => resolveTokens(rightWidgets.value))

const barStyle = computed(() => {
  const cfg = effectiveToolbar.value
  const hasCustomColor = Boolean(cfg.color && cfg.color.trim())
  const color = cfg.color?.trim() || appearance.resolvedToolbarColor.value
  if (props.previewMode) {
    return {
      fontFamily: appearance.fontStack.value,
      fontSize: `${cfg.font_size || 12}px`,
      color,
      opacity: hasCustomColor ? '1' : '0.68',
    }
  }
  return {
    backgroundColor: appearance.resolvedBgColor.value,
    fontFamily: appearance.fontStack.value,
    fontSize: `${cfg.font_size || 12}px`,
    color,
    opacity: hasCustomColor ? '1' : '0.68',
    paddingTop: props.position === 'top' ? 'calc(var(--safe-area-top) + 4px)' : '4px',
    paddingBottom: props.position === 'bottom' ? 'calc(var(--safe-area-bottom) + 4px)' : '4px',
    paddingLeft: `calc(var(--safe-area-left) + ${appearance.marginLeftPx.value}px * var(--reader-inline-margin-scale, 1))`,
    paddingRight: `calc(var(--safe-area-right) + ${appearance.marginRightPx.value}px * var(--reader-inline-margin-scale, 1))`,
  }
})
</script>

<template>
  <div
    v-if="isVisible"
    :data-reader-status-bar="position"
    aria-hidden="true"
    class="pointer-events-none shrink-0 leading-tight tabular-nums select-none"
    :style="barStyle"
  >
    <div
      class="mx-auto grid w-full items-center gap-3"
      :class="
        centerTokens.length > 0
          ? 'grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)]'
          : 'grid-cols-[minmax(0,1fr)_minmax(0,auto)]'
      "
    >
      <!-- Left Slot -->
      <div class="flex min-w-0 items-center justify-start gap-2 overflow-hidden">
        <template v-for="(tok, idx) in leftTokens" :key="`l-${tok.widget}-${idx}`">
          <span v-if="idx > 0" class="shrink-0 opacity-45">·</span>
          <span :class="tok.shrinkable ? 'min-w-0 truncate' : 'shrink-0 whitespace-nowrap'">
            {{ tok.text }}
          </span>
        </template>
      </div>

      <!-- Center Slot -->
      <div
        v-if="centerTokens.length > 0"
        class="flex max-w-[45vw] min-w-0 items-center justify-center gap-2 overflow-hidden text-center"
      >
        <template v-for="(tok, idx) in centerTokens" :key="`c-${tok.widget}-${idx}`">
          <span v-if="idx > 0" class="shrink-0 opacity-45">·</span>
          <span :class="tok.shrinkable ? 'min-w-0 truncate' : 'shrink-0 whitespace-nowrap'">
            {{ tok.text }}
          </span>
        </template>
      </div>

      <!-- Right Slot -->
      <div class="flex min-w-0 items-center justify-end gap-2 overflow-hidden text-right">
        <template v-for="(tok, idx) in rightTokens" :key="`r-${tok.widget}-${idx}`">
          <span v-if="idx > 0" class="shrink-0 opacity-45">·</span>
          <span :class="tok.shrinkable ? 'min-w-0 truncate' : 'shrink-0 whitespace-nowrap'">
            {{ tok.text }}
          </span>
        </template>
      </div>
    </div>
  </div>
</template>
