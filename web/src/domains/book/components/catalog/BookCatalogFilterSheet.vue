<script setup lang="ts">
import { computed } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import { LuArrowDown, LuArrowUp } from 'vue-icons-plus/lu'
import {
  AppCheckbox,
  AppMultiSelect,
  MdSegmentedButton,
  MdSelect,
  type SegmentedOption,
  type SelectOption,
} from '@/components/ui'
import { useBookI18n } from '@/domains/book/i18n'
import { useCatalogStore } from '@/domains/book/store'
import {
  BOOK_FORMATS,
  isBookFormat,
  type BookSortField,
  type SortOrder,
  type TagMatchMode,
} from '@/domains/book/types'
import type { BookBrowseView } from './useBookCatalogQuerySync'

defineProps<{
  activeView: BookBrowseView
  viewOptions: readonly SegmentedOption<BookBrowseView>[]
}>()

const emit = defineEmits<{
  refetch: []
  changeView: [view: BookBrowseView]
}>()

const { t } = useBookI18n()
const { t: globalT } = useGlobalI18n()
const catalogStore = useCatalogStore()

const sortOptions = computed<SelectOption[]>(() => [
  { value: 'created_at', label: t('catalog.sortCreatedAt') },
  { value: 'updated_at', label: t('catalog.sortUpdatedAt') },
  { value: 'title', label: t('catalog.sortTitle') },
  { value: 'file_size', label: t('catalog.sortFileSize') },
])

const sortOrderOptions = computed<SegmentedOption<SortOrder>[]>(() => [
  { value: 'desc', label: t('catalog.sortDesc'), icon: LuArrowDown },
  { value: 'asc', label: t('catalog.sortAsc'), icon: LuArrowUp },
])

function onUpdateSortBy(val: string | number): void {
  const raw = String(val)
  if (raw === 'created_at' || raw === 'updated_at' || raw === 'title' || raw === 'file_size') {
    catalogStore.sortBy = raw as BookSortField
    emit('refetch')
  }
}

function onUpdateSortOrder(nextOrder: SortOrder): void {
  if (catalogStore.sortOrder === nextOrder) return
  catalogStore.sortOrder = nextOrder
  emit('refetch')
}

const formatOptions = computed(() =>
  BOOK_FORMATS.map((fmt) => ({
    value: fmt,
    label: fmt.toUpperCase(),
  })),
)

const tagModeOptions = computed<SegmentedOption<TagMatchMode>[]>(() => [
  { value: 'any', label: t('search.tagModeAny') },
  { value: 'all', label: t('search.tagModeAll') },
])

const authorOptions = computed(() =>
  catalogStore.authors.map((a) => ({
    value: a.name,
    label: a.name,
    badge: a.count,
  })),
)

const tagOptions = computed(() =>
  catalogStore.tags.map((tg) => ({
    value: tg.name,
    label: tg.name,
    badge: tg.count,
  })),
)

const libraryOptions = computed(() =>
  catalogStore.libraries.map((lib) => ({
    value: lib.id,
    label: lib.name,
    badge: lib.book_count,
  })),
)

function onUpdateFormats(vals: string[]): void {
  catalogStore.filterFormats = vals.filter(isBookFormat)
  emit('refetch')
}
</script>

<template>
  <div class="space-y-4">
    <!-- Browse Dimension Switcher -->
    <div class="space-y-1.5">
      <span class="text-label-medium block text-on-surface-variant">
        {{ globalT('domainUi.browseViewLabel') }}
      </span>
      <MdSegmentedButton
        :model-value="activeView"
        :options="viewOptions"
        size="sm"
        :show-check="false"
        full-width
        @update:model-value="emit('changeView', $event)"
      />
    </div>

    <template v-if="activeView === 'items'">
    <!-- Sort & View Layout (primary entry on <600px mobile; unified across viewports) -->
    <div class="space-y-3.5 rounded-corner-md bg-surface-container-low p-3.5">
      <div class="space-y-1.5">
        <span class="text-label-medium block text-on-surface-variant">
          {{ t('catalog.sortLabel') }}
        </span>
        <MdSelect
          :model-value="catalogStore.sortBy"
          :options="sortOptions"
          size="sm"
          @update:model-value="onUpdateSortBy"
        />
      </div>

      <div class="space-y-1.5">
        <span class="text-label-medium block text-on-surface-variant">
          {{ t('catalog.sortOrderLabel') }}
        </span>
        <MdSegmentedButton
          :model-value="catalogStore.sortOrder"
          :options="sortOrderOptions"
          size="sm"
          :show-check="false"
          full-width
          @update:model-value="onUpdateSortOrder"
        />
      </div>
    </div>

    <AppMultiSelect
      :model-value="catalogStore.filterFormats"
      :options="formatOptions"
      :label="t('search.format')"
      :all-placeholder="t('search.allFormats')"
      @update:model-value="onUpdateFormats"
    />

    <AppMultiSelect
      :model-value="catalogStore.filterLibraryIds"
      :options="libraryOptions"
      :label="t('search.library')"
      :all-placeholder="t('search.allLibraries')"
      @update:model-value="
        (vals) => {
          catalogStore.filterLibraryIds = vals
          emit('refetch')
        }
      "
    />

    <AppMultiSelect
      :model-value="catalogStore.filterAuthors"
      :options="authorOptions"
      :label="t('search.author')"
      :all-placeholder="t('search.allAuthors')"
      @update:model-value="
        (vals) => {
          catalogStore.filterAuthors = vals
          emit('refetch')
        }
      "
    />

    <AppMultiSelect
      :model-value="catalogStore.filterTags"
      :options="tagOptions"
      :label="t('search.tag')"
      :all-placeholder="t('search.allTags')"
      @update:model-value="
        (vals) => {
          catalogStore.filterTags = vals
          emit('refetch')
        }
      "
    >
      <template #header>
        <MdSegmentedButton
          :model-value="catalogStore.filterTagMode"
          :options="tagModeOptions"
          size="sm"
          :show-check="false"
          full-width
          @update:model-value="
            (v) => {
              catalogStore.filterTagMode = v
              emit('refetch')
            }
          "
        />
      </template>
    </AppMultiSelect>

    <div class="rounded-corner-md bg-surface-container-low px-3.5 py-2.5">
      <AppCheckbox
        v-model="catalogStore.includeMissing"
        :label="t('search.includeMissing')"
        @change="emit('refetch')"
      />
    </div>
    </template>
  </div>
</template>
