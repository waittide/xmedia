<script setup lang="ts">
import { provide, ref, watch } from 'vue'
import { useOverlayBack } from '@/composables/useOverlayBack'
import { DropdownMenuRoot } from 'reka-ui'
import { DROPDOWN_MENU_CLICK_KEY } from './context'

const props = withDefaults(
  defineProps<{ open?: boolean; defaultOpen?: boolean; modal?: boolean }>(),
  { open: undefined, defaultOpen: false, modal: true },
)
const emit = defineEmits<{ (e: 'update:open', value: boolean): void }>()

const internalOpen = ref<boolean>(props.open ?? props.defaultOpen)
watch(
  () => props.open,
  (val) => {
    if (val !== undefined) internalOpen.value = val
  },
)

function setOpen(val: boolean): void {
  internalOpen.value = val
  emit('update:open', val)
}

useOverlayBack(internalOpen, () => setOpen(false))

let pointerDownRecent = false
let pointerTimer: ReturnType<typeof setTimeout> | null = null

provide(DROPDOWN_MENU_CLICK_KEY, {
  markPointerDown() {
    pointerDownRecent = true
    if (pointerTimer !== null) clearTimeout(pointerTimer)
    pointerTimer = setTimeout(() => {
      pointerDownRecent = false
      pointerTimer = null
    }, 350)
  },
  toggleFromClick() {
    if (pointerDownRecent) {
      pointerDownRecent = false
      if (pointerTimer !== null) {
        clearTimeout(pointerTimer)
        pointerTimer = null
      }
      return
    }
    setOpen(!internalOpen.value)
  },
})
</script>

<template>
  <DropdownMenuRoot
    data-slot="dropdown-menu"
    :open="internalOpen"
    :modal="modal"
    @update:open="setOpen"
  >
    <slot />
  </DropdownMenuRoot>
</template>
