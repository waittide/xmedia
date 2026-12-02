<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { RadioGroupRoot } from 'reka-ui'
import { cn } from '@/lib/utils'

const props = defineProps<{
  modelValue?: string
  disabled?: boolean
  name?: string
  class?: HTMLAttributes['class']
}>()

const emit = defineEmits<{
  (e: 'update:modelValue', value: string): void
}>()
</script>

<template>
  <RadioGroupRoot
    data-slot="radio-group"
    :model-value="modelValue"
    :disabled="disabled"
    :name="name"
    :class="cn('grid gap-2', props.class)"
    @update:model-value="(v) => emit('update:modelValue', String(v))"
  >
    <slot />
  </RadioGroupRoot>
</template>
