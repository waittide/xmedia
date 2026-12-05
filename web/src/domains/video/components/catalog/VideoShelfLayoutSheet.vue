<script setup lang="ts">
import { computed } from 'vue'
import { LuArrowDown, LuArrowUp, LuLayoutGrid, LuList } from 'vue-icons-plus/lu'
import {
  SegmentedControl,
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

const gridColOptions = computed<Array<{ value: VideoGridCols; label: string }>>(() => [
  { value: 'auto', label: t('catalog.gridColsAuto') },
  { value: 3, label: t('catalog.gridColsN', { n: 3 }) },
  { value: 4, label: t('catalog.gridColsN', { n: 4 }) },
  { value: 5, label: t('catalog.gridColsN', { n: 5 }) },
])

const sortFields = computed<Array<{ value: VideoSortBy; label: string }>>(() => [
  { value: 'created_at', label: t('catalog.sortCreatedDesc').replace(/[（(].*?[）)]/, '').trim() || '最新' },
  { value: 'title', label: t('catalog.sortTitleAsc').replace(/[（(].*?[）)]/, '').trim() || '名称' },
  { value: 'year', label: t('catalog.sortYearDesc').replace(/[（(].*?[）)]/, '').trim() || '年份' },
  { value: 'duration', label: t('catalog.sortDurationDesc').replace(/[（(].*?[）)]/, '').trim() || '时长' },
])

const sortOrderOptions = computed<SegmentedOption<'asc' | 'desc'>[]>(() => [
  { value: 'desc', label: '降序', icon: LuArrowDown },
  { value: 'asc', label: '升序', icon: LuArrowUp },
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
          <p class="text-xs font-semibold text-muted-foreground">
            {{ t('catalog.layoutLabel') }}
          </p>
          <SegmentedControl
            :model-value="props.layoutMode"
            :options="layoutOptions"
            block
            @update:model-value="emit('update:layoutMode', $event)"
          />
        </section>

        <section v-if="props.layoutMode === 'grid'" class="space-y-2">
          <p class="text-xs font-semibold text-muted-foreground">
            {{ t('catalog.gridColumns') }}
          </p>
          <div class="grid grid-cols-2 gap-2">
            <button
              v-for="opt in gridColOptions"
              :key="String(opt.value)"
              type="button"
              class="flex h-9 cursor-pointer items-center justify-center rounded-lg px-3 text-xs font-medium transition-colors"
              :class="
                props.gridCols === opt.value
                  ? 'bg-primary text-primary-foreground shadow-2xs'
                  : 'bg-muted/70 text-foreground hover:bg-muted'
              "
              @click="emit('update:gridCols', opt.value)"
            >
              {{ opt.label }}
            </button>
          </div>
        </section>

        <section class="space-y-2.5">
          <p class="text-xs font-semibold text-muted-foreground">
            {{ t('catalog.sortLabel') }}
          </p>
          <div class="grid grid-cols-2 gap-2">
            <button
              v-for="sf in sortFields"
              :key="sf.value"
              type="button"
              class="flex h-9 cursor-pointer items-center justify-center rounded-lg px-3 text-xs font-medium transition-colors"
              :class="
                props.sortBy === sf.value
                  ? 'bg-primary text-primary-foreground shadow-2xs'
                  : 'bg-muted/70 text-foreground hover:bg-muted'
              "
              @click="selectField(sf.value)"
            >
              {{ sf.label }}
            </button>
          </div>
          <SegmentedControl
            :model-value="props.sortOrder"
            :options="sortOrderOptions"
            block
            @update:model-value="selectOrder($event)"
          />
        </section>
      </div>
    </SheetContent>
  </Sheet>
</template>
