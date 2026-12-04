<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { DanmakuSettings, UnifiedDanmakuItem } from '@/api/interactions'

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

interface ActiveBullet {
  id: string
  text: string
  color: string
  mode: 'scroll' | 'top' | 'bottom'
  lane: number
  x: number
  y: number
  width: number
  speedPxPerSec: number
  remainingSec: number
  isSelf: boolean
}

const containerRef = ref<HTMLElement | null>(null)
const canvasRef = ref<HTMLCanvasElement | null>(null)

let rafId: number | null = null
let resizeObserver: ResizeObserver | null = null
let widthCss = 0
let heightCss = 0
let dpr = 1
let lastFrameTs = 0
let lastSyncedMediaMs = -1
let nextIndex = 0
let sortedItems: UnifiedDanmakuItem[] = []
let activeBullets: ActiveBullet[] = []

function densityCap(density: DanmakuSettings['density']): number {
  if (density === 'low') return 24
  if (density === 'high') return 90
  return 52
}

function binarySearchStart(list: UnifiedDanmakuItem[], targetMs: number): number {
  let lo = 0
  let hi = list.length
  while (lo < hi) {
    const mid = (lo + hi) >>> 1
    if (list[mid]!.timeMs < targetMs) {
      lo = mid + 1
    } else {
      hi = mid
    }
  }
  return lo
}

function rebuildSortedItems(): void {
  sortedItems = [...props.items].sort((a, b) => a.timeMs - b.timeMs)
  resetTimeline(props.currentTimeSecs * 1000)
}

function resetTimeline(nowMs: number): void {
  activeBullets = []
  lastSyncedMediaMs = nowMs
  nextIndex = binarySearchStart(sortedItems, Math.max(0, nowMs - 250))
  clearCanvas()
}

function clearCanvas(): void {
  const canvas = canvasRef.value
  if (!canvas) return
  const ctx = canvas.getContext('2d')
  if (!ctx) return
  ctx.clearRect(0, 0, canvas.width, canvas.height)
}

function syncCanvasSize(): void {
  const container = containerRef.value
  const canvas = canvasRef.value
  if (!container || !canvas) return
  const rect = container.getBoundingClientRect()
  widthCss = Math.max(1, Math.floor(rect.width))
  heightCss = Math.max(1, Math.floor(rect.height))
  dpr = Math.min(window.devicePixelRatio || 1, 2)
  canvas.width = Math.floor(widthCss * dpr)
  canvas.height = Math.floor(heightCss * dpr)
}

function pickScrollLane(
  laneCount: number,
  bulletWidth: number,
  bulletSpeed: number,
): number | null {
  for (let lane = 0; lane < laneCount; lane++) {
    let blocked = false
    for (const b of activeBullets) {
      if (b.mode !== 'scroll' || b.lane !== lane) continue
      const rightEdge = b.x + b.width + 24
      if (rightEdge > widthCss) {
        blocked = true
        break
      }
      // Prevent faster trailing bullet from catching up before the lead bullet exits.
      if (bulletSpeed > b.speedPxPerSec) {
        const timeLeadExit = Math.max(0, (b.x + b.width) / Math.max(1, b.speedPxPerSec))
        const catchupDist = (bulletSpeed - b.speedPxPerSec) * timeLeadExit
        const currentGap = widthCss - rightEdge
        if (catchupDist >= currentGap) {
          blocked = true
          break
        }
      }
    }
    if (!blocked) return lane
  }
  void bulletWidth
  return null
}

function pickStaticLane(mode: 'top' | 'bottom', laneCount: number): number | null {
  const used = new Set<number>()
  for (const b of activeBullets) {
    if (b.mode === mode) used.add(b.lane)
  }
  for (let lane = 0; lane < laneCount; lane++) {
    if (!used.has(lane)) return lane
  }
  return null
}

function spawnBullet(
  ctx: CanvasRenderingContext2D,
  item: UnifiedDanmakuItem,
  isSelf = false,
): void {
  const s = props.settings
  if (!isSelf) {
    if (item.mode === 'scroll' && !s.showScroll) return
    if (item.mode === 'top' && !s.showTop) return
    if (item.mode === 'bottom' && !s.showBottom) return
    if (activeBullets.length >= densityCap(s.density)) return
  }

  const fontSize = Math.round(s.fontSize)
  const lineHeight = Math.round(fontSize * 1.38)
  const usableHeight = Math.max(lineHeight, Math.floor(heightCss * s.areaRatio))
  const laneCount = Math.max(1, Math.floor(usableHeight / lineHeight))

  ctx.font = `600 ${fontSize}px system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif`
  const textWidth = Math.ceil(ctx.measureText(item.text).width)

  if (item.mode === 'scroll') {
    const baseDurationSec = Math.max(4.5, Math.min(11, (widthCss + textWidth) / 145))
    const speedPxPerSec =
      ((widthCss + textWidth) / baseDurationSec) * s.speed * Math.max(0.5, props.playbackRate)
    let lane = pickScrollLane(laneCount, textWidth, speedPxPerSec)
    if (lane === null) {
      if (!isSelf) return
      lane = 0
    }
    activeBullets.push({
      id: item.id,
      text: item.text,
      color: item.color || '#FFFFFF',
      mode: 'scroll',
      lane,
      x: widthCss + 6,
      y: 12 + lane * lineHeight + fontSize,
      width: textWidth,
      speedPxPerSec,
      remainingSec: 20,
      isSelf,
    })
  } else {
    let lane = pickStaticLane(item.mode, Math.max(1, Math.min(laneCount, 6)))
    if (lane === null) {
      if (!isSelf) return
      lane = 0
    }
    const y =
      item.mode === 'top'
        ? 12 + lane * lineHeight + fontSize
        : heightCss - 16 - lane * lineHeight
    activeBullets.push({
      id: item.id,
      text: item.text,
      color: item.color || '#FFFFFF',
      mode: item.mode,
      lane,
      x: Math.max(8, Math.round((widthCss - textWidth) / 2)),
      y,
      width: textWidth,
      speedPxPerSec: 0,
      remainingSec: 4.0,
      isSelf,
    })
  }
}

function renderFrame(ts: number): void {
  rafId = window.requestAnimationFrame(renderFrame)
  const canvas = canvasRef.value
  if (!canvas || widthCss <= 1 || heightCss <= 1) return

  if (!props.settings.enabled) {
    if (activeBullets.length > 0) {
      activeBullets = []
      clearCanvas()
    }
    lastFrameTs = ts
    return
  }

  const dtSec = lastFrameTs > 0 ? Math.min(0.1, Math.max(0, (ts - lastFrameTs) / 1000)) : 0
  lastFrameTs = ts

  const ctx = canvas.getContext('2d')
  if (!ctx) return

  const nowMs = Math.max(0, props.currentTimeSecs * 1000)

  // Detect seek jumps (backward or large forward jump) and resync without bursting.
  if (
    lastSyncedMediaMs < 0 ||
    nowMs < lastSyncedMediaMs - 500 ||
    nowMs > lastSyncedMediaMs + 2500
  ) {
    resetTimeline(nowMs)
  } else if (props.isPlaying) {
    const windowStart = nowMs - 450
    while (nextIndex < sortedItems.length && sortedItems[nextIndex]!.timeMs <= nowMs) {
      const candidate = sortedItems[nextIndex]!
      nextIndex += 1
      if (candidate.timeMs >= windowStart) {
        spawnBullet(ctx, candidate, false)
      }
    }
    lastSyncedMediaMs = nowMs
  }

  // Advance bullet positions when playing.
  if (props.isPlaying && dtSec > 0) {
    const nextActive: ActiveBullet[] = []
    for (const b of activeBullets) {
      if (b.mode === 'scroll') {
        b.x -= b.speedPxPerSec * dtSec
        if (b.x + b.width > -12) {
          nextActive.push(b)
        }
      } else {
        b.remainingSec -= dtSec
        if (b.remainingSec > 0) {
          nextActive.push(b)
        }
      }
    }
    activeBullets = nextActive
  }

  // Draw frame.
  ctx.save()
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
  ctx.clearRect(0, 0, widthCss, heightCss)

  if (activeBullets.length > 0) {
    const fontSize = Math.round(props.settings.fontSize)
    ctx.globalAlpha = props.settings.opacity
    ctx.font = `600 ${fontSize}px system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif`
    ctx.textBaseline = 'alphabetic'
    ctx.lineJoin = 'round'
    ctx.lineWidth = Math.max(2, Math.round(fontSize * 0.14))
    ctx.strokeStyle = 'rgba(0, 0, 0, 0.72)'

    for (const b of activeBullets) {
      if (b.isSelf) {
        ctx.save()
        ctx.strokeStyle = 'rgba(255, 255, 255, 0.85)'
        ctx.lineWidth = 1.5
        ctx.strokeRect(b.x - 6, b.y - fontSize + 1, b.width + 12, Math.round(fontSize * 1.24))
        ctx.restore()
      }
      ctx.strokeText(b.text, b.x, b.y)
      ctx.fillStyle = b.color
      ctx.fillText(b.text, b.x, b.y)
    }
  }
  ctx.restore()
}

function inject(item: UnifiedDanmakuItem): void {
  if (!props.settings.enabled) return
  const canvas = canvasRef.value
  if (!canvas) return
  const ctx = canvas.getContext('2d')
  if (!ctx) return
  spawnBullet(ctx, item, true)
}

watch(() => props.items, rebuildSortedItems, { deep: false })
watch(
  () => props.settings.enabled,
  (enabled) => {
    if (enabled) {
      resetTimeline(props.currentTimeSecs * 1000)
    } else {
      activeBullets = []
      clearCanvas()
    }
  },
)

onMounted(() => {
  syncCanvasSize()
  rebuildSortedItems()
  if (typeof ResizeObserver !== 'undefined' && containerRef.value) {
    resizeObserver = new ResizeObserver(() => {
      syncCanvasSize()
    })
    resizeObserver.observe(containerRef.value)
  }
  rafId = window.requestAnimationFrame(renderFrame)
})

onBeforeUnmount(() => {
  if (rafId !== null) {
    window.cancelAnimationFrame(rafId)
    rafId = null
  }
  resizeObserver?.disconnect()
  resizeObserver = null
})

defineExpose({ inject, resetTimeline })
</script>

<template>
  <div
    ref="containerRef"
    class="pointer-events-none absolute inset-0 z-[5] overflow-hidden select-none"
    aria-hidden="true"
  >
    <canvas ref="canvasRef" class="block h-full w-full" />
  </div>
</template>
