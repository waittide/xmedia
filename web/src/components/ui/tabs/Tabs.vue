<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { TabsRoot } from 'reka-ui'
import { cn } from '@/lib/utils'

const props = defineProps<{
  defaultValue?: string | number
  modelValue?: string | number
  orientation?: 'horizontal' | 'vertical'
  class?: HTMLAttributes['class']
}>()

const emit = defineEmits<{
  (e: 'update:modelValue', value: string): void
}>()
</script>

<template>
  <TabsRoot
    data-slot="tabs"
    :default-value="defaultValue"
    :model-value="modelValue"
    :orientation="orientation"
    :class="cn('flex flex-col gap-2', props.class)"
    @update:model-value="(val) => emit('update:modelValue', String(val))"
  >
    <slot />
  </TabsRoot>
</template>
