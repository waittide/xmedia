<script setup lang="ts">
import type { Component } from 'vue'
import { Separator } from './separator'
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
} from './sheet'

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
  <Sheet :open="open" @update:open="(val) => { if (!val) emit('close') }">
    <SheetContent side="responsive" class="sm:max-w-sm">
      <SheetHeader v-if="title || subtitle">
        <SheetTitle v-if="title">{{ title }}</SheetTitle>
        <SheetDescription v-if="subtitle">{{ subtitle }}</SheetDescription>
      </SheetHeader>

      <div class="flex flex-1 flex-col gap-0.5 overflow-y-auto p-2">
        <template v-for="item in items" :key="item.id">
          <Separator v-if="item.dividerBefore" class="my-1.5" />

          <a
            v-if="item.href"
            :href="item.href"
            :download="item.download"
            class="flex min-h-10 w-full items-center gap-3 rounded-md px-3 py-2 text-left text-sm transition-colors"
            :class="
              item.destructive
                ? 'text-destructive hover:bg-destructive/10'
                : 'text-foreground hover:bg-accent hover:text-accent-foreground'
            "
            @click="handleItemClick(item)"
          >
            <component
              :is="item.icon"
              v-if="item.icon"
              class="size-4 shrink-0"
              :class="item.destructive ? 'text-destructive' : 'text-muted-foreground'"
              aria-hidden="true"
            />
            <span class="min-w-0 flex-1">
              <span class="block truncate font-medium">{{ item.label }}</span>
              <span
                v-if="item.description"
                class="block truncate text-xs text-muted-foreground"
              >
                {{ item.description }}
              </span>
            </span>
            <span
              v-if="item.badge"
              class="shrink-0 rounded-md bg-secondary px-1.5 py-0.5 text-[11px] font-medium text-secondary-foreground"
            >
              {{ item.badge }}
            </span>
          </a>

          <button
            v-else
            type="button"
            :disabled="item.disabled"
            class="flex min-h-10 w-full cursor-pointer items-center gap-3 rounded-md px-3 py-2 text-left text-sm transition-colors disabled:pointer-events-none disabled:opacity-50"
            :class="
              item.destructive
                ? 'text-destructive hover:bg-destructive/10'
                : 'text-foreground hover:bg-accent hover:text-accent-foreground'
            "
            @click="handleItemClick(item)"
          >
            <component
              :is="item.icon"
              v-if="item.icon"
              class="size-4 shrink-0"
              :class="item.destructive ? 'text-destructive' : 'text-muted-foreground'"
              aria-hidden="true"
            />
            <span class="min-w-0 flex-1">
              <span class="block truncate font-medium">{{ item.label }}</span>
              <span
                v-if="item.description"
                class="block truncate text-xs text-muted-foreground"
              >
                {{ item.description }}
              </span>
            </span>
            <span
              v-if="item.badge"
              class="shrink-0 rounded-md bg-secondary px-1.5 py-0.5 text-[11px] font-medium text-secondary-foreground"
            >
              {{ item.badge }}
            </span>
          </button>
        </template>
      </div>
    </SheetContent>
  </Sheet>
</template>
