<script setup lang="ts">
import { provide, ref, watch } from 'vue'
import { DialogRoot } from 'reka-ui'
import { useOverlayBack } from '@/composables/useOverlayBack'
import { DIALOG_OPEN_KEY } from '../dialog/context'

const props = withDefaults(
  defineProps<{
    open?: boolean
    defaultOpen?: boolean
    modal?: boolean
    disableClose?: boolean
  }>(),
  { open: undefined, defaultOpen: false, modal: true, disableClose: false },
)

const emit = defineEmits<{
  (e: 'update:open', value: boolean): void
}>()

const isOpen = ref<boolean>(props.open ?? props.defaultOpen)
watch(
  () => props.open,
  (val) => {
    if (val !== undefined) isOpen.value = val
  },
)
provide(DIALOG_OPEN_KEY, isOpen)

function handleUpdate(val: boolean): void {
  if (!val && props.disableClose) return
  isOpen.value = val
  emit('update:open', val)
}

useOverlayBack(
  () => isOpen.value,
  () => {
    if (!props.disableClose) {
      isOpen.value = false
      emit('update:open', false)
    }
  },
)
</script>

<template>
  <DialogRoot
    data-slot="sheet"
    :open="isOpen"
    :modal="modal"
    @update:open="handleUpdate"
  >
    <slot />
  </DialogRoot>
</template>
