<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { SelectContent, SelectPortal, SelectViewport } from 'reka-ui'
import { cn } from '@/lib/utils'

const props = withDefaults(
  defineProps<{
    position?: 'item-aligned' | 'popper'
    sideOffset?: number
    to?: string | HTMLElement
    class?: HTMLAttributes['class']
  }>(),
  { position: 'popper', sideOffset: 4 },
)
</script>

<template>
  <SelectPortal :to="to">
    <SelectContent
      data-slot="select-content"
      :position="position"
      :side-offset="sideOffset"
      :collision-padding="8"
      :class="
        cn(
          'bg-popover text-popover-foreground data-[state=open]:animate-in data-[state=closed]:animate-out data-[state=closed]:fade-out-0 data-[state=open]:fade-in-0 data-[state=closed]:zoom-out-95 data-[state=open]:zoom-in-95 relative z-[var(--z-popover)] max-h-[min(20rem,var(--reka-select-content-available-height,90dvh))] max-w-[calc(100vw-1rem)] min-w-[8rem] wrap-anywhere overflow-x-hidden overflow-y-auto rounded-md border border-border shadow-md',
          position === 'popper' && 'min-w-[min(var(--reka-select-trigger-width),100vw-1rem)]',
          props.class,
        )
      "
    >
      <SelectViewport
        :class="
          cn(
            'p-1',
            position === 'popper' &&
              'w-full overscroll-contain scroll-my-1',
          )
        "
      >
        <slot />
      </SelectViewport>
    </SelectContent>
  </SelectPortal>
</template>
