<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import {
  LuCompass,
  LuTag,
  LuUser,
} from 'vue-icons-plus/lu'
import { DomainLibraryTemplate, useLibraryViewMode } from '@/components/domain'
import {
  Button,
} from '@/components/ui'
import BookContinueShelf from '@/domains/book/components/BookContinueShelf.vue'
import BookCatalogBooksGrid from '@/domains/book/components/catalog/BookCatalogBooksGrid.vue'
import BookCatalogFilterSheet from '@/domains/book/components/catalog/BookCatalogFilterSheet.vue'
import { useBookLibraryCatalog } from '@/domains/book/composables/useBookLibraryCatalog'
import { useBookI18n as useI18n } from '@/domains/book/i18n'
import { useCatalogStore } from '@/domains/book/store'

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
const catalogStore = useCatalogStore()
const viewMode = useLibraryViewMode('book')

const {
  activeView,
  searchInput,
  filterSheetOpen,
  manualRefreshing,
  viewModeOptions,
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
  handleViewChange,
  handleSearchSubmit,
  handleSearchClear,
  triggerRefetch,
  handlePageChange,
  handleResetFilters,
  selectDimensionAuthor,
  selectDimensionTag,
  removeFormatChip,
  removeLibraryChip,
  removeAuthorChip,
  removeTagChip,
  handleCardMutated,
  handleRefresh,
} = useBookLibraryCatalog({
  submitOnlineSearch: () => {},
  clearOnlineSearch: () => {},
})

const continueShelfRef = ref<InstanceType<typeof BookContinueShelf> | null>(null)

const hasToolbarChips = computed(
  () =>
    activeView.value !== 'items' ||
    catalogStore.filterFormats.length > 0 ||
    catalogStore.filterLibraryIds.length > 0 ||
    catalogStore.filterAuthors.length > 0 ||
    catalogStore.filterTags.length > 0,
)

const showContinueShelf = computed(
  () =>
    isShowingBooksGrid.value &&
    activeFilterCount.value === 0 &&
    !searchInput.value.trim() &&
    catalogStore.page === 1,
)

async function handleRefreshWithContinue(): Promise<void> {
  await Promise.allSettled([handleRefresh(), continueShelfRef.value?.refresh()])
}

</script>

<template><div class="px-4 pt-1 pb-5 sm:px-6 sm:pt-2.5 sm:pb-6 lg:px-8">
    <DomainLibraryTemplate
      domain="book"
      :title="t('catalog.title')"
      :count="headerCount"
      scope="local"
      :sync-scope-url="false"
      :show-scope-bar="false"
      :search-query="searchInput"
      show-search
      show-refresh
      :show-view-mode="isShowingBooksGrid"
      :refreshing="manualRefreshing"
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
      @update:search-query="searchInput = $event"
      @search-submit="handleSearchSubmit"
      @search-clear="handleSearchClear"
      @update:page="handlePageChange"
      @retry="handleRefreshWithContinue"
      @refresh="handleRefreshWithContinue"
      @reset-filters="handleResetFilters"
    >
      <template v-if="hasToolbarChips" #toolbar-chips>
        <Button size="xs" variant="default" v-if="activeView !== 'items'" class="h-7 rounded-md text-xs shrink-0"><span>{{ activeView === 'authors' ? t('catalog.viewAuthors') : t('catalog.viewTags') }}</span><span role="button" tabindex="0" class="ml-0.5 inline-flex size-4 items-center justify-center rounded-sm opacity-70 hover:opacity-100" @click.stop="handleViewChange('items')">×</span></Button><template v-if="isShowingBooksGrid">
          <Button size="xs" variant="default" v-for="fmt in catalogStore.filterFormats" :key="`fmt-${fmt}`" class="h-7 rounded-md text-xs shrink-0"><span>{{ fmt.toUpperCase() }}</span><span role="button" tabindex="0" class="ml-0.5 inline-flex size-4 items-center justify-center rounded-sm opacity-70 hover:opacity-100" @click.stop="removeFormatChip(fmt)">×</span></Button><Button size="xs" variant="default" v-for="libId in catalogStore.filterLibraryIds" :key="`lib-${libId}`" class="h-7 rounded-md text-xs shrink-0"><span>{{ resolveLibraryName(libId) }}</span><span role="button" tabindex="0" class="ml-0.5 inline-flex size-4 items-center justify-center rounded-sm opacity-70 hover:opacity-100" @click.stop="removeLibraryChip(libId)">×</span></Button><Button size="xs" variant="default" v-for="author in catalogStore.filterAuthors" :key="`au-${author}`" class="h-7 rounded-md text-xs shrink-0"><span>{{ author }}</span><span role="button" tabindex="0" class="ml-0.5 inline-flex size-4 items-center justify-center rounded-sm opacity-70 hover:opacity-100" @click.stop="removeAuthorChip(author)">×</span></Button><Button size="xs" variant="default" v-if="catalogStore.filterTags.length > 1" @click="
              catalogStore.filterTagMode = catalogStore.filterTagMode === 'any' ? 'all' : 'any';
              triggerRefetch()
            " class="h-7 rounded-md text-xs shrink-0"><span>{{ 
              catalogStore.filterTagMode === 'all'
                ? t('search.tagModeAll')
                : t('search.tagModeAny')
             }}</span></Button><Button size="xs" variant="default" v-for="tg in catalogStore.filterTags" :key="`tg-${tg}`" class="h-7 rounded-md text-xs shrink-0"><span>{{ `#${tg}` }}</span><span role="button" tabindex="0" class="ml-0.5 inline-flex size-4 items-center justify-center rounded-sm opacity-70 hover:opacity-100" @click.stop="removeTagChip(tg)">×</span></Button>
        </template>
      </template><template v-if="showContinueShelf" #subheader>
        <BookContinueShelf ref="continueShelfRef" />
      </template><template #filter-sheet>
        <BookCatalogFilterSheet
          :active-view="activeView"
          :view-options="viewModeOptions"
          @refetch="triggerRefetch"
          @change-view="handleViewChange"
        />
      </template><template v-if="isShowingBooksGrid" #empty-actions>
        <Button variant="secondary" v-if="activeFilterCount > 0 || searchInput.trim()" @click="handleResetFilters">{{ t('search.reset') }}</Button><Button variant="secondary" v-else to="/book/explore"><component :is="LuCompass" class="size-4 shrink-0" aria-hidden="true" />{{ globalT('nav.explore') }}</Button>
      </template><div v-if="activeView === 'authors'" class="flex flex-wrap gap-2">
        <Button size="xs" variant="outline" v-for="author in filteredAuthors" :key="author.name" @click="selectDimensionAuthor(author.name)" class="h-7 rounded-md text-xs"><component :is="LuUser" class="size-3.5 shrink-0" aria-hidden="true" /><span>{{ `${author.name} (${author.count})` }}</span></Button>
      </div><div v-else-if="activeView === 'tags'" class="flex flex-wrap gap-2">
        <Button size="xs" variant="outline" v-for="tag in filteredTags" :key="tag.name" @click="selectDimensionTag(tag.name)" class="h-7 rounded-md text-xs"><component :is="LuTag" class="size-3.5 shrink-0" aria-hidden="true" /><span>{{ `#${tag.name} (${tag.count})` }}</span></Button>
      </div><BookCatalogBooksGrid
        v-else
        :books="catalogStore.books"
        :view-mode="viewMode"
        @mutated="handleCardMutated"
      />
    </DomainLibraryTemplate>
  </div></template>
