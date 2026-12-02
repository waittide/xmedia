<script setup lang="ts">
import { inject } from 'vue'
import { DropdownMenuTrigger } from 'reka-ui'
import { DROPDOWN_MENU_CLICK_KEY } from './context'

const props = defineProps<{ asChild?: boolean; disabled?: boolean }>()
const ctx = inject(DROPDOWN_MENU_CLICK_KEY, null)

function onPointerDown(): void {
  if (!props.disabled) ctx?.markPointerDown()
}

function onClick(): void {
  if (!props.disabled) ctx?.toggleFromClick()
}
</script>

<template>
  <DropdownMenuTrigger
    data-slot="dropdown-menu-trigger"
    :as-child="asChild"
    :disabled="disabled"
    @pointerdown="onPointerDown"
    @click="onClick"
  >
    <slot />
  </DropdownMenuTrigger>
</template>
