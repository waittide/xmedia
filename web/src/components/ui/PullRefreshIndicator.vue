<script setup lang="ts">
import { LuRefreshCw } from 'vue-icons-plus/lu'

defineProps<{
  pullDistance: number
  progress: number
  ready: boolean
  refreshing: boolean
}>()
</script>

<template>
  <div
    aria-hidden="true"
    class="pointer-events-none flex justify-center overflow-hidden transition-[height,opacity] duration-150 ease-standard"
    :style="{
      height: refreshing ? '44px' : pullDistance > 0 ? `${Math.min(56, Math.round(pullDistance))}px` : '0px',
      opacity: refreshing ? 1 : Math.min(1, progress * 1.3),
    }"
  >
    <div class="flex items-center justify-center py-1.5">
      <div
        class="flex h-9 w-9 items-center justify-center rounded-corner-full bg-surface-container-high text-primary shadow-elevation-1 transition-transform duration-150"
        :style="
          !refreshing
            ? { transform: `scale(${0.75 + progress * 0.25}) rotate(${Math.round(progress * 270)}deg)` }
            : undefined
        "
        :class="ready && !refreshing ? 'bg-primary-container text-on-primary-container' : ''"
      >
        <LuRefreshCw
          class="h-4 w-4"
          :class="refreshing ? 'animate-spin' : ''"
        />
      </div>
    </div>
  </div>
</template>
