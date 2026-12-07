<script setup lang="ts">
import { computed } from 'vue'
import type { DanmakuMode, DanmakuSettings } from '@/api/interactions'

export interface ComicPageDanmakuBullet {
  id: string
  text: string
  color: string
  mode: DanmakuMode
}

const props = defineProps<{
  items: readonly ComicPageDanmakuBullet[]
  pageKey: string
  settings: DanmakuSettings
}>()

const visibleScrollItems = computed(() => {
  if (!props.settings.showScroll) return []
  const maxItems = props.settings.density === 'low' ? 8 : props.settings.density === 'high' ? 24 : 16
  return props.items.filter((i) => i.mode === 'scroll').slice(0, maxItems)
})

const visibleTopItems = computed(() => {
  if (!props.settings.showTop) return []
  return props.items.filter((i) => i.mode === 'top').slice(0, 4)
})

const visibleBottomItems = computed(() => {
  if (!props.settings.showBottom) return []
  return props.items.filter((i) => i.mode === 'bottom').slice(0, 4)
})

const trackCount = computed(() => {
  const ratio = Math.max(0.25, Math.min(1, props.settings.areaRatio || 0.45))
  return Math.max(3, Math.floor(ratio * 10))
})

function scrollTrackStyle(idx: number, bullet: ComicPageDanmakuBullet) {
  const lane = idx % trackCount.value
  const topPct = 7 + lane * (Math.max(0.25, props.settings.areaRatio) * 72 / Math.max(1, trackCount.value))
  const speedFactor = Math.max(0.6, Math.min(1.8, props.settings.speed || 1))
  const durationSecs = (9.5 + (idx % 3) * 1.4) / speedFactor
  const delaySecs = Math.floor(idx / trackCount.value) * 2.1 + (idx % trackCount.value) * 0.42
  return {
    top: `${topPct.toFixed(1)}%`,
    color: bullet.color || '#FFFFFF',
    fontSize: `${props.settings.fontSize}px`,
    opacity: String(props.settings.opacity),
    animationDuration: `${durationSecs.toFixed(2)}s`,
    animationDelay: `${delaySecs.toFixed(2)}s`,
  }
}

function pinnedStyle(bullet: ComicPageDanmakuBullet) {
  return {
    color: bullet.color || '#FFFFFF',
    fontSize: `${props.settings.fontSize}px`,
    opacity: String(props.settings.opacity),
  }
}
</script>

<template>
  <div
    v-if="settings.enabled && items.length > 0"
    :key="pageKey"
    class="pointer-events-none absolute top-[var(--safe-area-top)] right-[var(--safe-area-right)] bottom-[var(--safe-area-bottom)] left-[var(--safe-area-left)] z-10 overflow-hidden select-none"
    aria-hidden="true"
  >
    <!-- Top Pinned Page Notes -->
    <div
      v-if="visibleTopItems.length > 0"
      class="absolute inset-x-0 top-14 flex flex-col items-center gap-1.5 px-4"
    >
      <span
        v-for="item in visibleTopItems"
        :key="item.id"
        class="comic-dm-pinned max-w-[85vw] truncate rounded-full bg-black/55 px-3 py-0.5 font-semibold shadow-sm backdrop-blur-[2px]"
        :style="pinnedStyle(item)"
      >
        {{ item.text }}
      </span>
    </div>

    <!-- Scrolling Page Bullets (sweep once per page turn so artwork stays unobstructed) -->
    <span
      v-for="(item, idx) in visibleScrollItems"
      :key="item.id"
      class="comic-dm-scroll absolute left-full whitespace-nowrap rounded-full bg-black/45 px-2.5 py-0.5 font-semibold shadow-sm"
      :style="scrollTrackStyle(idx, item)"
    >
      {{ item.text }}
    </span>

    <!-- Bottom Pinned Page Notes -->
    <div
      v-if="visibleBottomItems.length > 0"
      class="absolute inset-x-0 bottom-16 flex flex-col items-center gap-1.5 px-4"
    >
      <span
        v-for="item in visibleBottomItems"
        :key="item.id"
        class="comic-dm-pinned max-w-[85vw] truncate rounded-full bg-black/55 px-3 py-0.5 font-semibold shadow-sm backdrop-blur-[2px]"
        :style="pinnedStyle(item)"
      >
        {{ item.text }}
      </span>
    </div>
  </div>
</template>

<style scoped>
.comic-dm-scroll {
  text-shadow: 0 1px 3px rgba(0, 0, 0, 0.85);
  will-change: transform;
  animation-name: comic-dm-fly;
  animation-timing-function: linear;
  animation-iteration-count: 1;
  animation-fill-mode: both;
}

.comic-dm-pinned {
  text-shadow: 0 1px 3px rgba(0, 0, 0, 0.85);
  animation: comic-dm-fade 5.5s ease-in-out 1 both;
}

@keyframes comic-dm-fly {
  0% {
    transform: translate3d(0, 0, 0);
  }
  100% {
    transform: translate3d(calc(-100vw - 110%), 0, 0);
  }
}

@keyframes comic-dm-fade {
  0% {
    opacity: 0;
  }
  10% {
    opacity: 1;
  }
  82% {
    opacity: 1;
  }
  100% {
    opacity: 0;
  }
}

@media (prefers-reduced-motion: reduce) {
  .comic-dm-scroll {
    left: 1rem;
    animation: comic-dm-fade 4.5s ease-in-out 1 both;
  }
}
</style>
