<script setup lang="ts">
import { AppSlider } from '@/components/ui'
import { usePreferencesStore } from '@/stores/preferences'

const props = withDefaults(defineProps<{
  label: string
  modelValue: number
  min: number
  max: number
  step?: number
  decimals?: number
  unit?: string
}>(), { step: 1, decimals: 0, unit: 'px' })

const emit = defineEmits<{ 'update:modelValue': [value: number] }>()
const store = usePreferencesStore()
</script>

<template>
  <div class="min-w-0">
    <div class="flex items-baseline justify-between gap-2 text-sm">
      <span>{{ label }}</span>
      <span class="shrink-0 text-xs tabular-nums text-muted-foreground">
        {{ modelValue.toFixed(decimals) }} {{ unit }}
      </span>
    </div>
    <AppSlider
      :aria-label="label"
      :model-value="modelValue"
      :min="min"
      :max="max"
      :step="step"
      @update:model-value="emit('update:modelValue', Number($event.toFixed(props.decimals)))"
      @commit="store.flushPendingSync()"
    />
  </div>
</template>
