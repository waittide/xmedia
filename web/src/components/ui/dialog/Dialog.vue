<script setup lang="ts">
import { DialogRoot } from 'reka-ui'
import { useOverlayBack } from '@/composables/useOverlayBack'

const props = withDefaults(
  defineProps<{
    open?: boolean
    defaultOpen?: boolean
    modal?: boolean
    disableClose?: boolean
  }>(),
  { modal: true, disableClose: false },
)

const emit = defineEmits<{
  (e: 'update:open', value: boolean): void
}>()

useOverlayBack(
  () => Boolean(props.open),
  () => {
    if (!props.disableClose) {
      emit('update:open', false)
    }
  },
)
</script>

<template>
  <DialogRoot
    data-slot="dialog"
    :open="open"
    :default-open="defaultOpen"
    :modal="modal"
    @update:open="(val) => { if (val || !disableClose) emit('update:open', val) }"
  >
    <slot />
  </DialogRoot>
</template>
