<script setup lang="ts">
import { computed } from 'vue'
import { LuArrowDown, LuArrowUp, LuLayoutGrid, LuList } from 'vue-icons-plus/lu'
import {
  SegmentedControl,
  SimpleSelect,
  Sheet,
  SheetContent,
  SheetHeader,
  SheetTitle,
  type SegmentedOption,
} from '@/components/ui'
import { useVideoI18n as useI18n } from '@/domains/video/i18n'
import type { VideoSortBy } from '@/domains/video/types'

export type VideoLayoutMode = 'list' | 'grid'
export type VideoGridCols = 'auto' | 3 | 4 | 5

const props = defineProps<{
  open: boolean
  layoutMode: VideoLayoutMode
  gridCols: VideoGridCols
  sortBy: VideoSortBy
  sortOrder: 'asc' | 'desc'
}>()

const emit = defineEmits<{
  'update:open': [value: boolean]
  'update:layoutMode': [value: VideoLayoutMode]
  'update:gridCols': [value: VideoGridCols]
  sortChange: [sortKey: string]
}>()

const { t } = useI18n()

const layoutOptions = computed<SegmentedOption<VideoLayoutMode>[]>(() => [
  { value: 'list', label: t('catalog.layoutAnimekoList'), icon: LuList },
  { value: 'grid', label: t('catalog.layoutPosterGrid'), icon: LuLayoutGrid },
])

const gridColOptions = computed(() => [
  { value: 'auto', label: t('catalog.gridColsAuto') },
  { value: '3', label: t('catalog.gridColsN', { n: 3 }) },
  { value: '4', label: t('catalog.gridColsN', { n: 4 }) },
  { value: '5', label: t('catalog.gridColsN', { n: 5 }) },
])

const sortFields = computed<Array<{ value: VideoSortBy; label: string }>>(() => [
  { value: 'created_at', label: t('catalog.sortFieldCreated') },
  { value: 'title', label: t('catalog.sortFieldTitle') },
  { value: 'year', label: t('catalog.sortFieldYear') },
  { value: 'duration', label: t('catalog.sortFieldDuration') },
])

const sortOrderOptions = computed<SegmentedOption<'asc' | 'desc'>[]>(() => [
  { value: 'desc', label: t('catalog.sortDesc'), icon: LuArrowDown },
  { value: 'asc', label: t('catalog.sortAsc'), icon: LuArrowUp },
])

function selectField(field: VideoSortBy): void {
  if (props.sortBy === field) return
  emit('sortChange', `${field}:${props.sortOrder}`)
}

function selectOrder(order: 'asc' | 'desc'): void {
  if (props.sortOrder === order) return
  emit('sortChange', `${props.sortBy}:${order}`)
}
</script>

<template>
  <Sheet :open="open" @update:open="emit('update:open', $event)">
    <SheetContent side="responsive" class="p-0 sm:max-w-md">
      <SheetHeader class="border-b border-border/50 px-5 py-4 pr-11">
        <SheetTitle>{{ t('catalog.shelfLayout') }}</SheetTitle>
      </SheetHeader>

      <div class="space-y-5 overflow-y-auto px-5 py-4">
        <section class="space-y-2">
          <p class="text-sm font-medium">{{ t('catalog.layoutLabel') }}</p>
          <SegmentedControl
            :model-value="props.layoutMode"
            :options="layoutOptions"
            :aria-label="t('catalog.layoutLabel')"
            full-width
            @update:model-value="emit('update:layoutMode', $event)"
          />
        </section>
        <label v-if="props.layoutMode === 'grid'" class="flex items-center justify-between gap-3 text-sm">
          {{ t('catalog.gridColumns') }}
          <SimpleSelect
            class="h-10 w-44 max-w-[60%]"
            :model-value="String(props.gridCols)"
            :options="gridColOptions"
            @change="emit('update:gridCols', $event === 'auto' ? 'auto' : Number($event) as VideoGridCols)"
          />
        </label>
        <section class="space-y-3 border-t pt-4">
          <label class="flex items-center justify-between gap-3 text-sm">
            {{ t('catalog.sortLabel') }}
            <SimpleSelect
              class="h-10 w-44 max-w-[60%]"
              :model-value="props.sortBy"
              :options="sortFields"
              @change="selectField($event as VideoSortBy)"
            />
          </label>
          <SegmentedControl
            :model-value="props.sortOrder"
            :options="sortOrderOptions"
            full-width
            @update:model-value="selectOrder($event)"
          />
        </section>
      </div>
    </SheetContent>
  </Sheet>
</template>
