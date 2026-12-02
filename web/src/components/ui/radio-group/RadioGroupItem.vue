<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { RadioGroupIndicator, RadioGroupItem } from 'reka-ui'
import { LuCircle } from 'vue-icons-plus/lu'
import { cn } from '@/lib/utils'

const props = defineProps<{
  value: string
  disabled?: boolean
  id?: string
  class?: HTMLAttributes['class']
}>()
</script>

<template>
  <RadioGroupItem
    data-slot="radio-group-item"
    :id="id"
    :value="value"
    :disabled="disabled"
    :class="
      cn(
        'border-input text-primary focus-visible:border-ring focus-visible:ring-ring/50 dark:bg-input/30 aspect-square size-4 shrink-0 rounded-full border shadow-xs transition-[color,box-shadow] outline-none focus-visible:ring-[3px] disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer flex items-center justify-center',
        props.class,
      )
    "
  >
    <RadioGroupIndicator data-slot="radio-group-indicator" class="relative flex items-center justify-center">
      <LuCircle class="fill-primary size-2" />
    </RadioGroupIndicator>
  </RadioGroupItem>
</template>
