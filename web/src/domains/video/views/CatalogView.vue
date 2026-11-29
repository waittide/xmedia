<script setup lang="ts">
import { computed } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import {
  LuCompass,
  LuSparkles,
  LuTag,
  LuX,
} from 'vue-icons-plus/lu'
import {
  DomainLibraryTemplate,
  mediaGridClassFor,
  mediaListClass,
  useLibraryViewMode,
} from '@/components/domain'
import {
  MdButton,
  MdChip,
} from '@/components/ui'
import VideoCatalogFilterSheet from '../components/catalog/VideoCatalogFilterSheet.vue'
import ShowCard from '../components/ShowCard.vue'
import VideoCard from '../components/VideoCard.vue'
import VideoMetadataModal from '../components/VideoMetadataModal.vue'
import { useVideoLibraryCatalog } from '../composables/useVideoLibraryCatalog'
import { useVideoI18n as useI18n } from '../i18n'

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
const viewMode = useLibraryViewMode('video')

const {
  filterSheetOpen,
  editingVideo,
  videos,
  shows,
  manualRefreshing,
  activeView,
  selectedLibrary,
  selectedGenre,
  selectedTag,
  kindFilter,
  sortKey,
  routeQueryQ,
  searchInput,
  viewChipOptions,
  sortOptions,
  activeLibraryName,
  activeFilterCount,
  showVideoSort,
  filteredGenres,
  filteredTags,
  pageTitle,
  pageCount,
  templateLoading,
  templateError,
  templateEmpty,
  emptyTitle,
  emptyDescription,
  skeletonAspect,
  updateLibraryQuery,
  handleViewChange,
  handleSortChange,
  handleResetFilters,
  handleSearchUpdate,
  handleSearchSubmit,
  handleSearchClear,
  fetchActiveData,
  handleRefresh,
} = useVideoLibraryCatalog({
  submitOnlineKeyword: () => {},
  clearOnlineKeyword: () => {},
  refreshOnlineSearch: async () => {},
})

const hasToolbarChips = computed(
  () =>
    activeView.value !== 'items' ||
    Boolean(activeLibraryName.value) ||
    Boolean(selectedGenre.value) ||
    Boolean(selectedTag.value),
)
</script>

<template>
  <div class="px-4 pt-1 pb-5 sm:px-6 sm:pt-2.5 sm:pb-6 lg:px-8">
    <DomainLibraryTemplate
      domain="video"
      :title="pageTitle"
      :count="pageCount"
      scope="local"
      :sync-scope-url="false"
      :show-scope-bar="false"
      show-refresh
      :show-view-mode="activeView !== 'genres' && activeView !== 'tags'"
      :refreshing="manualRefreshing"
      :search-query="searchInput"
      :search-placeholder="t('common.filterPlaceholder')"
      :loading="templateLoading"
      :skeleton-aspect="skeletonAspect"
      :error="templateError"
      :empty="templateEmpty"
      :empty-title="emptyTitle"
      :empty-description="emptyDescription"
      :filter-sheet-open="filterSheetOpen"
      :active-filter-count="activeFilterCount"
      @update:search-query="handleSearchUpdate"
      @search-submit="handleSearchSubmit"
      @search-clear="handleSearchClear"
      @retry="fetchActiveData"
      @refresh="handleRefresh"
      @update:filter-sheet-open="filterSheetOpen = $event"
      @reset-filters="handleResetFilters"
    >
      <template v-if="hasToolbarChips" #toolbar-chips>
        <MdChip
          v-if="activeView !== 'items'"
          class="shrink-0"
          variant="input"
          :label="viewChipOptions.find((o) => o.value === activeView)?.label ?? activeView"
          selected
          removable
          hide-check
          @remove="handleViewChange('items')"
        />

        <MdChip
          v-if="activeLibraryName"
          class="shrink-0"
          variant="input"
          :label="activeLibraryName"
          removable
          @remove="updateLibraryQuery({ library: null })"
        />
        <MdChip
          v-if="selectedGenre"
          class="shrink-0"
          variant="input"
          :label="selectedGenre"
          removable
          @remove="updateLibraryQuery({ genre: null })"
        />
        <MdChip
          v-if="selectedTag"
          class="shrink-0"
          variant="input"
          :label="`#${selectedTag}`"
          removable
          @remove="updateLibraryQuery({ tag: null })"
        />
      </template>

      <template #filter-sheet>
        <VideoCatalogFilterSheet
          :selected-library="selectedLibrary"
          :selected-genre="selectedGenre"
          :selected-tag="selectedTag"
          :kind-filter="kindFilter"
          :sort-key="sortKey"
          :sort-options="sortOptions"
          :active-view="activeView"
          :view-options="viewChipOptions"
          :show-video-sort="showVideoSort"
          @patch-query="updateLibraryQuery"
          @sort-change="handleSortChange"
          @change-view="handleViewChange"
        />
      </template>

      <div
        v-if="activeView === 'genres' || activeView === 'tags'"
        class="flex flex-wrap gap-2"
      >
        <MdChip
          v-for="item in activeView === 'genres' ? filteredGenres : filteredTags"
          :key="item.name"
          variant="assist"
          :icon="activeView === 'genres' ? LuSparkles : LuTag"
          :label="`${activeView === 'tags' ? '#' : ''}${item.name} (${item.count})`"
          @click="
            updateLibraryQuery(
              activeView === 'genres'
                ? { genre: item.name, view: null }
                : { tag: item.name, view: null },
            )
          "
        />
      </div>

      <div
        v-else-if="activeView === 'shows'"
        :class="viewMode === 'list' ? mediaListClass() : mediaGridClassFor('poster')"
      >
        <ShowCard
          v-for="sh in shows"
          :key="sh.id"
          :show="sh"
          :layout="viewMode === 'list' ? 'horizontal' : 'vertical'"
          @unbound="fetchActiveData"
        />
      </div>

      <div
        v-else
        :class="viewMode === 'list' ? mediaListClass() : mediaGridClassFor('video')"
      >
        <VideoCard
          v-for="v in videos"
          :key="v.id"
          :video="v"
          :layout="viewMode === 'list' ? 'horizontal' : 'vertical'"
          @edit="editingVideo = $event"
          @deleted="fetchActiveData"
          @updated="fetchActiveData"
        />
      </div>

      <template #empty-actions>
        <MdButton
          v-if="activeFilterCount > 0 || routeQueryQ"
          variant="tonal"
          :icon="LuX"
          @click="
            handleSearchClear();
            handleResetFilters()
          "
        >
          {{ globalT('common.clearFilters') }}
        </MdButton>
        <MdButton
          v-else
          variant="tonal"
          :icon="LuCompass"
          to="/video/explore"
        >
          {{ globalT('nav.explore') }}
        </MdButton>
      </template>
    </DomainLibraryTemplate>

    <VideoMetadataModal
      :open="editingVideo !== null"
      :video="editingVideo"
      @close="editingVideo = null"
      @saved="fetchActiveData"
    />
  </div>
</template>
