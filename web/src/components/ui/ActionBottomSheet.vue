<script setup lang="ts">
import type { Component } from 'vue'
import MdSheet from './MdSheet.vue'

export interface ActionSheetItem {
  id: string
  label: string
  description?: string
  icon?: Component
  badge?: string
  destructive?: boolean
  disabled?: boolean
  dividerBefore?: boolean
  href?: string
  download?: string
  onSelect?: () => void
}

defineProps<{
  open: boolean
  title?: string
  subtitle?: string
  items: ActionSheetItem[]
}>()

const emit = defineEmits<{
  close: []
  select: [item: ActionSheetItem]
}>()

function handleItemClick(item: ActionSheetItem): void {
  if (item.disabled) return
  emit('close')
  item.onSelect?.()
  emit('select', item)
}
</script>

<template>
  <MdSheet
    :open="open"
    :title="title"
    :subtitle="subtitle"
    size="sm"
    :fullscreen-on-mobile="false"
    @close="emit('close')"
  >
    <div class="flex flex-col gap-1 py-1">
      <template v-for="item in items" :key="item.id">
        <div
          v-if="item.dividerBefore"
          class="my-1.5 border-t border-outline-variant/25"
        />

        <a
          v-if="item.href"
          :href="item.href"
          :download="item.download"
          class="md-state flex min-h-12 w-full items-center gap-3 rounded-corner-md px-3.5 py-2.5 text-left transition-colors"
          :class="
            item.destructive
              ? 'text-error hover:bg-error-container/35'
              : 'text-on-surface hover:bg-surface-container-high'
          "
          @click="handleItemClick(item)"
        >
          <component
            :is="item.icon"
            v-if="item.icon"
            class="h-5 w-5 shrink-0"
            :class="item.destructive ? 'text-error' : 'text-on-surface-variant'"
            aria-hidden="true"
          />
          <span class="min-w-0 flex-1">
            <span class="text-body-large block truncate">{{ item.label }}</span>
            <span
              v-if="item.description"
              class="text-body-small block truncate text-on-surface-variant"
            >
              {{ item.description }}
            </span>
          </span>
          <span
            v-if="item.badge"
            class="text-label-small shrink-0 rounded-corner-full bg-surface-container-highest px-2 py-0.5 text-on-surface-variant"
          >
            {{ item.badge }}
          </span>
        </a>

        <button
          v-else
          type="button"
          :disabled="item.disabled"
          class="md-state flex min-h-12 w-full cursor-pointer items-center gap-3 rounded-corner-md px-3.5 py-2.5 text-left transition-colors disabled:cursor-not-allowed disabled:opacity-38"
          :class="
            item.destructive
              ? 'text-error hover:bg-error-container/35'
              : 'text-on-surface hover:bg-surface-container-high'
          "
          @click="handleItemClick(item)"
        >
          <component
            :is="item.icon"
            v-if="item.icon"
            class="h-5 w-5 shrink-0"
            :class="item.destructive ? 'text-error' : 'text-on-surface-variant'"
            aria-hidden="true"
          />
          <span class="min-w-0 flex-1">
            <span class="text-body-large block truncate">{{ item.label }}</span>
            <span
              v-if="item.description"
              class="text-body-small block truncate text-on-surface-variant"
            >
              {{ item.description }}
            </span>
          </span>
          <span
            v-if="item.badge"
            class="text-label-small shrink-0 rounded-corner-full bg-surface-container-highest px-2 py-0.5 text-on-surface-variant"
          >
            {{ item.badge }}
          </span>
        </button>
      </template>
    </div>
  </MdSheet>
</template>
