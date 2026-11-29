<script setup lang="ts">
import { ref } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import {
  LuArrowDown,
  LuArrowUp,
  LuRefreshCw,
  LuTag,
  LuUpload,
  LuUser,
} from 'vue-icons-plus/lu'
import { DomainLibraryTemplate, DomainPoolSection } from '@/components/domain'
import RemoteOpdsBrowser from '@/components/remote/RemoteOpdsBrowser.vue'
import {
  MdButton,
  MdChip,
  MdIconButton,
  MdSelect,
} from '@/components/ui'
import BookCatalogBooksGrid from '@/domains/book/components/catalog/BookCatalogBooksGrid.vue'
import BookCatalogFilterSheet from '@/domains/book/components/catalog/BookCatalogFilterSheet.vue'
import OnlineBookSearchSection from '@/domains/book/components/OnlineBookSearchSection.vue'
import { useBookLibraryCatalog } from '@/domains/book/composables/useBookLibraryCatalog'
import { useBookI18n as useI18n } from '@/domains/book/i18n'
import { useCatalogStore } from '@/domains/book/store'
import { useAuthStore } from '@/stores/auth'

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
const authStore = useAuthStore()
const catalogStore = useCatalogStore()

const templateRef = ref<InstanceType<typeof DomainLibraryTemplate> | null>(null)
const onlineSearchRef = ref<InstanceType<typeof OnlineBookSearchSection> | null>(null)

const {
  sourceFilter,
  activeScope,
  onlineSourceId,
  activeView,
  searchInput,
  filterSheetOpen,
  manualRefreshing,
  isLocalScope,
  isPoolScope,
  isOnlineScope,
  isRemoteScope,
  selectedRemoteSourceId,
  viewModeOptions,
  sortOptions,
  isShowingBooksGrid,
  activeFilterCount,
  totalPages,
  filteredAuthors,
  filteredTags,
  headerCount,
  templateLoading,
  templateError,
  templateEmpty,
  emptyTitle,
  emptyDescription,
  resolveLibraryName,
  handleScopeChange,
  handleViewChange,
  handleSearchSubmit,
  handleSearchClear,
  handleOnlineKeywordSync,
  handleOnlineSourceSync,
  handleRemoteSourceChange,
  goRemoteSettings,
  triggerRefetch,
  handleSortByChange,
  handlePageChange,
  handleResetFilters,
  selectDimensionAuthor,
  selectDimensionTag,
  removeFormatChip,
  removeLibraryChip,
  removeAuthorChip,
  removeTagChip,
  toggleSortOrder,
  handleCardMutated,
  handlePoolChanged,
  handleRefresh,
} = useBookLibraryCatalog({
  submitOnlineSearch: (q) => {
    void onlineSearchRef.value?.submitSearch(q)
  },
  clearOnlineSearch: () => {
    onlineSearchRef.value?.clearSearch()
  },
})

function triggerUpload(): void {
  templateRef.value?.triggerUpload()
}
</script>

<template>
  <div class="px-4 pt-0.5 pb-5 sm:px-6 sm:pt-2 sm:pb-6 lg:px-8">
    <DomainLibraryTemplate
      ref="templateRef"
      domain="book"
      :title="t('catalog.title')"
      :count="headerCount"
      :scope="activeScope"
      :sync-scope-url="false"
      :show-scope-bar="true"
      :show-remote-scope="sourceFilter.hasRemoteSources.value || isRemoteScope"
      :search-query="searchInput"
      :search-placeholder="
        isOnlineScope
          ? t('online.searchPlaceholder')
          : isPoolScope
            ? globalT('pool.searchPlaceholder', { domain: globalT('app.domains.book') })
            : undefined
      "
      :show-search="!isRemoteScope"
      :loading="templateLoading"
      skeleton-aspect="poster"
      :error="templateError"
      :empty="templateEmpty"
      :empty-title="emptyTitle"
      :empty-description="emptyDescription"
      :page="isShowingBooksGrid ? catalogStore.page : 1"
      :page-size="catalogStore.pageSize"
      :total="isShowingBooksGrid ? catalogStore.total : null"
      :total-pages="isShowingBooksGrid ? totalPages : null"
      v-model:filter-sheet-open="filterSheetOpen"
      :active-filter-count="activeFilterCount"
      @scope-change="handleScopeChange"
      @update:search-query="searchInput = $event"
      @search-submit="handleSearchSubmit"
      @search-clear="handleSearchClear"
      @update:page="handlePageChange"
      @retry="handleRefresh"
      @reset-filters="handleResetFilters"
    >
      <template v-if="isLocalScope" #toolbar-chips>
        <MdChip
          v-for="opt in viewModeOptions"
          :key="opt.value"
          class="shrink-0"
          variant="filter"
          :label="opt.label"
          :selected="activeView === opt.value"
          hide-check
          @click="handleViewChange(opt.value)"
        />

        <template v-if="isShowingBooksGrid">
          <MdChip
            v-for="fmt in catalogStore.filterFormats"
            :key="`fmt-${fmt}`"
            class="shrink-0"
            variant="input"
            selected
            :label="fmt.toUpperCase()"
            @remove="removeFormatChip(fmt)"
          />
          <MdChip
            v-for="libId in catalogStore.filterLibraryIds"
            :key="`lib-${libId}`"
            class="shrink-0"
            variant="input"
            selected
            :label="resolveLibraryName(libId)"
            @remove="removeLibraryChip(libId)"
          />
          <MdChip
            v-for="author in catalogStore.filterAuthors"
            :key="`au-${author}`"
            class="shrink-0"
            variant="input"
            selected
            :label="author"
            @remove="removeAuthorChip(author)"
          />
          <MdChip
            v-if="catalogStore.filterTags.length > 1"
            class="shrink-0"
            variant="filter"
            selected
            hide-check
            :label="
              catalogStore.filterTagMode === 'all'
                ? t('search.tagModeAll')
                : t('search.tagModeAny')
            "
            @click="
              catalogStore.filterTagMode = catalogStore.filterTagMode === 'any' ? 'all' : 'any';
              triggerRefetch()
            "
          />
          <MdChip
            v-for="tg in catalogStore.filterTags"
            :key="`tg-${tg}`"
            class="shrink-0"
            variant="input"
            selected
            :label="`#${tg}`"
            @remove="removeTagChip(tg)"
          />
        </template>
      </template>

      <template v-if="isLocalScope" #toolbar-trailing>
        <template v-if="isShowingBooksGrid">
          <div class="hidden w-36 sm:block">
            <MdSelect
              :model-value="catalogStore.sortBy"
              :options="sortOptions"
              size="sm"
              @update:model-value="handleSortByChange"
            />
          </div>

          <MdIconButton
            class="hidden sm:inline-flex"
            variant="standard"
            size="sm"
            :icon="catalogStore.sortOrder === 'desc' ? LuArrowDown : LuArrowUp"
            :aria-label="
              catalogStore.sortOrder === 'desc' ? t('catalog.sortDesc') : t('catalog.sortAsc')
            "
            :tooltip="
              catalogStore.sortOrder === 'desc' ? t('catalog.sortDesc') : t('catalog.sortAsc')
            "
            @click="toggleSortOrder"
          />
        </template>

        <MdIconButton
          variant="standard"
          size="sm"
          :icon="LuRefreshCw"
          :loading="manualRefreshing"
          :aria-label="globalT('common.refresh')"
          :tooltip="globalT('common.refresh')"
          @click="handleRefresh"
        />
      </template>

      <template v-if="isShowingBooksGrid" #filter-sheet>
        <BookCatalogFilterSheet @refetch="triggerRefetch" />
      </template>

      <template v-if="isShowingBooksGrid" #empty-actions>
        <MdButton
          v-if="activeFilterCount > 0 || searchInput.trim()"
          variant="tonal"
          @click="handleResetFilters"
        >
          {{ t('search.reset') }}
        </MdButton>
        <MdButton
          v-if="authStore.isAdmin"
          variant="filled"
          :icon="LuUpload"
          @click="triggerUpload"
        >
          {{ t('catalog.uploadBooks') }}
        </MdButton>
      </template>

      <DomainPoolSection
        v-if="isPoolScope"
        domain="book"
        :search-query="searchInput"
        @changed="handlePoolChanged"
      />

      <OnlineBookSearchSection
        v-else-if="isOnlineScope"
        ref="onlineSearchRef"
        :keyword="searchInput"
        :initial-source-id="onlineSourceId"
        :show-search-input="false"
        @update:keyword="handleOnlineKeywordSync"
        @update:source-id="handleOnlineSourceSync"
      />

      <RemoteOpdsBrowser
        v-else-if="isRemoteScope"
        :selected-source-id="selectedRemoteSourceId"
        :active="true"
        @update:selected-source-id="handleRemoteSourceChange"
        @add-source="goRemoteSettings"
      />

      <template v-else>
        <div v-if="activeView === 'authors'" class="flex flex-wrap gap-2">
          <MdChip
            v-for="author in filteredAuthors"
            :key="author.name"
            variant="assist"
            :icon="LuUser"
            :label="`${author.name} (${author.count})`"
            @click="selectDimensionAuthor(author.name)"
          />
        </div>

        <div v-else-if="activeView === 'tags'" class="flex flex-wrap gap-2">
          <MdChip
            v-for="tag in filteredTags"
            :key="tag.name"
            variant="assist"
            :icon="LuTag"
            :label="`#${tag.name} (${tag.count})`"
            @click="selectDimensionTag(tag.name)"
          />
        </div>

        <BookCatalogBooksGrid
          v-else
          :books="catalogStore.books"
          @mutated="handleCardMutated"
        />
      </template>
    </DomainLibraryTemplate>
  </div>
</template>
