<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { CheckboxIndicator, CheckboxRoot } from 'reka-ui'
import { LuCheck, LuMinus } from 'vue-icons-plus/lu'
import { cn } from '@/lib/utils'

const props = defineProps<{
  modelValue?: boolean | 'indeterminate'
  disabled?: boolean
  id?: string
  name?: string
  ariaLabel?: string
  class?: HTMLAttributes['class']
}>()

const emit = defineEmits<{
  (e: 'update:modelValue', value: boolean): void
  (e: 'change', value: boolean): void
}>()
</script>

<template>
  <CheckboxRoot
    data-slot="checkbox"
    :id="id"
    :name="name"
    :model-value="modelValue ?? false"
    :disabled="disabled"
    :aria-label="ariaLabel"
    :class="
      cn(
        'peer border-input dark:bg-input/30 data-[state=checked]:bg-primary data-[state=checked]:text-primary-foreground data-[state=checked]:border-primary data-[state=indeterminate]:bg-primary data-[state=indeterminate]:text-primary-foreground data-[state=indeterminate]:border-primary focus-visible:border-ring focus-visible:ring-ring/50 size-4 shrink-0 rounded-[4px] border shadow-xs transition-shadow outline-none focus-visible:ring-[3px] disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer inline-flex items-center justify-center',
        props.class,
      )
    "
    @update:model-value="(val) => { const next = val === true; emit('update:modelValue', next); emit('change', next) }"
  >
    <CheckboxIndicator data-slot="checkbox-indicator" class="flex items-center justify-center text-current">
      <LuMinus v-if="modelValue === 'indeterminate'" class="size-3" />
      <LuCheck v-else class="size-3" />
    </CheckboxIndicator>
  </CheckboxRoot>
</template>
