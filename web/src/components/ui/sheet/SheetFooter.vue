<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { cn } from '@/lib/utils'
const props = defineProps<{ class?: HTMLAttributes['class'] }>()
</script>
<template>
  <div data-slot="sheet-footer" :class="cn('flex flex-wrap items-center justify-end gap-2 border-t border-border px-5 py-3 shrink-0 max-sm:[&>button]:min-h-10 max-sm:[&>button]:grow [&>button]:h-auto [&>button]:max-w-full [&>button]:whitespace-normal', props.class)">
    <slot />
  </div>
</template>
