<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import {
  LuCompass,
  LuFolder,
  LuFolderMinus,
  LuFolderPlus,
  LuHeart,
  LuLayoutGrid,
  LuListChecks,
  LuPlus,
  LuTag,
  LuUploadCloud,
  LuUser,
  LuX,
} from 'vue-icons-plus/lu'
import { DomainLibraryTemplate, useLibraryViewMode } from '@/components/domain'
import ScrollStrip from '@/components/ui/ScrollStrip.vue'
import FilterChip from '@/components/domain/FilterChip.vue'
import LibrarySelectionBar from '@/components/domain/LibrarySelectionBar.vue'
import {
  Button,
  DropdownMenuItem,
} from '@/components/ui'
import { api } from '@/domains/book/api'
import BookCatalogBooksGrid from '@/domains/book/components/catalog/BookCatalogBooksGrid.vue'
import BookCatalogFilterSheet from '@/domains/book/components/catalog/BookCatalogFilterSheet.vue'
import BookShelfLayoutSheet, {
  type BookGridCols,
} from '@/domains/book/components/catalog/BookShelfLayoutSheet.vue'
import BookShelvesSheet from '@/domains/book/components/catalog/BookShelvesSheet.vue'
import { useBookLibraryCatalog } from '@/domains/book/composables/useBookLibraryCatalog'
import { useBookI18n as useI18n } from '@/domains/book/i18n'
import { useCatalogStore } from '@/domains/book/store'
import type { BookSummaryDto } from '@/domains/book/types'
import { usePushMediaToSync } from '@/composables/usePushMediaToSync'
import { useDialogStore } from '@/stores/dialog'
import { useSnackbarStore } from '@/stores/snackbar'

const GRID_COLS_STORAGE_KEY = 'xmedia:book:grid-cols'

function loadStoredGridCols(): BookGridCols {
  try {
    const raw = window.localStorage.getItem(GRID_COLS_STORAGE_KEY)
    if (raw === '3') return 3
    if (raw === '4') return 4
    if (raw === '5') return 5
  } catch {
    // ignore storage errors
  }
  return 'auto'
}

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
const catalogStore = useCatalogStore()
const dialogStore = useDialogStore()
const snackbarStore = useSnackbarStore()
const viewMode = useLibraryViewMode('book')
const {
  showPushAction,
  canPushMedia,
  pushing: pushingSync,
  pushMedia: pushMediaToSync,
} = usePushMediaToSync()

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

// Legado-style bookshelf state: grid columns, layout sheet, shelves sheet, batch selection
const gridCols = ref<BookGridCols>(loadStoredGridCols())
const layoutSheetOpen = ref(false)
const shelvesSheetOpen = ref(false)
const shelvesSheetMode = ref<'manage' | 'assign'>('manage')
const shelvesAssignBookIds = ref<string[]>([])
const shelvesAssignSubtitle = ref('')

const selectionMode = ref(false)
const selectedIds = ref<Set<string>>(new Set())
const batchBusy = ref(false)

function updateGridCols(next: BookGridCols): void {
  gridCols.value = next
  try {
    window.localStorage.setItem(GRID_COLS_STORAGE_KEY, String(next))
  } catch {
    // ignore storage errors
  }
}

const activeCustomShelfId = computed(() =>
  catalogStore.activeSection === 'shelf' ? catalogStore.activeShelfId : '',
)

const selectedCount = computed(() => selectedIds.value.size)

const hasToolbarChips = computed(
  () =>
    activeView.value !== 'items' ||
    catalogStore.filterFormats.length > 0 ||
    catalogStore.filterLibraryIds.length > 0 ||
    catalogStore.filterAuthors.length > 0 ||
    catalogStore.filterTags.length > 0,
)

const shelfGroupTabs = computed(() => [
  { key: 'all', section: 'all' as const, shelfId: '', label: t('nav.allBooks') },
  { key: 'recent', section: 'recent' as const, shelfId: '', label: t('nav.recentReading') },
  { key: 'favorites', section: 'favorites' as const, shelfId: '', label: t('nav.favorites') },
  ...catalogStore.shelves.map((sh) => ({
    key: `shelf-${sh.id}`,
    section: 'shelf' as const,
    shelfId: sh.id,
    label: sh.name,
  })),
])

function isShelfTabActive(tab: { section: string; shelfId: string }): boolean {
  if (tab.section === 'shelf') {
    return catalogStore.activeSection === 'shelf' && catalogStore.activeShelfId === tab.shelfId
  }
  return catalogStore.activeSection === tab.section
}

function selectShelfTab(tab: {
  section: 'all' | 'recent' | 'favorites' | 'shelf'
  shelfId: string
}): void {
  if (selectionMode.value) {
    selectedIds.value = new Set()
  }
  catalogStore.selectSection(tab.section, tab.shelfId)
}

function enterManageMode(): void {
  if (activeView.value !== 'items') {
    handleViewChange('items')
  }
  selectionMode.value = true
  selectedIds.value = new Set()
}

function exitManageMode(): void {
  selectionMode.value = false
  selectedIds.value = new Set()
}

function toggleBookSelection(bookId: string): void {
  const next = new Set(selectedIds.value)
  if (next.has(bookId)) next.delete(bookId)
  else next.add(bookId)
  selectedIds.value = next
}

function selectAllVisible(): void {
  const next = new Set(selectedIds.value)
  for (const b of catalogStore.books) {
    next.add(b.id)
  }
  selectedIds.value = next
}

function invertVisibleSelection(): void {
  const next = new Set(selectedIds.value)
  for (const b of catalogStore.books) {
    if (next.has(b.id)) next.delete(b.id)
    else next.add(b.id)
  }
  selectedIds.value = next
}

function openManageGroups(): void {
  shelvesSheetMode.value = 'manage'
  shelvesAssignBookIds.value = []
  shelvesAssignSubtitle.value = ''
  shelvesSheetOpen.value = true
}

function openAssignShelfForBook(book: BookSummaryDto): void {
  shelvesSheetMode.value = 'assign'
  shelvesAssignBookIds.value = [book.id]
  shelvesAssignSubtitle.value = book.metadata.title
  shelvesSheetOpen.value = true
}

function openAssignShelfForSelected(): void {
  const ids = Array.from(selectedIds.value)
  if (ids.length === 0) return
  shelvesSheetMode.value = 'assign'
  shelvesAssignBookIds.value = ids
  shelvesAssignSubtitle.value = t('catalog.selectedCount', { count: ids.length })
  shelvesSheetOpen.value = true
}

function handleSelectShelfFromSheet(shelfId: string): void {
  if (activeView.value !== 'items') {
    handleViewChange('items')
  }
  catalogStore.selectSection('shelf', shelfId)
}

async function handleBatchFavorite(favorite: boolean): Promise<void> {
  const ids = Array.from(selectedIds.value)
  if (ids.length === 0 || batchBusy.value) return
  batchBusy.value = true
  try {
    await api.batchBooks({ book_ids: ids, set_favorite: favorite })
    snackbarStore.show(t('catalog.batchUpdatedToast', { count: ids.length }))
    await handleCardMutated()
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    batchBusy.value = false
  }
}

async function handleBatchAddTags(): Promise<void> {
  const ids = Array.from(selectedIds.value)
  if (ids.length === 0 || batchBusy.value) return
  const raw = await dialogStore.prompt({
    title: t('catalog.batchAddTag'),
    message: t('catalog.batchTagPrompt'),
  })
  if (!raw || !raw.trim()) return
  const tags = raw
    .split(/[,，]/)
    .map((s) => s.trim())
    .filter(Boolean)
  if (tags.length === 0) return
  batchBusy.value = true
  try {
    await api.batchBooks({ book_ids: ids, add_tags: tags })
    snackbarStore.show(t('catalog.batchUpdatedToast', { count: ids.length }))
    await handleCardMutated()
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    batchBusy.value = false
  }
}

async function handleBatchRemoveFromShelf(): Promise<void> {
  const ids = Array.from(selectedIds.value)
  const shelfId = activeCustomShelfId.value
  if (ids.length === 0 || !shelfId || batchBusy.value) return
  const confirmed = await dialogStore.confirm({
    title: t('catalog.removeFromGroup'),
    message: t('catalog.batchRemoveFromShelfConfirm', { count: ids.length }),
    danger: true,
  })
  if (!confirmed) return
  batchBusy.value = true
  try {
    await Promise.all(ids.map((bid) => api.removeBookFromShelf(shelfId, bid)))
    selectedIds.value = new Set()
    snackbarStore.show(t('catalog.batchRemovedToast', { count: ids.length }))
    await handleCardMutated()
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    batchBusy.value = false
  }
}

async function handleBatchUnbind(): Promise<void> {
  const ids = Array.from(selectedIds.value)
  if (ids.length === 0 || batchBusy.value) return
  const confirmed = await dialogStore.confirm({
    title: globalT('pool.unbindConfirmTitle'),
    message: t('catalog.batchUnbindConfirm', { count: ids.length }),
    danger: true,
    confirmText: globalT('pool.unbindBtn'),
  })
  if (!confirmed) return
  batchBusy.value = true
  try {
    await Promise.all(ids.map((bid) => api.unbindItem(bid)))
    selectedIds.value = new Set()
    snackbarStore.show(t('catalog.batchRemovedToast', { count: ids.length }))
    await handleCardMutated()
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    batchBusy.value = false
  }
}

async function handleBatchPushToSync(): Promise<void> {
  const ids = Array.from(selectedIds.value)
  if (ids.length === 0 || batchBusy.value || pushingSync.value) return
  await pushMediaToSync(
    ids.map((id) => ({ kind: 'book' as const, id })),
    'book:batch',
  )
}

watch(activeView, (next) => {
  if (next !== 'items' && selectionMode.value) {
    exitManageMode()
  }
})
</script>

<template>
  <div
    class="px-4 pt-3 sm:px-6 sm:pt-3.5 lg:px-8"
    :class="selectionMode ? 'flex min-h-full flex-col gap-4 pb-2' : 'pb-5 sm:pb-6'"
  >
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
      :show-view-mode="false"
      :refreshing="manualRefreshing"
      :loading="templateLoading"
      skeleton-aspect="poster"
      :error="templateError"
      :empty="templateEmpty"
      :offer-upload-when-empty="catalogStore.activeSection === 'all' && !activeFilterCount && !searchInput.trim()"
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
      @retry="handleRefresh"
      @refresh="handleRefresh"
      @reset-filters="handleResetFilters"
    >

      <!-- Legado Top-Right Overflow Menu Items (书架管理 / 分组管理 / 书架布局) -->
      <template #actions-menu-extra>
        <DropdownMenuItem @select="selectionMode ? exitManageMode() : enterManageMode()">
          <LuListChecks class="size-4 text-muted-foreground" aria-hidden="true" />
          <span>{{ selectionMode ? t('catalog.exitManageMode') : t('catalog.manageShelfMode') }}</span>
        </DropdownMenuItem>
        <DropdownMenuItem @select="openManageGroups">
          <LuFolder class="size-4 text-muted-foreground" aria-hidden="true" />
          <span>{{ t('catalog.manageGroups') }}</span>
        </DropdownMenuItem>
        <DropdownMenuItem v-if="isShowingBooksGrid" @select="layoutSheetOpen = true">
          <LuLayoutGrid class="size-4 text-muted-foreground" aria-hidden="true" />
          <span>{{ t('catalog.shelfLayout') }}</span>
        </DropdownMenuItem>
      </template>

      <template v-if="hasToolbarChips" #toolbar-chips>
        <FilterChip
          v-if="activeView !== 'items'"
          :label="activeView === 'authors' ? t('catalog.viewAuthors') : t('catalog.viewTags')"
          @click="handleViewChange('items')"
        />
        <template v-if="isShowingBooksGrid">
          <FilterChip
            v-for="fmt in catalogStore.filterFormats"
            :key="`fmt-${fmt}`"
            :label="fmt.toUpperCase()"
            @click="removeFormatChip(fmt)"
          />
          <FilterChip
            v-for="libId in catalogStore.filterLibraryIds"
            :key="`lib-${libId}`"
            :label="resolveLibraryName(libId)"
            @click="removeLibraryChip(libId)"
          />
          <FilterChip
            v-for="author in catalogStore.filterAuthors"
            :key="`au-${author}`"
            :label="author"
            @click="removeAuthorChip(author)"
          />
          <Button
            v-if="catalogStore.filterTags.length > 1"
            size="xs"
            variant="default"
            class="h-7 shrink-0 rounded-md text-xs"
            @click="
              catalogStore.filterTagMode = catalogStore.filterTagMode === 'any' ? 'all' : 'any';
              triggerRefetch()
            "
          >
            <span>{{
              catalogStore.filterTagMode === 'all'
                ? t('search.tagModeAll')
                : t('search.tagModeAny')
            }}</span>
          </Button>
          <FilterChip
            v-for="tg in catalogStore.filterTags"
            :key="`tg-${tg}`"
            :label="`#${tg}`"
            @click="removeTagChip(tg)"
          />
        </template>
      </template>

      <template v-if="isShowingBooksGrid" #subheader>
        <!-- Single-Row Bookshelf Group Tab Strip + Group Management Shortcut -->
        <ScrollStrip data-library-tabs class="items-center gap-1.5">
          <button
            v-for="tab in shelfGroupTabs"
            :key="tab.key"
            type="button"
            :aria-current="isShelfTabActive(tab) ? 'true' : undefined"
            :title="tab.label"
            class="inline-flex h-10 max-w-[85%] shrink-0 sm:h-8 cursor-pointer items-center rounded-full px-3 text-xs font-medium transition-colors"
            :class="
              isShelfTabActive(tab)
                ? 'bg-primary text-primary-foreground shadow-2xs'
                : 'bg-muted/70 text-muted-foreground hover:bg-muted hover:text-foreground'
            "
            @click="selectShelfTab(tab)"
          >
            <span class="truncate">{{ tab.label }}</span>
          </button>

          <button
            type="button"
            class="inline-flex size-10 sm:size-8 shrink-0 cursor-pointer items-center justify-center rounded-full bg-muted/60 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
            :title="t('catalog.manageGroups')"
            :aria-label="t('catalog.manageGroups')"
            @click="openManageGroups"
          >
            <LuPlus class="size-3.5" aria-hidden="true" />
          </button>
        </ScrollStrip>
      </template>

      <template #filter-sheet>
        <BookCatalogFilterSheet
          :active-view="activeView"
          :view-options="viewModeOptions"
          @refetch="triggerRefetch"
          @change-view="handleViewChange"
        />
      </template>

      <template v-if="isShowingBooksGrid" #empty-actions>
        <Button
          v-if="activeFilterCount > 0 || searchInput.trim()"
          variant="secondary"
          @click="handleResetFilters"
        >
          {{ t('search.reset') }}
        </Button>
        <Button v-else-if="catalogStore.activeSection !== 'all'" @click="selectShelfTab({ section: 'all', shelfId: '' })">
          {{ t('nav.allBooks') }}
        </Button>
        <Button v-else variant="secondary" to="/book/explore">
          <LuCompass class="size-4 shrink-0" aria-hidden="true" />
          {{ globalT('nav.explore') }}
        </Button>
      </template>

      <div v-if="activeView === 'authors'" class="flex flex-wrap gap-2">
        <Button
          v-for="author in filteredAuthors"
          :key="author.name"
          size="xs"
          variant="outline"
          class="h-auto min-h-9 max-w-full whitespace-normal wrap-anywhere"
          @click="selectDimensionAuthor(author.name)"
        >
          <LuUser class="size-3.5 shrink-0" aria-hidden="true" />
          <span>{{ `${author.name} (${author.count})` }}</span>
        </Button>
      </div>
      <div v-else-if="activeView === 'tags'" class="flex flex-wrap gap-2">
        <Button
          v-for="tag in filteredTags"
          :key="tag.name"
          size="xs"
          variant="outline"
          class="h-auto min-h-9 max-w-full whitespace-normal wrap-anywhere"
          @click="selectDimensionTag(tag.name)"
        >
          <LuTag class="size-3.5 shrink-0" aria-hidden="true" />
          <span>{{ `#${tag.name} (${tag.count})` }}</span>
        </Button>
      </div>
      <BookCatalogBooksGrid
        v-else
        :books="catalogStore.books"
        :view-mode="viewMode"
        :grid-cols="gridCols"
        :selection-mode="selectionMode"
        :selected-ids="selectedIds"
        :active-shelf-id="activeCustomShelfId"
        @mutated="handleCardMutated"
        @toggle-select="toggleBookSelection"
        @assign-shelf="openAssignShelfForBook"
      />
    </DomainLibraryTemplate>

    <!-- Floating Bottom Batch Management Bar -->
    <Transition
      enter-active-class="transition duration-150 ease-out"
      enter-from-class="translate-y-4 opacity-0"
      enter-to-class="translate-y-0 opacity-100"
      leave-active-class="transition duration-120 ease-in"
      leave-from-class="translate-y-0 opacity-100"
      leave-to-class="translate-y-4 opacity-0"
    >
      <LibrarySelectionBar
        v-if="selectionMode && isShowingBooksGrid"
        :count-label="t('catalog.selectedCount', { count: selectedCount })"
        :select-all-label="t('catalog.selectAll')"
        :invert-label="t('catalog.invertSelection')"
        :done-label="t('catalog.exitManageMode')"
        @select-all="selectAllVisible"
        @invert="invertVisibleSelection"
        @done="exitManageMode"
      >
        <Button
          size="xs"
          variant="secondary"
          :disabled="selectedCount === 0 || batchBusy"
          @click="openAssignShelfForSelected"
        >
          <LuFolderPlus class="size-3.5 shrink-0" aria-hidden="true" />
          <span>{{ t('catalog.assignToGroup') }}</span>
        </Button>
        <Button
          size="xs"
          variant="secondary"
          :disabled="selectedCount === 0 || batchBusy"
          @click="handleBatchFavorite(true)"
        >
          <LuHeart class="size-3.5 shrink-0" aria-hidden="true" />
          <span>{{ t('catalog.batchStar') }}</span>
        </Button>
        <Button
          size="xs"
          variant="secondary"
          :disabled="selectedCount === 0 || batchBusy"
          @click="handleBatchAddTags"
        >
          <LuTag class="size-3.5 shrink-0" aria-hidden="true" />
          <span>{{ t('catalog.batchAddTagBtn') }}</span>
        </Button>
        <Button
          v-if="activeCustomShelfId"
          size="xs"
          variant="secondary"
          :disabled="selectedCount === 0 || batchBusy"
          @click="handleBatchRemoveFromShelf"
        >
          <LuFolderMinus class="size-3.5 shrink-0" aria-hidden="true" />
          <span>{{ t('catalog.removeFromGroup') }}</span>
        </Button>
        <Button
          v-if="showPushAction"
          size="xs"
          variant="secondary"
          :disabled="selectedCount === 0 || batchBusy || pushingSync || !canPushMedia"
          :title="!canPushMedia ? globalT('syncPush.adminOnlyHint') : undefined"
          @click="handleBatchPushToSync"
        >
          <LuUploadCloud class="size-3.5 shrink-0" aria-hidden="true" />
          <span>{{ pushingSync ? globalT('syncPush.pushingBtn') : globalT('syncPush.actionBtn') }}</span>
        </Button>
        <Button
          size="xs"
          variant="destructive"
          :disabled="selectedCount === 0 || batchBusy"
          @click="handleBatchUnbind"
        >
          <LuX class="size-3.5 shrink-0" aria-hidden="true" />
          <span>{{ t('catalog.batchRemoveShelf') }}</span>
        </Button>
      </LibrarySelectionBar>
    </Transition>

    <!-- Legado Group Management & Assign-to-Group Sheet -->
    <BookShelvesSheet
      v-model:open="shelvesSheetOpen"
      :mode="shelvesSheetMode"
      :book-ids="shelvesAssignBookIds"
      :subtitle="shelvesAssignSubtitle"
      @select-shelf="handleSelectShelfFromSheet"
      @mutated="handleCardMutated"
    />

    <!-- Legado Bookshelf Layout Sheet (List/Grid + Grid Columns + Sort) -->
    <BookShelfLayoutSheet
      v-model:open="layoutSheetOpen"
      :view-mode="viewMode"
      :grid-cols="gridCols"
      @update:view-mode="viewMode = $event"
      @update:grid-cols="updateGridCols"
      @refetch="triggerRefetch"
    />
  </div>
</template>
