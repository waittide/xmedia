<script setup lang="ts">
import { computed } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import { RouterLink } from 'vue-router'
import {
  LuBookOpen,
  LuCheck,
  LuCompass,
  LuHeart,
  LuImage,
  LuMoreVertical,
  LuPlay,
  LuTag,
  LuX,
} from 'vue-icons-plus/lu'
import { withAuthToken } from '@/api/client'
import {
  DomainLibraryTemplate,
  useLibraryViewMode,
} from '@/components/domain'
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
  MediaCoverImage,
} from '@/components/ui'
import ComicCatalogFilterSheet from '@/domains/comic/components/catalog/ComicCatalogFilterSheet.vue'
import { useComicLibraryCatalog } from '@/domains/comic/composables/useComicLibraryCatalog'
import { useComicI18n as useI18n } from '@/domains/comic/i18n'
import type { SeriesSummaryDto } from '@/domains/comic/types'
import { itemRoute, playRoute } from '@/sources'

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

type QuickPillKey = 'all' | 'in_progress' | 'unread' | 'completed' | 'ongoing'

const quickFilterPills = computed<Array<{ key: QuickPillKey; label: string }>>(() => [
  { key: 'all', label: t('series.all') },
  { key: 'in_progress', label: t('series.readInProgress') },
  { key: 'unread', label: t('series.readUnread') },
  { key: 'completed', label: t('series.readCompleted') },
  { key: 'ongoing', label: t('series.statusOngoing') },
])

function isQuickPillActive(key: QuickPillKey): boolean {
  if (key === 'all') return !readStatusFilter.value && !statusFilter.value
  if (key === 'ongoing') return statusFilter.value === 'ongoing' && !readStatusFilter.value
  return readStatusFilter.value === key && !statusFilter.value
}

function selectQuickPill(key: QuickPillKey): void {
  if (key === 'all') {
    updateQuery({ read_status: null, status: null })
  } else if (key === 'ongoing') {
    updateQuery({ read_status: null, status: 'ongoing' })
  } else {
    updateQuery({ read_status: key, status: null })
  }
}

function coverUrl(s: SeriesSummaryDto): string | null {
  return s.cover_url ? withAuthToken(s.cover_url) : null
}

function unreadCount(s: SeriesSummaryDto): number {
  return Math.max(0, s.chapter_count - s.completed_chapters)
}

function progressPercent(s: SeriesSummaryDto): number | null {
  if (s.chapter_count <= 0) return null
  if (s.completed_chapters > 0 && s.completed_chapters < s.chapter_count) {
    return Math.min(99, Math.max(2, Math.round((s.completed_chapters / s.chapter_count) * 100)))
  }
  if (s.continue_reading && s.continue_reading.total_pages > 0) {
    const pct = Math.round((s.continue_reading.current_page / s.continue_reading.total_pages) * 100)
    return pct > 0 ? Math.min(100, pct) : null
  }
  return null
}

function seriesDetailTo(s: SeriesSummaryDto) {
  return itemRoute({ scope: 'local', domain: 'comic', id: s.id })
}

function seriesPlayTo(s: SeriesSummaryDto) {
  if (!s.continue_reading) return null
  return playRoute(
    { scope: 'local', domain: 'comic', id: s.continue_reading.chapter_id },
    {
      position: s.continue_reading.current_page,
      duration: s.continue_reading.total_pages,
    },
  )
}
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
        <Button
          v-if="activeView !== 'items'"
          size="xs"
          variant="default"
          class="h-7 shrink-0 rounded-md text-xs"
        >
          <span>{{ viewOptions.find((o) => o.value === activeView)?.label ?? activeView }}</span>
          <span
            role="button"
            tabindex="0"
            class="ml-0.5 inline-flex size-4 items-center justify-center rounded-sm opacity-70 hover:opacity-100"
            @click.stop="handleViewChange('items')"
          >×</span>
        </Button>
        <Button
          v-for="chip in activeFilterChips"
          :key="chip.key"
          size="xs"
          variant="default"
          class="h-7 shrink-0 rounded-md text-xs"
        >
          <span>{{ chip.label }}</span>
          <span
            role="button"
            tabindex="0"
            class="ml-0.5 inline-flex size-4 items-center justify-center rounded-sm opacity-70 hover:opacity-100"
            @click.stop="removeFilterChip(chip.key)"
          >×</span>
        </Button>
        <Button
          v-if="activeFilterChips.length > 0"
          variant="ghost"
          size="sm"
          class="shrink-0"
          @click="resetLocalFilters"
        >
          {{ t('series.clearFilters') }}
        </Button>
      </template>

      <!-- Aidoku Single-Row Quick Filter Strip -->
      <template v-if="isLocalItemsView" #subheader>
        <div
          class="no-scrollbar -mx-4 mb-2.5 flex items-center gap-1.5 overflow-x-auto px-4 sm:mx-0 sm:px-0"
        >
          <button
            v-for="pill in quickFilterPills"
            :key="pill.key"
            type="button"
            class="inline-flex h-7.5 shrink-0 cursor-pointer items-center rounded-full px-3 text-xs font-medium transition-colors"
            :class="
              isQuickPillActive(pill.key)
                ? 'bg-primary text-primary-foreground shadow-2xs'
                : 'bg-muted/70 text-muted-foreground hover:bg-muted hover:text-foreground'
            "
            @click="selectQuickPill(pill.key)"
          >
            {{ pill.label }}
          </button>
        </div>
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
        <Button v-if="activeFilterChips.length > 0" variant="secondary" @click="resetLocalFilters">
          <LuX class="size-4 shrink-0" aria-hidden="true" />
          {{ t('series.clearFilters') }}
        </Button>
        <Button v-else variant="secondary" to="/comic/explore">
          <LuCompass class="size-4 shrink-0" aria-hidden="true" />
          {{ globalT('nav.explore') }}
        </Button>
      </template>

      <!-- Taxonomy Grid (Genres / Writers / Pencillers / Tags) -->
      <div
        v-if="isTaxonomyView"
        class="grid grid-cols-2 gap-2.5 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5"
      >
        <button
          v-for="item in taxonomyItems"
          :key="item.name"
          type="button"
          class="flex cursor-pointer items-center justify-between gap-2 rounded-lg bg-card px-3.5 py-2.5 text-left ring-1 ring-border/45 transition-colors hover:bg-muted"
          @click="selectTaxonomyValue(item.name)"
        >
          <span class="flex min-w-0 items-center gap-2 text-sm font-medium text-foreground">
            <LuTag class="size-3.5 shrink-0 text-primary" aria-hidden="true" />
            <span class="truncate">{{ activeView === 'tags' ? `#${item.name}` : item.name }}</span>
          </span>
          <span
            class="shrink-0 rounded-full bg-muted px-2 py-0.5 text-[11px] font-medium tabular-nums text-muted-foreground"
          >
            {{ item.count }}
          </span>
        </button>
      </div>

      <!-- Aidoku High-Density List Mode -->
      <div
        v-else-if="viewMode === 'list'"
        class="divide-y divide-border/35 overflow-hidden rounded-xl bg-card ring-1 ring-border/45"
      >
        <div
          v-for="s in seriesList"
          :key="s.id"
          class="group relative flex items-center gap-3 px-2.5 py-2 transition-colors hover:bg-muted/60 sm:px-3.5 sm:py-2.5"
        >
          <RouterLink
            :to="seriesDetailTo(s)"
            class="relative h-16 w-11 shrink-0 overflow-hidden rounded-md bg-muted shadow-xs ring-1 ring-black/10"
          >
            <MediaCoverImage
              :src="coverUrl(s)"
              :alt="s.title"
              aspect-class="h-full w-full"
              rounded="rounded-md"
              cover-style="plain"
              :fallback-icon="LuImage"
              fallback-icon-class="size-4 text-muted-foreground/50"
            />
          </RouterLink>

          <RouterLink :to="seriesDetailTo(s)" class="flex min-w-0 flex-1 flex-col gap-0.5 outline-none">
            <div class="flex items-center gap-1.5">
              <h3
                class="min-w-0 flex-1 truncate text-[13.5px] font-semibold leading-snug text-foreground group-hover:text-primary sm:text-sm"
              >
                {{ s.title }}
              </h3>
              <LuHeart
                v-if="s.is_favorite"
                class="size-3 shrink-0 fill-current text-rose-500"
                aria-hidden="true"
              />
              <span
                v-if="unreadCount(s) > 0"
                class="shrink-0 rounded-full bg-primary px-1.5 py-0.5 text-[10px] font-semibold leading-none tabular-nums text-primary-foreground"
              >
                {{ unreadCount(s) }}
              </span>
              <span
                v-else-if="s.chapter_count > 0"
                class="inline-flex size-4 shrink-0 items-center justify-center rounded-full bg-emerald-500/15 text-emerald-600 dark:text-emerald-400"
              >
                <LuCheck class="size-2.5" aria-hidden="true" />
              </span>
            </div>

            <p class="truncate text-[11.5px] text-muted-foreground">
              {{
                [
                  s.writers[0] || '',
                  s.chapter_count > 0 ? t('home.chaptersCount', { count: s.chapter_count }) : '',
                ]
                  .filter(Boolean)
                  .join(' · ')
              }}
            </p>

            <div v-if="s.continue_reading" class="mt-0.5 flex items-center gap-2">
              <span class="truncate text-[11px] text-primary">
                #{{ s.continue_reading.chapter_number }}
                {{ s.continue_reading.chapter_title ? `· ${s.continue_reading.chapter_title}` : '' }}
              </span>
              <div
                v-if="progressPercent(s) != null"
                class="h-1 w-14 shrink-0 overflow-hidden rounded-full bg-muted"
              >
                <div
                  class="h-full rounded-full bg-primary"
                  :style="{ width: `${progressPercent(s)}%` }"
                />
              </div>
            </div>
          </RouterLink>

          <div class="flex shrink-0 items-center gap-1" @click.stop>
            <Button
              v-if="seriesPlayTo(s)"
              variant="ghost"
              size="icon-sm"
              class="size-7 text-primary"
              :to="seriesPlayTo(s)!"
              :title="t('home.continueReading')"
            >
              <LuPlay class="size-3.5 fill-current" aria-hidden="true" />
            </Button>
            <DropdownMenu>
              <DropdownMenuTrigger as-child>
                <Button variant="ghost" size="icon-sm" class="size-7 text-muted-foreground">
                  <LuMoreVertical class="size-3.5" aria-hidden="true" />
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end" side="bottom">
                <DropdownMenuItem v-if="seriesPlayTo(s)" :to="seriesPlayTo(s)!">
                  <LuPlay class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                  <span class="flex-1 truncate">{{ t('home.continueReading') }}</span>
                </DropdownMenuItem>
                <DropdownMenuItem :to="seriesDetailTo(s)">
                  <LuBookOpen class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                  <span class="flex-1 truncate">{{ t('nav.allSeries') }}</span>
                </DropdownMenuItem>
                <DropdownMenuItem variant="destructive" @select="handleUnbindLocalSeries(s)">
                  <LuX class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                  <span class="flex-1 truncate">{{ globalT('pool.unbindBtn') }}</span>
                </DropdownMenuItem>
              </DropdownMenuContent>
            </DropdownMenu>
          </div>
        </div>
      </div>

      <!-- Aidoku Signature High-Density Overlay-Title Cover Grid (3–8 cols) -->
      <div
        v-else
        class="grid grid-cols-3 gap-2 sm:grid-cols-4 sm:gap-2.5 md:grid-cols-5 lg:grid-cols-6 xl:grid-cols-7 2xl:grid-cols-8"
      >
        <article
          v-for="s in seriesList"
          :key="s.id"
          class="group relative aspect-[2/3] overflow-hidden rounded-lg bg-muted shadow-xs ring-1 ring-black/15 transition-shadow duration-200 hover:shadow-md"
        >
          <RouterLink :to="seriesDetailTo(s)" class="block h-full w-full outline-none">
            <MediaCoverImage
              :src="coverUrl(s)"
              :alt="s.title"
              aspect-class="aspect-[2/3]"
              rounded="rounded-lg"
              cover-style="plain"
              :fallback-icon="LuImage"
              class="transition-transform duration-300 group-hover:scale-[1.04]"
            >
              <!-- Aidoku Top-Left Unread Chapters Badge -->
              <span
                v-if="unreadCount(s) > 0"
                class="pointer-events-none absolute top-1.5 left-1.5 rounded-md bg-primary px-1.5 py-0.5 text-[10px] font-bold leading-none tabular-nums text-primary-foreground shadow-sm"
              >
                {{ unreadCount(s) }}
              </span>
              <span
                v-else-if="s.chapter_count > 0"
                class="pointer-events-none absolute top-1.5 left-1.5 inline-flex size-4.5 items-center justify-center rounded-md bg-emerald-600/90 text-white shadow-sm"
              >
                <LuCheck class="size-3" aria-hidden="true" />
              </span>

              <!-- Bottom Gradient Overlay with Embedded 2-Line Crisp Title -->
              <div
                class="pointer-events-none absolute inset-x-0 bottom-0 bg-gradient-to-t from-black/90 via-black/50 to-transparent px-2 pt-8 pb-2"
              >
                <p class="line-clamp-2 text-[11.5px] font-semibold leading-tight text-white drop-shadow-xs sm:text-[12.5px]">
                  {{ s.title }}
                </p>
              </div>

              <!-- Thin Bottom Progress Line -->
              <div
                v-if="progressPercent(s) != null"
                class="pointer-events-none absolute right-0 bottom-0 left-0 h-[3px] bg-black/40"
              >
                <div
                  class="h-full bg-primary"
                  :style="{ width: `${progressPercent(s)}%` }"
                />
              </div>
            </MediaCoverImage>
          </RouterLink>

          <!-- Subtle Top-Right Action Trigger -->
          <div
            class="absolute top-1 right-1 opacity-90 sm:opacity-0 sm:transition-opacity sm:group-hover:opacity-100"
            @click.stop
          >
            <DropdownMenu>
              <DropdownMenuTrigger as-child>
                <button
                  type="button"
                  class="inline-flex size-6 cursor-pointer items-center justify-center rounded-full bg-black/55 text-white backdrop-blur-xs transition-colors hover:bg-black/80"
                >
                  <LuMoreVertical class="size-3.5" aria-hidden="true" />
                </button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end" side="bottom">
                <DropdownMenuItem v-if="seriesPlayTo(s)" :to="seriesPlayTo(s)!">
                  <LuPlay class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                  <span class="flex-1 truncate">{{ t('home.continueReading') }}</span>
                </DropdownMenuItem>
                <DropdownMenuItem variant="destructive" @select="handleUnbindLocalSeries(s)">
                  <LuX class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                  <span class="flex-1 truncate">{{ globalT('pool.unbindBtn') }}</span>
                </DropdownMenuItem>
              </DropdownMenuContent>
            </DropdownMenu>
          </div>
        </article>
      </div>
    </DomainLibraryTemplate>
  </div>
</template>
