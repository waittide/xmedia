<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { PopoverContent, PopoverPortal } from 'reka-ui'
import { cn } from '@/lib/utils'

const props = withDefaults(
  defineProps<{
    align?: 'start' | 'center' | 'end'
    side?: 'top' | 'right' | 'bottom' | 'left'
    sideOffset?: number
    to?: string | HTMLElement
    class?: HTMLAttributes['class']
  }>(),
  { align: 'center', side: 'bottom', sideOffset: 6, to: undefined },
)
</script>

<template>
  <PopoverPortal :to="to">
    <PopoverContent
      data-slot="popover-content"
      :align="align"
      :side="side"
      :side-offset="sideOffset"
      :collision-padding="8"
      :class="
        cn(
          'bg-popover text-popover-foreground data-[state=open]:animate-in data-[state=closed]:animate-out data-[state=closed]:fade-out-0 data-[state=open]:fade-in-0 data-[state=closed]:zoom-out-95 data-[state=open]:zoom-in-95 z-[var(--z-popover)] w-72 max-w-[var(--reka-popover-content-available-width)] max-h-[var(--reka-popover-content-available-height)] overflow-y-auto overscroll-contain wrap-anywhere rounded-md border border-border p-4 shadow-md outline-hidden',
          props.class,
        )
      "
    >
      <slot />
    </PopoverContent>
  </PopoverPortal>
</template>
