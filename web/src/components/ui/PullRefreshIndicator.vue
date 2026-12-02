<script setup lang="ts">
import { LuArrowDown } from 'vue-icons-plus/lu'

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
      height: pullDistance > 0 ? `${Math.min(44, Math.round(pullDistance))}px` : '0px',
      opacity: pullDistance > 0 ? Math.min(1, progress * 1.25) : 0,
      margin: '0px',
    }"
  >
    <div class="flex items-center justify-center py-1">
      <div
        class="flex h-7 w-7 items-center justify-center rounded-corner-full transition-colors duration-150"
        :class="
          ready
            ? 'bg-primary-container text-on-primary-container'
            : 'bg-surface-container-high text-on-surface-variant'
        "
      >
        <LuArrowDown
          class="h-3.5 w-3.5 transition-transform duration-150"
          :class="ready ? 'rotate-180' : ''"
        />
      </div>
    </div>
  </div>
</template>
