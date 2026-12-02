<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { inject } from 'vue'
import { SelectIcon, SelectTrigger } from 'reka-ui'
import { SELECT_CLICK_KEY } from './context'
import { LuChevronDown } from 'vue-icons-plus/lu'
import { cn } from '@/lib/utils'

const props = withDefaults(
  defineProps<{
    size?: 'sm' | 'default'
    disabled?: boolean
    class?: HTMLAttributes['class']
  }>(),
  { size: 'default', disabled: false },
)

const selectClickCtx = inject(SELECT_CLICK_KEY, null)
</script>

<template>
  <SelectTrigger
    data-slot="select-trigger"
    @pointerdown="() => { if (!disabled) selectClickCtx?.markPointerDown() }"
    @click="() => { if (!disabled) selectClickCtx?.toggleFromClick() }"
    :data-size="size"
    :disabled="disabled"
    :class="
      cn(
        'border-input data-[placeholder]:text-muted-foreground [&_svg:not([class*=text-])]:text-muted-foreground focus-visible:border-ring focus-visible:ring-ring/50 aria-invalid:ring-destructive/20 dark:aria-invalid:ring-destructive/40 aria-invalid:border-destructive dark:bg-input/30 dark:hover:bg-input/50 flex w-full items-center justify-between gap-2 rounded-md border bg-transparent px-3 py-1.5 text-sm whitespace-nowrap shadow-xs transition-[color,box-shadow] outline-none focus-visible:ring-[3px] disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer *:data-[slot=select-value]:line-clamp-1 *:data-[slot=select-value]:flex *:data-[slot=select-value]:items-center *:data-[slot=select-value]:gap-2',
        size === 'sm' ? 'h-8 text-xs px-2.5' : 'h-9',
        props.class,
      )
    "
  >
    <slot />
    <SelectIcon as-child>
      <LuChevronDown class="size-4 opacity-50 shrink-0" />
    </SelectIcon>
  </SelectTrigger>
</template>
