<script setup lang="ts">
import { computed, type HTMLAttributes } from 'vue'
import Select from './Select.vue'
import SelectContent from './SelectContent.vue'
import SelectItem from './SelectItem.vue'
import SelectTrigger from './SelectTrigger.vue'
import SelectValue from './SelectValue.vue'
import type { SelectOption } from '.'

const EMPTY_SENTINEL = '__xm_empty_option__'

const props = withDefaults(
  defineProps<{
    modelValue?: string
    options: readonly SelectOption[]
    placeholder?: string
    disabled?: boolean
    size?: 'sm' | 'default'
    ariaLabel?: string
    class?: HTMLAttributes['class']
  }>(),
  { modelValue: '', size: 'default', disabled: false },
)

const emit = defineEmits<{
  (e: 'update:modelValue', value: string): void
  (e: 'change', value: string): void
}>()

const internalValue = computed<string>(() =>
  props.modelValue === '' ? EMPTY_SENTINEL : props.modelValue,
)

function onUpdate(val: string): void {
  const real = val === EMPTY_SENTINEL ? '' : val
  emit('update:modelValue', real)
  emit('change', real)
}
</script>

<template>
  <Select :model-value="internalValue" :disabled="disabled" @update:model-value="onUpdate">
    <SelectTrigger :size="size" :aria-label="ariaLabel" :class="props.class">
      <SelectValue :placeholder="placeholder" />
    </SelectTrigger>
    <SelectContent>
      <SelectItem
        v-for="opt in options"
        :key="opt.value === '' ? EMPTY_SENTINEL : opt.value"
        :value="opt.value === '' ? EMPTY_SENTINEL : opt.value"
        :disabled="opt.disabled"
      >
        {{ opt.label }}
      </SelectItem>
    </SelectContent>
  </Select>
</template>
