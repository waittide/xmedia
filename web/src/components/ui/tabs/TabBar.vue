<script setup lang="ts" generic="T extends string = string">
import type { Component, HTMLAttributes } from 'vue'
import { cn } from '@/lib/utils'
import { Badge } from '../badge'
import ScrollStrip from '../ScrollStrip.vue'

export interface TabItem<V extends string = string> {
  value: V
  label: string
  icon?: Component
  badge?: string | number
  disabled?: boolean
}

const props = withDefaults(
  defineProps<{
    modelValue: T
    tabs: readonly TabItem<T>[]
    ariaLabel?: string
    mobileEqual?: boolean
    class?: HTMLAttributes['class']
  }>(),
  { mobileEqual: false },
)

const emit = defineEmits<{
  'update:modelValue': [value: T]
  change: [value: T]
}>()

function select(val: T): void {
  if (val === props.modelValue) return
  emit('update:modelValue', val)
  emit('change', val)
}
</script>

<template>
  <ScrollStrip
    role="tablist"
    :aria-label="ariaLabel"
    :class="cn('items-stretch border-b border-border', props.class)"
  >
    <button
      v-for="tab in tabs"
      :key="tab.value"
      type="button"
      role="tab"
      :aria-selected="modelValue === tab.value"
      :disabled="tab.disabled"
      class="relative inline-flex h-10 max-w-full shrink-0 sm:h-9 cursor-pointer items-center justify-center gap-1.5 px-3.5 text-sm whitespace-nowrap transition-colors outline-none disabled:pointer-events-none disabled:opacity-50"
      :class="[
        mobileEqual ? 'flex-1 sm:flex-none' : '',
        modelValue === tab.value
          ? 'font-medium text-foreground'
          : 'text-muted-foreground hover:text-foreground',
      ]"
      @click="select(tab.value)"
    >
      <component :is="tab.icon" v-if="tab.icon" class="size-4 shrink-0" aria-hidden="true" />
      <span class="truncate" :title="tab.label">{{ tab.label }}</span>
      <Badge v-if="tab.badge !== undefined" variant="secondary" class="px-1.5 py-0 text-[10px]">
        {{ tab.badge }}
      </Badge>
      <span
        v-if="modelValue === tab.value"
        aria-hidden="true"
        class="pointer-events-none absolute right-0 bottom-0 left-0 h-0.5 bg-primary"
      />
    </button>
  </ScrollStrip>
</template>
