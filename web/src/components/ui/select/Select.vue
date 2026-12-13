<script setup lang="ts">
import { provide, ref, watch } from 'vue'
import { useOverlayBack } from '@/composables/useOverlayBack'
import { SelectRoot } from 'reka-ui'
import { SELECT_CLICK_KEY } from './context'

const props = withDefaults(
  defineProps<{
    modelValue?: string
    defaultValue?: string
    open?: boolean
    defaultOpen?: boolean
    disabled?: boolean
    name?: string
    required?: boolean
  }>(),
  { open: undefined, defaultOpen: false },
)

const emit = defineEmits<{
  (e: 'update:modelValue', value: string): void
  (e: 'update:open', value: boolean): void
}>()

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

provide(SELECT_CLICK_KEY, {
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
  <SelectRoot
    data-slot="select"
    :model-value="modelValue"
    :default-value="defaultValue"
    :open="internalOpen"
    :disabled="disabled"
    :name="name"
    :required="required"
    @update:model-value="(val) => emit('update:modelValue', String(val ?? ''))"
    @update:open="setOpen"
  >
    <slot />
  </SelectRoot>
</template>
