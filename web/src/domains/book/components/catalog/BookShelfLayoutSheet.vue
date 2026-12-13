<script setup lang="ts">
import { computed } from 'vue'
import { LuArrowDown, LuArrowUp, LuLayoutGrid, LuList } from 'vue-icons-plus/lu'
import type { LibraryViewMode } from '@/components/domain'
import {
  SegmentedControl,
  SimpleSelect,
  Sheet,
  SheetContent,
  SheetHeader,
  SheetTitle,
  type SegmentedOption,
} from '@/components/ui'
import { useBookI18n as useI18n } from '@/domains/book/i18n'
import { useCatalogStore } from '@/domains/book/store'
import type { BookSortField, SortOrder } from '@/domains/book/types'

export type BookGridCols = 'auto' | 3 | 4 | 5

const props = defineProps<{
  open: boolean
  viewMode: LibraryViewMode
  gridCols: BookGridCols
}>()

const emit = defineEmits<{
  'update:open': [value: boolean]
  'update:viewMode': [value: LibraryViewMode]
  'update:gridCols': [value: BookGridCols]
  refetch: []
}>()

const { t } = useI18n()
const catalogStore = useCatalogStore()

const layoutOptions = computed<SegmentedOption<LibraryViewMode>[]>(() => [
  { value: 'list', label: t('catalog.tableView'), icon: LuList },
  { value: 'grid', label: t('catalog.gridView'), icon: LuLayoutGrid },
])

const gridColOptions = computed(() => [
  { value: 'auto', label: t('catalog.gridColsAuto') },
  { value: '3', label: t('catalog.gridColsN', { n: 3 }) },
  { value: '4', label: t('catalog.gridColsN', { n: 4 }) },
  { value: '5', label: t('catalog.gridColsN', { n: 5 }) },
])

const sortFields = computed<Array<{ value: BookSortField; label: string }>>(() => [
  { value: 'created_at', label: t('catalog.sortCreatedAt') },
  { value: 'updated_at', label: t('catalog.sortUpdatedAt') },
  { value: 'title', label: t('catalog.sortTitle') },
  { value: 'file_size', label: t('catalog.sortFileSize') },
])

const sortOrderOptions = computed<SegmentedOption<SortOrder>[]>(() => [
  { value: 'desc', label: t('catalog.sortDesc'), icon: LuArrowDown },
  { value: 'asc', label: t('catalog.sortAsc'), icon: LuArrowUp },
])

function selectSortField(field: BookSortField): void {
  if (catalogStore.sortBy === field) return
  catalogStore.sortBy = field
  emit('refetch')
}

function selectSortOrder(order: SortOrder): void {
  if (catalogStore.sortOrder === order) return
  catalogStore.sortOrder = order
  emit('refetch')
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
            :model-value="props.viewMode"
            :options="layoutOptions"
            :aria-label="t('catalog.layoutLabel')"
            full-width
            @update:model-value="emit('update:viewMode', $event)"
          />
        </section>
        <label v-if="props.viewMode === 'grid'" class="flex items-center justify-between gap-3 text-sm">
          {{ t('catalog.gridColumns') }}
          <SimpleSelect
            class="h-10 w-44 max-w-[60%]"
            :model-value="String(props.gridCols)"
            :options="gridColOptions"
            @change="emit('update:gridCols', $event === 'auto' ? 'auto' : Number($event) as BookGridCols)"
          />
        </label>
        <section class="space-y-3 border-t pt-4">
          <label class="flex items-center justify-between gap-3 text-sm">
            {{ t('catalog.sortLabel') }}
            <SimpleSelect
              class="h-10 w-44 max-w-[60%]"
              :model-value="catalogStore.sortBy"
              :options="sortFields"
              @change="selectSortField($event as BookSortField)"
            />
          </label>
          <SegmentedControl
            :model-value="catalogStore.sortOrder"
            :options="sortOrderOptions"
            full-width
            @update:model-value="selectSortOrder($event)"
          />
        </section>
      </div>
    </SheetContent>
  </Sheet>
</template>
