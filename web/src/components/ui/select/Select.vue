<script setup lang="ts">
import { SelectRoot } from 'reka-ui'

defineProps<{
  modelValue?: string
  defaultValue?: string
  open?: boolean
  disabled?: boolean
  name?: string
}>()

const emit = defineEmits<{
  (e: 'update:modelValue', value: string): void
  (e: 'update:open', value: boolean): void
}>()
</script>

<template>
  <SelectRoot
    data-slot="select"
    :model-value="modelValue"
    :default-value="defaultValue"
    :open="open"
    :disabled="disabled"
    :name="name"
    @update:model-value="(val) => emit('update:modelValue', String(val ?? ''))"
    @update:open="(val) => emit('update:open', val)"
  >
    <slot />
  </SelectRoot>
</template>
