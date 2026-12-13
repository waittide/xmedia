<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { DropdownMenuContent, DropdownMenuPortal } from 'reka-ui'
import { cn } from '@/lib/utils'

const props = withDefaults(
  defineProps<{
    align?: 'start' | 'center' | 'end'
    side?: 'top' | 'right' | 'bottom' | 'left'
    sideOffset?: number
    to?: string | HTMLElement
    class?: HTMLAttributes['class']
  }>(),
  { align: 'end', side: 'bottom', sideOffset: 4, to: undefined },
)
</script>

<template>
  <DropdownMenuPortal :to="to">
    <DropdownMenuContent
      data-slot="dropdown-menu-content"
      :align="align"
      :side="side"
      :side-offset="sideOffset"
      :collision-padding="8"
      :class="
        cn(
          'bg-popover text-popover-foreground data-[state=open]:animate-in data-[state=closed]:animate-out data-[state=closed]:fade-out-0 data-[state=open]:fade-in-0 data-[state=closed]:zoom-out-95 data-[state=open]:zoom-in-95 z-[var(--z-popover)] min-w-[10rem] max-w-[var(--reka-dropdown-menu-content-available-width)] max-h-[var(--reka-dropdown-menu-content-available-height)] wrap-anywhere overflow-y-auto overscroll-contain rounded-md border border-border p-1 shadow-md',
          props.class,
        )
      "
    >
      <slot />
    </DropdownMenuContent>
  </DropdownMenuPortal>
</template>
