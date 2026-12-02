<script setup lang="ts" generic="T extends string = string">
import type { HTMLAttributes } from 'vue'
import { cn } from '@/lib/utils'
import type { SegmentedOption } from '.'

const props = withDefaults(
  defineProps<{
    modelValue: T
    options: readonly SegmentedOption<T>[]
    ariaLabel?: string
    size?: 'sm' | 'default'
    fullWidth?: boolean
    class?: HTMLAttributes['class']
  }>(),
  { size: 'default', fullWidth: false },
)

const emit = defineEmits<{
  (e: 'update:modelValue', value: T): void
}>()
</script>

<template>
  <div
    role="radiogroup"
    :aria-label="ariaLabel"
    :class="
      cn(
        'bg-muted text-muted-foreground inline-flex items-center rounded-lg p-[3px]',
        fullWidth && 'w-full',
        size === 'sm' ? 'h-8' : 'h-9',
        props.class,
      )
    "
  >
    <button
      v-for="opt in options"
      :key="opt.value"
      type="button"
      role="radio"
      :aria-checked="modelValue === opt.value"
      :title="opt.title || opt.label"
      :disabled="opt.disabled"
      :class="
        cn(
          'inline-flex h-full items-center justify-center gap-1.5 rounded-md px-2.5 text-xs font-medium whitespace-nowrap transition-all outline-none focus-visible:ring-2 focus-visible:ring-ring/50 disabled:pointer-events-none disabled:opacity-50 cursor-pointer',
          fullWidth && 'flex-1',
          modelValue === opt.value
            ? 'bg-background text-foreground shadow-xs'
            : 'text-muted-foreground hover:text-foreground',
        )
      "
      @click="emit('update:modelValue', opt.value)"
    >
      <component :is="opt.icon" v-if="opt.icon" class="size-3.5 shrink-0" aria-hidden="true" />
      <span>{{ opt.label }}</span>
    </button>
  </div>
</template>
