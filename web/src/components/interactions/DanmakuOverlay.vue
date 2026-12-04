<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { DanmakuSettings, UnifiedDanmakuItem } from '@/api/interactions'
import { DanmakuEngine } from './danmakuEngine'

const props = withDefaults(
  defineProps<{
    items: UnifiedDanmakuItem[]
    currentTimeSecs: number
    isPlaying: boolean
    playbackRate?: number
    settings: DanmakuSettings
  }>(),
  {
    playbackRate: 1,
  },
)

const containerRef = ref<HTMLElement | null>(null)
const canvasRef = ref<HTMLCanvasElement | null>(null)
let engine: DanmakuEngine | null = null
let resizeObserver: ResizeObserver | null = null

function syncSize(): void {
  const el = containerRef.value
  if (!el || !engine) return
  const rect = el.getBoundingClientRect()
  engine.resize(rect.width, rect.height)
}

function inject(item: UnifiedDanmakuItem): void {
  engine?.inject(item)
}

watch(() => props.items, (items) => engine?.setItems(items), { deep: false })
watch(() => props.settings, (s) => engine?.setSettings(s), { deep: true })
watch(
  () => [props.isPlaying, props.playbackRate] as const,
  ([playing, rate]) => engine?.setPlaybackState(playing, rate),
)
watch(
  () => props.currentTimeSecs,
  (secs) => engine?.syncMediaTime(secs),
)

onMounted(() => {
  if (!canvasRef.value) return
  engine = new DanmakuEngine(canvasRef.value, props.settings)
  syncSize()
  engine.setPlaybackState(props.isPlaying, props.playbackRate)
  engine.syncMediaTime(props.currentTimeSecs)
  engine.setItems(props.items)

  if (typeof ResizeObserver !== 'undefined' && containerRef.value) {
    resizeObserver = new ResizeObserver(syncSize)
    resizeObserver.observe(containerRef.value)
  }
})

onBeforeUnmount(() => {
  resizeObserver?.disconnect()
  resizeObserver = null
  engine?.destroy()
  engine = null
})

defineExpose({ inject })
</script>

<template>
  <div
    ref="containerRef"
    class="pointer-events-none absolute inset-0 z-10 overflow-hidden select-none"
    aria-hidden="true"
  >
    <canvas ref="canvasRef" class="block h-full w-full" />
  </div>
</template>
