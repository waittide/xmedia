<script setup lang="ts">
import { LuChevronDown } from 'vue-icons-plus/lu'

defineProps<{ label: string; summary?: string }>()
</script>

<template>
  <details class="group/options min-w-0 rounded-lg border bg-card text-card-foreground">
    <summary class="flex min-h-12 cursor-pointer list-none items-center gap-2 px-3 py-2 text-sm font-medium [&::-webkit-details-marker]:hidden">
      <span class="min-w-0 flex-1 wrap-anywhere">{{ label }}</span>
      <span v-if="summary" class="max-w-[48%] truncate text-xs font-normal text-muted-foreground">{{ summary }}</span>
      <LuChevronDown class="size-4 shrink-0 text-muted-foreground transition-transform group-open/options:rotate-180" aria-hidden="true" />
    </summary>
    <div class="min-w-0 space-y-3 px-3 pb-3">
      <slot />
    </div>
  </details>
</template>
