<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { ProgressIndicator, ProgressRoot } from 'reka-ui'
import { cn } from '@/lib/utils'

const props = withDefaults(
  defineProps<{
    modelValue?: number | null
    max?: number
    indeterminate?: boolean
    class?: HTMLAttributes['class']
  }>(),
  { modelValue: 0, max: 100, indeterminate: false },
)
</script>

<template>
  <ProgressRoot
    data-slot="progress"
    :model-value="indeterminate ? null : (modelValue ?? 0)"
    :max="max"
    :class="cn('bg-primary/20 relative h-1.5 w-full overflow-hidden rounded-full', props.class)"
  >
    <ProgressIndicator
      v-if="!indeterminate"
      data-slot="progress-indicator"
      class="bg-primary h-full w-full flex-1 transition-transform duration-200 ease-out"
      :style="{
        transform: `translateX(-${100 - Math.min(100, Math.max(0, ((modelValue ?? 0) / (max || 100)) * 100))}%)`,
      }"
    />
    <div
      v-else
      class="bg-primary h-full w-1/3 rounded-full animate-pulse"
    />
  </ProgressRoot>
</template>
