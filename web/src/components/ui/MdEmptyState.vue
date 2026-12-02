<script setup lang="ts">
import type { Component } from 'vue'

withDefaults(
  defineProps<{
    icon?: Component
    title: string
    description?: string
    compact?: boolean
  }>(),
  {
    icon: undefined,
    description: '',
    compact: false,
  },
)
</script>

<template>
  <div
    class="flex flex-col items-center justify-center text-center"
    :class="compact ? 'px-4 py-8' : 'px-6 py-16'"
  >
    <div
      v-if="icon || $slots.icon"
      class="mb-4 flex size-12 items-center justify-center rounded-lg border border-border bg-muted text-muted-foreground"
      aria-hidden="true"
    >
      <slot name="icon">
        <component :is="icon" class="size-5" />
      </slot>
    </div>

    <h3 class="text-sm font-semibold text-foreground">
      {{ title }}
    </h3>

    <p
      v-if="description"
      class="mt-1.5 max-w-md text-sm text-muted-foreground"
    >
      {{ description }}
    </p>

    <div v-if="$slots.action || $slots.default" class="mt-4 flex flex-wrap items-center justify-center gap-2">
      <slot name="action" />
      <slot />
    </div>
  </div>
</template>
