<script setup lang="ts">
import { DropdownMenuRoot } from 'reka-ui'
defineProps<{ open?: boolean; defaultOpen?: boolean; modal?: boolean }>()
const emit = defineEmits<{ (e: 'update:open', value: boolean): void }>()
</script>
<template>
  <DropdownMenuRoot
    data-slot="dropdown-menu"
    :open="open"
    :default-open="defaultOpen"
    :modal="modal"
    @update:open="(val) => emit('update:open', val)"
  >
    <slot />
  </DropdownMenuRoot>
</template>
