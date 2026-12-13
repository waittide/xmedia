<script setup lang="ts">
import { Button } from '@/components/ui'

defineProps<{
  countLabel: string
  selectAllLabel: string
  invertLabel: string
  doneLabel: string
}>()
const emit = defineEmits<{
  selectAll: []
  invert: []
  done: []
}>()
</script>

<template>
  <div
    data-selection-bar
    class="sticky bottom-2 z-10 mx-auto mt-auto w-full max-w-2xl rounded-xl border bg-card/95 p-2 shadow-lg backdrop-blur-md"
  >
    <div class="flex flex-wrap items-center justify-between gap-1 pb-2">
      <span role="status" class="px-1 text-xs font-semibold tabular-nums">{{ countLabel }}</span>
      <div class="ml-auto flex flex-wrap items-center justify-end gap-1">
        <Button size="sm" variant="ghost" class="h-9 px-2" @click="emit('selectAll')">
          {{ selectAllLabel }}
        </Button>
        <Button size="sm" variant="ghost" class="h-9 px-2" @click="emit('invert')">
          {{ invertLabel }}
        </Button>
        <Button size="sm" class="h-9 px-2.5" @click="emit('done')">
          {{ doneLabel }}
        </Button>
      </div>
    </div>
    <div class="flex max-h-[24dvh] flex-wrap items-center gap-1.5 overflow-y-auto border-t pt-2 [&>button]:h-auto [&>button]:min-h-9 [&>button]:max-w-full [&>button]:grow [&>button]:whitespace-normal [&>button]:wrap-anywhere">
      <slot />
    </div>
  </div>
</template>
