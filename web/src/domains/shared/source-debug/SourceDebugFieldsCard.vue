<script setup lang="ts">
import type { SourceDebugFieldRow } from './useSourceDebugHelpers'

defineProps<{
  fields: readonly SourceDebugFieldRow[]
  emptyLabel: string
}>()
</script>

<template><div class="space-y-1.5 rounded-lg bg-card p-2">
    <div
      v-for="field in fields"
      :key="field.label"
      class="grid grid-cols-1 gap-1 rounded-md bg-muted px-3.5 py-2.5 sm:grid-cols-[11rem_1fr] sm:gap-3"
    >
      <div class="font-mono text-xs font-medium text-muted-foreground">
        {{ field.label }}
      </div><div
        class="min-w-0 text-xs"
        :class="[ field.value ? 'text-foreground' : 'italic text-muted-foreground/65', field.mono ? 'break-all font-mono' : '', field.multiline ? 'leading-relaxed whitespace-pre-wrap' : 'break-words', ]"
      >
        {{ field.value || emptyLabel }}
      </div>
    </div>
  </div></template>
