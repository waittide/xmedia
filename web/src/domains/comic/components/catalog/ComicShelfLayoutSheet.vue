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
import type { ComicSortKey, ComicSortOrder } from '@/domains/comic/composables/useComicLibraryCatalog'
import { useComicI18n as useI18n } from '@/domains/comic/i18n'

export type ComicGridCols = 'auto' | 3 | 4 | 5

const props = defineProps<{
  open: boolean
  viewMode: LibraryViewMode
  gridCols: ComicGridCols
  sortBy: ComicSortKey
  sortOrder: ComicSortOrder
}>()

const emit = defineEmits<{
  'update:open': [value: boolean]
  'update:viewMode': [value: LibraryViewMode]
  'update:gridCols': [value: ComicGridCols]
  patchQuery: [patch: Record<string, string | null>]
}>()

const { t } = useI18n()

const layoutOptions = computed<SegmentedOption<LibraryViewMode>[]>(() => [
  { value: 'list', label: t('library.listView'), icon: LuList },
  { value: 'grid', label: t('library.gridView'), icon: LuLayoutGrid },
])

const gridColOptions = computed<Array<{ value: ComicGridCols; label: string }>>(() => [
  { value: 'auto', label: t('library.gridColsAuto') },
  { value: 3, label: t('library.gridColsN', { n: 3 }) },
  { value: 4, label: t('library.gridColsN', { n: 4 }) },
  { value: 5, label: t('library.gridColsN', { n: 5 }) },
])

const sortFields = computed<Array<{ value: ComicSortKey; label: string }>>(() => [
  { value: 'updated_at', label: t('series.sortUpdated') },
  { value: 'created_at', label: t('series.sortCreated') },
  { value: 'title', label: t('series.sortTitle') },
  { value: 'chapter_count', label: t('series.sortChapters') },
])

const sortOrderOptions = computed<SegmentedOption<ComicSortOrder>[]>(() => [
  { value: 'desc', label: t('series.sortDesc'), icon: LuArrowDown },
  { value: 'asc', label: t('series.sortAsc'), icon: LuArrowUp },
])

function selectSortField(field: ComicSortKey): void {
  if (props.sortBy === field) return
  emit('patchQuery', { sort: field === 'updated_at' ? null : field })
}

function selectSortOrder(order: ComicSortOrder): void {
  if (props.sortOrder === order) return
  emit('patchQuery', { order: order === 'desc' ? null : order })
}
</script>

<template>
  <Sheet :open="open" @update:open="emit('update:open', $event)">
    <SheetContent side="responsive" class="p-0 sm:max-w-md">
      <SheetHeader class="border-b border-border/50 px-5 py-4 pr-11">
        <SheetTitle>{{ t('library.shelfLayout') }}</SheetTitle>
      </SheetHeader>

      <div class="space-y-5 overflow-y-auto px-5 py-4">
        <section class="space-y-2">
          <p class="text-xs font-semibold text-muted-foreground">
            {{ t('library.layoutLabel') }}
          </p>
          <SegmentedControl
            :model-value="props.viewMode"
            :options="layoutOptions"
            block
            @update:model-value="emit('update:viewMode', $event)"
          />
        </section>

        <section v-if="props.viewMode === 'grid'" class="space-y-2">
          <p class="text-xs font-semibold text-muted-foreground">
            {{ t('library.gridColumns') }}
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
            {{ t('library.sortLabel') }}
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
              @click="selectSortField(sf.value)"
            >
              {{ sf.label }}
            </button>
          </div>
          <SegmentedControl
            :model-value="props.sortOrder"
            :options="sortOrderOptions"
            block
            @update:model-value="selectSortOrder($event)"
          />
        </section>
      </div>
    </SheetContent>
  </Sheet>
</template>
