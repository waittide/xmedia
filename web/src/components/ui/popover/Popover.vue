<script setup lang="ts">
import { ref, watch } from 'vue'
import { PopoverRoot } from 'reka-ui'
import { useOverlayBack } from '@/composables/useOverlayBack'

const props = withDefaults(defineProps<{ open?: boolean; defaultOpen?: boolean; modal?: boolean }>(), {
  open: undefined,
})
const emit = defineEmits<{ (e: 'update:open', value: boolean): void }>()
const internalOpen = ref(props.open ?? props.defaultOpen ?? false)
watch(() => props.open, value => {
  if (value !== undefined) internalOpen.value = value
})

function setOpen(value: boolean): void {
  internalOpen.value = value
  emit('update:open', value)
}

useOverlayBack(internalOpen, () => setOpen(false))
</script>
<template>
  <PopoverRoot
    data-slot="popover"
    :open="internalOpen"
    :modal="modal"
    @update:open="setOpen"
  >
    <slot />
  </PopoverRoot>
</template>
