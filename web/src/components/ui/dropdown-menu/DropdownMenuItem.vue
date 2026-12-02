<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { useRouter, type RouteLocationRaw } from 'vue-router'
import { DropdownMenuItem } from 'reka-ui'
import { cn } from '@/lib/utils'

const props = withDefaults(
  defineProps<{
    disabled?: boolean
    variant?: 'default' | 'destructive'
    to?: RouteLocationRaw
    href?: string
    download?: string
    class?: HTMLAttributes['class']
  }>(),
  { variant: 'default' },
)

const emit = defineEmits<{ (e: 'select', event: Event): void }>()
const router = useRouter()

function onSelect(ev: Event): void {
  emit('select', ev)
  if (props.to) {
    void router.push(props.to)
  } else if (props.href) {
    const a = document.createElement('a')
    a.href = props.href
    if (props.download !== undefined) a.download = props.download
    a.click()
  }
}
</script>

<template>
  <DropdownMenuItem
    data-slot="dropdown-menu-item"
    :disabled="disabled"
    :data-variant="variant"
    :class="
      cn(
        'focus:bg-accent focus:text-accent-foreground data-[variant=destructive]:text-destructive data-[variant=destructive]:focus:bg-destructive/10 data-[variant=destructive]:focus:text-destructive relative flex cursor-pointer items-center gap-2 rounded-sm px-2 py-1.5 text-sm outline-hidden select-none data-[disabled]:pointer-events-none data-[disabled]:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*=size-])]:size-4',
        props.class,
      )
    "
    @select="onSelect"
  >
    <slot />
  </DropdownMenuItem>
</template>
