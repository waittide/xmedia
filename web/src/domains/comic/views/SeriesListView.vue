<script setup lang="ts">
import { computed } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import {
  LuBookOpen,
  LuCompass,
  LuTag,
  LuX,
} from 'vue-icons-plus/lu'
import {
  DomainLibraryTemplate,
  MediaItemCard,
  mediaGridClassFor,
  mediaListClass,
  useLibraryViewMode,
} from '@/components/domain'
import {
  MdButton,
  MdChip,
  MdMenuItem,
} from '@/components/ui'
import ComicCatalogFilterSheet from '@/domains/comic/components/catalog/ComicCatalogFilterSheet.vue'
import { useComicLibraryCatalog } from '@/domains/comic/composables/useComicLibraryCatalog'
import { useComicI18n as useI18n } from '@/domains/comic/i18n'

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
const viewMode = useLibraryViewMode('comic')

const {
  activeView,
  searchInput,
  libraryId,
  statusFilter,
  readStatusFilter,
  sortBy,
  sortOrder,
  isLocalItemsView,
  isTaxonomyView,
  seriesList,
  manualRefreshing,
  filterSheetOpen,
  viewOptions,
  activeFilterCount,
  activeFilterChips,
  localSeriesVMs,
  taxonomyItems,
  headerTitle,
  headerCount,
  templateLoading,
  templateError,
  templateEmpty,
  templateEmptyTitle,
  updateQuery,
  handleViewChange,
  selectTaxonomyValue,
  handleSearchSubmit,
  handleSearchClear,
  removeFilterChip,
  resetLocalFilters,
  refreshActiveView,
  handleUnbindLocalSeries,
} = useComicLibraryCatalog({
  submitOnlineSearch: () => {},
  clearOnlineSearch: () => {},
  refreshOnlineSearch: async () => {},
})

const hasToolbarChips = computed(
  () => activeView.value !== 'items' || activeFilterChips.value.length > 0,
)
</script>

<template>
  <div class="px-4 pt-1 pb-5 sm:px-6 sm:pt-2.5 sm:pb-6 lg:px-8">
    <DomainLibraryTemplate
      domain="comic"
      :title="headerTitle"
      :count="headerCount"
      scope="local"
      :sync-scope-url="false"
      :show-scope-bar="false"
      :search-query="searchInput"
      :search-placeholder="globalT('common.searchComic')"
      show-search
      show-refresh
      :show-view-mode="isLocalItemsView"
      :refreshing="manualRefreshing"
      :loading="templateLoading"
      skeleton-aspect="poster"
      :error="templateError"
      :empty="templateEmpty"
      :empty-title="templateEmptyTitle"
      :filter-sheet-open="filterSheetOpen"
      :filter-sheet-title="t('library.filterSheetTitle')"
      :active-filter-count="activeFilterCount"
      @update:search-query="searchInput = $event"
      @search-submit="handleSearchSubmit"
      @search-clear="handleSearchClear"
      @update:filter-sheet-open="filterSheetOpen = $event"
      @reset-filters="resetLocalFilters"
      @retry="refreshActiveView"
      @refresh="refreshActiveView"
    >
      <template v-if="hasToolbarChips" #toolbar-chips>
        <MdChip
          v-if="activeView !== 'items'"
          class="shrink-0"
          variant="input"
          :label="viewOptions.find((o) => o.value === activeView)?.label ?? activeView"
          selected
          removable
          hide-check
          @remove="handleViewChange('items')"
        />

        <MdChip
          v-for="chip in activeFilterChips"
          :key="chip.key"
          class="shrink-0"
          variant="input"
          :label="chip.label"
          selected
          removable
          hide-check
          @remove="removeFilterChip(chip.key)"
        />

        <MdButton
          v-if="activeFilterChips.length > 0"
          class="shrink-0"
          size="sm"
          variant="text"
          @click="resetLocalFilters"
        >
          {{ t('series.clearFilters') }}
        </MdButton>
      </template>

      <template #filter-sheet>
        <ComicCatalogFilterSheet
          :active-view="activeView"
          :view-options="viewOptions"
          :library-id="libraryId"
          :status-filter="statusFilter"
          :read-status-filter="readStatusFilter"
          :sort-by="sortBy"
          :sort-order="sortOrder"
          @patch-query="updateQuery"
          @change-view="handleViewChange"
        />
      </template>

      <template v-if="isLocalItemsView" #empty-actions>
        <MdButton
          v-if="activeFilterChips.length > 0"
          variant="tonal"
          :icon="LuX"
          @click="resetLocalFilters"
        >
          {{ t('series.clearFilters') }}
        </MdButton>
        <MdButton
          v-else
          variant="tonal"
          :icon="LuCompass"
          to="/comic/explore"
        >
          {{ globalT('nav.explore') }}
        </MdButton>
      </template>

      <div
        v-if="isTaxonomyView"
        class="grid grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5"
      >
        <button
          v-for="item in taxonomyItems"
          :key="item.name"
          type="button"
          class="md-state flex cursor-pointer items-center justify-between gap-2 rounded-corner-md bg-surface-container-low px-4 py-3 text-left transition-colors duration-150 ease-standard hover:bg-surface-container-high"
          @click="selectTaxonomyValue(item.name)"
        >
          <span class="text-title-small flex min-w-0 items-center gap-2 text-on-surface">
            <LuTag class="h-4 w-4 shrink-0 text-primary" aria-hidden="true" />
            <span class="truncate">{{ activeView === 'tags' ? `#${item.name}` : item.name }}</span>
          </span>
          <span
            class="text-label-small shrink-0 rounded-corner-full bg-surface-container-highest px-2 py-0.5 tabular-nums text-on-surface-variant"
          >
            {{ item.count }}
          </span>
        </button>
      </div>

      <div
        v-else
        :class="viewMode === 'list' ? mediaListClass() : mediaGridClassFor('poster')"
      >
        <MediaItemCard
          v-for="(vm, idx) in localSeriesVMs"
          :key="vm.ref.scope === 'local' ? vm.ref.id : idx"
          :item="vm"
          aspect="poster"
          :layout="viewMode === 'list' ? 'horizontal' : 'vertical'"
          cover-style="book"
          :fallback-icon="LuBookOpen"
        >
          <template v-if="seriesList[idx]" #menu="{ close }">
            <MdMenuItem
              :icon="LuX"
              :label="globalT('pool.unbindBtn')"
              destructive
              @select="
                close();
                handleUnbindLocalSeries(seriesList[idx]!)
              "
            />
          </template>
        </MediaItemCard>
      </div>
    </DomainLibraryTemplate>
  </div>
</template>
