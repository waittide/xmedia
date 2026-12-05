<script setup lang="ts">
import { computed, ref } from 'vue'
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
  Button,
} from '@/components/ui'
import VideoCatalogFilterSheet from '../components/catalog/VideoCatalogFilterSheet.vue'
import ShowCard from '../components/ShowCard.vue'
import VideoCard from '../components/VideoCard.vue'
import VideoContinueShelf from '../components/VideoContinueShelf.vue'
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
  catalogEntries,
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

const continueShelfRef = ref<InstanceType<typeof VideoContinueShelf> | null>(null)

const hasToolbarChips = computed(
  () =>
    activeView.value !== 'items' ||
    Boolean(activeLibraryName.value) ||
    Boolean(selectedGenre.value) ||
    Boolean(selectedTag.value),
)

const showContinueShelf = computed(
  () =>
    activeView.value === 'items' &&
    activeFilterCount.value === 0 &&
    !routeQueryQ.value.trim(),
)

async function handleRefreshWithContinue(): Promise<void> {
  await Promise.allSettled([handleRefresh(), continueShelfRef.value?.refresh()])
}
</script>

<template><div class="px-4 pt-1 pb-5 sm:px-6 sm:pt-2.5 sm:pb-6 lg:px-8">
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
      @refresh="handleRefreshWithContinue"
      @update:filter-sheet-open="filterSheetOpen = $event"
      @reset-filters="handleResetFilters"
    >
      <template v-if="hasToolbarChips" #toolbar-chips>
        <Button size="xs" variant="default" v-if="activeView !== 'items'" class="h-7 rounded-md text-xs shrink-0"><span>{{ viewChipOptions.find((o) => o.value === activeView)?.label ?? activeView }}</span><span role="button" tabindex="0" class="ml-0.5 inline-flex size-4 items-center justify-center rounded-sm opacity-70 hover:opacity-100" @click.stop="handleViewChange('items')">×</span></Button><Button size="xs" variant="outline" v-if="activeLibraryName" class="h-7 rounded-md text-xs shrink-0"><span>{{ activeLibraryName }}</span><span role="button" tabindex="0" class="ml-0.5 inline-flex size-4 items-center justify-center rounded-sm opacity-70 hover:opacity-100" @click.stop="updateLibraryQuery({ library: null })">×</span></Button><Button size="xs" variant="outline" v-if="selectedGenre" class="h-7 rounded-md text-xs shrink-0"><span>{{ selectedGenre }}</span><span role="button" tabindex="0" class="ml-0.5 inline-flex size-4 items-center justify-center rounded-sm opacity-70 hover:opacity-100" @click.stop="updateLibraryQuery({ genre: null })">×</span></Button><Button size="xs" variant="outline" v-if="selectedTag" class="h-7 rounded-md text-xs shrink-0"><span>{{ `#${selectedTag}` }}</span><span role="button" tabindex="0" class="ml-0.5 inline-flex size-4 items-center justify-center rounded-sm opacity-70 hover:opacity-100" @click.stop="updateLibraryQuery({ tag: null })">×</span></Button>
      </template><template v-if="showContinueShelf" #subheader>
        <VideoContinueShelf ref="continueShelfRef" />
      </template><template #filter-sheet>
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
      </template><div
        v-if="activeView === 'genres' || activeView === 'tags'"
        class="flex flex-wrap gap-2"
      >
        <Button size="xs" variant="outline" v-for="item in activeView === 'genres' ? filteredGenres : filteredTags" :key="item.name" @click="
            updateLibraryQuery(
              activeView === 'genres'
                ? { genre: item.name, view: null }
                : { tag: item.name, view: null },
            )
          " class="h-7 rounded-md text-xs"><component :is="activeView === 'genres' ? LuSparkles : LuTag" class="size-3.5 shrink-0" aria-hidden="true" /><span>{{ `${activeView === 'tags' ? '#' : ''}${item.name} (${item.count})` }}</span></Button>
      </div><div
        v-else-if="activeView === 'items'"
        :class="viewMode === 'list' ? mediaListClass() : mediaGridClassFor('poster')"
      >
        <template v-for="entry in catalogEntries" :key="entry.key">
          <ShowCard
            v-if="entry.kind === 'show'"
            :show="entry.show"
            :layout="viewMode === 'list' ? 'horizontal' : 'vertical'"
            @unbound="fetchActiveData"
          />
          <VideoCard
            v-else
            :video="entry.video"
            aspect="poster"
            :layout="viewMode === 'list' ? 'horizontal' : 'vertical'"
            @edit="editingVideo = $event"
            @deleted="fetchActiveData"
            @updated="fetchActiveData"
          />
        </template>
      </div><div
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
      </div><div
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
      </div><template #empty-actions>
        <Button variant="secondary" v-if="activeFilterCount > 0 || routeQueryQ" @click="
            handleSearchClear();
            handleResetFilters()
          "><component :is="LuX" class="size-4 shrink-0" aria-hidden="true" />{{ globalT('common.clearFilters') }}</Button><Button variant="secondary" v-else to="/video/explore"><component :is="LuCompass" class="size-4 shrink-0" aria-hidden="true" />{{ globalT('nav.explore') }}</Button>
      </template>
    </DomainLibraryTemplate><VideoMetadataModal
      :open="editingVideo !== null"
      :video="editingVideo"
      @close="editingVideo = null"
      @saved="fetchActiveData"
    />
  </div></template>
