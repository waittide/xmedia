<script setup lang="ts">
import { computed, ref } from 'vue'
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
  Button,
  DropdownMenuItem,
} from '@/components/ui'
import ComicContinueShelf from '@/domains/comic/components/ComicContinueShelf.vue'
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

const continueShelfRef = ref<InstanceType<typeof ComicContinueShelf> | null>(null)

const hasToolbarChips = computed(
  () => activeView.value !== 'items' || activeFilterChips.value.length > 0,
)

const showContinueShelf = computed(
  () =>
    isLocalItemsView.value &&
    activeFilterCount.value === 0 &&
    !searchInput.value.trim(),
)

async function handleRefreshWithContinue(): Promise<void> {
  await Promise.allSettled([refreshActiveView(), continueShelfRef.value?.refresh()])
}
</script>

<template><div class="px-4 pt-1 pb-5 sm:px-6 sm:pt-2.5 sm:pb-6 lg:px-8">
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
      @retry="handleRefreshWithContinue"
      @refresh="handleRefreshWithContinue"
    >
      <template v-if="hasToolbarChips" #toolbar-chips>
        <Button size="xs" variant="default" v-if="activeView !== 'items'" class="h-7 rounded-md text-xs shrink-0"><span>{{ viewOptions.find((o) => o.value === activeView)?.label ?? activeView }}</span><span role="button" tabindex="0" class="ml-0.5 inline-flex size-4 items-center justify-center rounded-sm opacity-70 hover:opacity-100" @click.stop="handleViewChange('items')">×</span></Button><Button size="xs" variant="default" v-for="chip in activeFilterChips" :key="chip.key" class="h-7 rounded-md text-xs shrink-0"><span>{{ chip.label }}</span><span role="button" tabindex="0" class="ml-0.5 inline-flex size-4 items-center justify-center rounded-sm opacity-70 hover:opacity-100" @click.stop="removeFilterChip(chip.key)">×</span></Button><Button variant="ghost" size="sm" v-if="activeFilterChips.length > 0" @click="resetLocalFilters" class="shrink-0">{{ t('series.clearFilters') }}</Button>
      </template><template v-if="showContinueShelf" #subheader>
        <ComicContinueShelf ref="continueShelfRef" />
      </template><template #filter-sheet>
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
      </template><template v-if="isLocalItemsView" #empty-actions>
        <Button variant="secondary" v-if="activeFilterChips.length > 0" @click="resetLocalFilters"><component :is="LuX" class="size-4 shrink-0" aria-hidden="true" />{{ t('series.clearFilters') }}</Button><Button variant="secondary" v-else to="/comic/explore"><component :is="LuCompass" class="size-4 shrink-0" aria-hidden="true" />{{ globalT('nav.explore') }}</Button>
      </template><div
        v-if="isTaxonomyView"
        class="grid grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5"
      >
        <button
          v-for="item in taxonomyItems"
          :key="item.name"
          type="button"
          class="flex cursor-pointer items-center justify-between gap-2 rounded-md bg-card px-4 py-3 text-left transition-colors duration-150 hover:bg-muted"
          @click="selectTaxonomyValue(item.name)"
        >
          <span class="text-sm font-medium flex min-w-0 items-center gap-2 text-foreground">
            <LuTag class="h-4 w-4 shrink-0 text-primary" aria-hidden="true" /><span class="truncate">{{ activeView === 'tags' ? `#${item.name}` : item.name }}</span>
          </span><span
            class="text-[11px] font-medium shrink-0 rounded-full bg-muted px-2 py-0.5 tabular-nums text-muted-foreground"
          >
            {{ item.count }}
          </span>
        </button>
      </div><div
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
            <DropdownMenuItem variant="destructive" @select="
                close();
                handleUnbindLocalSeries(seriesList[idx]!)
              "><component :is="LuX" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ globalT('pool.unbindBtn') }}</span></DropdownMenuItem>
          </template>
        </MediaItemCard>
      </div>
    </DomainLibraryTemplate>
  </div></template>
