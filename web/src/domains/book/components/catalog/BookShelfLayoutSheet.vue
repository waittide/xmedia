<script setup lang="ts">
import { computed } from 'vue'
import { LuArrowDown, LuArrowUp, LuLayoutGrid, LuList } from 'vue-icons-plus/lu'
import type { LibraryViewMode } from '@/components/domain'
import {
  SegmentedControl,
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

const gridColOptions = computed<Array<{ value: BookGridCols; label: string }>>(() => [
  { value: 'auto', label: t('catalog.gridColsAuto') },
  { value: 3, label: t('catalog.gridColsN', { n: 3 }) },
  { value: 4, label: t('catalog.gridColsN', { n: 4 }) },
  { value: 5, label: t('catalog.gridColsN', { n: 5 }) },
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
        <!-- 1. List vs Grid Mode -->
        <section class="space-y-2">
          <p class="text-xs font-semibold text-muted-foreground">
            {{ t('catalog.layoutLabel') }}
          </p>
          <SegmentedControl
            :model-value="props.viewMode"
            :options="layoutOptions"
            block
            @update:model-value="emit('update:viewMode', $event)"
          />
        </section>

        <!-- 2. Grid Columns (Legado 3 / 4 / 5 / Auto) -->
        <section v-if="props.viewMode === 'grid'" class="space-y-2">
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

        <!-- 3. Sort Field & Order -->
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
                catalogStore.sortBy === sf.value
                  ? 'bg-primary text-primary-foreground shadow-2xs'
                  : 'bg-muted/70 text-foreground hover:bg-muted'
              "
              @click="selectSortField(sf.value)"
            >
              {{ sf.label }}
            </button>
          </div>
          <SegmentedControl
            :model-value="catalogStore.sortOrder"
            :options="sortOrderOptions"
            block
            @update:model-value="selectSortOrder($event)"
          />
        </section>
      </div>
    </SheetContent>
  </Sheet>
</template>
