<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import { LuCompass, LuPlay, LuPlus, LuRadio, LuShuffle, LuTag } from 'vue-icons-plus/lu'
import {
  DomainLibraryTemplate,
  mediaGridClassFor,
  mediaListClass,
  useLibraryViewMode,
} from '@/components/domain'
import {
  Button,
} from '@/components/ui'
import AlbumCard from '../components/AlbumCard.vue'
import ArtistCard from '../components/ArtistCard.vue'
import LibraryArtistPanel from '../components/LibraryArtistPanel.vue'
import MusicCatalogFilterSheet from '../components/MusicCatalogFilterSheet.vue'
import MusicPlaylistHub from '../components/MusicPlaylistHub.vue'
import TrackTable from '../components/TrackTable.vue'
import {
  useMusicLibraryCatalog,
  type MusicViewMode,
} from '../composables/useMusicLibraryCatalog'
import { useMusicI18n as useI18n } from '../i18n'
import { usePlayerStore } from '../player'
import type { ArtistRoleFilter } from '../types'

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
const playerStore = usePlayerStore()
const viewMode = useLibraryViewMode('music')

const manualRefreshing = ref(false)
const playlistHubRef = ref<InstanceType<typeof MusicPlaylistHub> | null>(null)

const {
  musicStore,
  activeArtistId,
  isSubDetailView,
  activeView,
  selectedLibrary,
  selectedGenre,
  selectedTag,
  committedQuery,
  tracksSortKey,
  albumListType,
  artistRoleFilter,
  searchInput,
  filterSheetOpen,
  loading,
  fetchError,
  tracks,
  albums,
  artists,
  isLocalCatalogMode,
  viewChips,
  activeLibraryName,
  filteredGenres,
  filteredTags,
  pageTitle,
  headerCount,
  activeFilterCount,
  libraryOptions,
  genreOptions,
  tagOptions,
  trackSortOptions,
  albumTypeOptions,
  artistRoleOptions,
  activePagination,
  isLocalCatalogEmpty,
  searchPlaceholder,
  updateQuery,
  clearDebounce,
  handleSearchInputUpdate,
  fetchLocalCatalog,
} = useMusicLibraryCatalog()

const hasToolbarChips = computed(
  () =>
    isLocalCatalogMode.value &&
    (activeView.value !== 'playlists' ||
      Boolean(selectedLibrary.value && activeLibraryName.value) ||
      Boolean(selectedGenre.value) ||
      Boolean(selectedTag.value)),
)

function handleViewChange(nextView: MusicViewMode): void {
  const patch: Record<string, string | null> = {
    view: nextView === 'playlists' ? null : nextView,
    sort: null,
    order: null,
  }
  if (
    nextView === 'playlists' ||
    nextView === 'artists' ||
    nextView === 'genres' ||
    nextView === 'tags'
  ) {
    patch.library = null
    patch.genre = null
    patch.tag = null
  } else if (nextView === 'items') {
    patch.tag = null
  }
  updateQuery(patch, true)
}

function handleTrackSortChange(val: string): void {
  const [sort, order] = val.split(':')
  updateQuery(
    {
      sort: sort === 'created_at' && order === 'desc' ? null : sort || null,
      order: sort === 'created_at' && order === 'desc' ? null : order || null,
    },
    true,
  )
}

function handleAlbumSortChange(val: string): void {
  updateQuery({ sort: val === 'newest' ? null : val, order: null }, true)
}

function handleArtistRoleChange(val: string): void {
  artistRoleFilter.value = val as ArtistRoleFilter
  updateQuery({}, true)
  void fetchLocalCatalog()
}

function resetAllFilters(): void {
  updateQuery({ view: null, library: null, genre: null, tag: null, sort: null, order: null }, true)
}

function handleSearchSubmit(val: string): void {
  clearDebounce()
  const trimmed = val.trim()
  if (trimmed !== committedQuery.value) {
    updateQuery({ q: trimmed || null }, true)
  } else if (isLocalCatalogMode.value) {
    void fetchLocalCatalog()
  }
}

function handleSearchClear(): void {
  clearDebounce()
  searchInput.value = ''
  updateQuery({ q: null }, true)
}

async function handleRefresh(): Promise<void> {
  if (manualRefreshing.value) return
  manualRefreshing.value = true
  try {
    const tasks: Array<Promise<unknown>> = [musicStore.refreshSidebar()]
    if (activeView.value === 'playlists' && playlistHubRef.value) {
      tasks.push(playlistHubRef.value.refresh())
    } else {
      tasks.push(fetchLocalCatalog())
    }
    await Promise.allSettled(tasks)
  } finally {
    manualRefreshing.value = false
  }
}

function handleTagsUpdated(payload: { trackId: string; tags: string[] }): void {
  tracks.value = tracks.value.map((tr) =>
    tr.id === payload.trackId ? { ...tr, tags: payload.tags } : tr,
  )
}
</script>

<template><div class="px-4 pt-3 pb-5 sm:px-6 sm:pt-3.5 sm:pb-6 lg:px-8">
    <DomainLibraryTemplate
      domain="music"
      :title="pageTitle"
      :count="headerCount"
      scope="local"
      :sync-scope-url="false"
      :show-scope-bar="false"
      :show-search="!isSubDetailView"
      :show-refresh="isLocalCatalogMode"
      :show-view-mode="isLocalCatalogMode && (activeView === 'items' || activeView === 'artists')"
      :refreshing="manualRefreshing"
      :search-query="searchInput"
      :search-placeholder="searchPlaceholder"
      :loading="isLocalCatalogMode ? loading : false"
      :skeleton-mode="activeView === 'tracks' || viewMode === 'list' ? 'list' : 'grid'"
      skeleton-aspect="square"
      :error="isLocalCatalogMode ? fetchError : null"
      :empty="isLocalCatalogEmpty"
      :page="activePagination.page"
      :page-size="activePagination.pageSize"
      :total="activePagination.total"
      :total-pages="activePagination.totalPages"
      :filter-sheet-open="filterSheetOpen"
      :active-filter-count="activeFilterCount"
      @update:search-query="handleSearchInputUpdate"
      @search-submit="handleSearchSubmit"
      @search-clear="handleSearchClear"
      @update:page="updateQuery({ page: $event > 1 ? String($event) : null })"
      @update:filter-sheet-open="filterSheetOpen = $event"
      @reset-filters="resetAllFilters"
      @retry="fetchLocalCatalog"
      @refresh="handleRefresh"
    >
      <template v-if="isLocalCatalogMode && activeView === 'playlists'" #toolbar-trailing>
        <Button
          size="xs"
          variant="secondary"
          class="h-8 rounded-full px-3 text-xs"
          :title="t('playlist.createBtn')"
          :aria-label="t('playlist.createBtn')"
          @click="playlistHubRef?.openCreatePlaylist()"
        >
          <LuPlus class="size-3.5 shrink-0" aria-hidden="true" />
          <span class="hidden sm:inline">{{ t('playlist.createBtn') }}</span>
        </Button>
      </template>
      <template v-if="hasToolbarChips" #toolbar-chips>
        <Button size="xs" variant="default" v-if="activeView !== 'playlists'" class="h-7 rounded-md text-xs shrink-0"><span>{{ viewChips.find((c) => c.value === activeView)?.label ?? activeView }}</span><span role="button" tabindex="0" class="ml-0.5 inline-flex size-4 items-center justify-center rounded-sm opacity-70 hover:opacity-100" @click.stop="handleViewChange('playlists')">×</span></Button><Button size="xs" variant="default" v-if="selectedLibrary && activeLibraryName" class="h-7 rounded-md text-xs shrink-0"><span>{{ activeLibraryName }}</span><span role="button" tabindex="0" class="ml-0.5 inline-flex size-4 items-center justify-center rounded-sm opacity-70 hover:opacity-100" @click.stop="updateQuery({ library: null }, true)">×</span></Button><Button size="xs" variant="default" v-if="selectedGenre" class="h-7 rounded-md text-xs shrink-0"><span>{{ selectedGenre }}</span><span role="button" tabindex="0" class="ml-0.5 inline-flex size-4 items-center justify-center rounded-sm opacity-70 hover:opacity-100" @click.stop="updateQuery({ genre: null }, true)">×</span></Button><Button size="xs" variant="default" v-if="selectedTag" class="h-7 rounded-md text-xs shrink-0"><span>{{ `#${selectedTag}` }}</span><span role="button" tabindex="0" class="ml-0.5 inline-flex size-4 items-center justify-center rounded-sm opacity-70 hover:opacity-100" @click.stop="updateQuery({ tag: null }, true)">×</span></Button><template v-if="activeView === 'tracks' && tracks.length > 0">
          <Button size="xs" variant="default" @click="playerStore.playQueue(tracks, 0)" class="h-7 rounded-md text-xs ml-auto shrink-0"><component :is="LuPlay" class="size-3.5 shrink-0" aria-hidden="true" /><span>{{ t('common.playAllBtn') }}</span></Button><Button variant="ghost" size="icon-sm" :title="t('common.shufflePlay')" :aria-label="t('common.shufflePlay')" @click="playerStore.shuffleAndPlay(tracks)"><component :is="LuShuffle" class="size-4" aria-hidden="true" /></Button>
        </template>
      </template>
      <template v-if="isLocalCatalogMode" #subheader>
        <!-- YesPlayMusic Single-Row Library Tab Strip -->
        <div
          class="no-scrollbar -mx-4 flex items-center gap-1.5 overflow-x-auto px-4 sm:mx-0 sm:px-0"
        >
          <button
            v-for="tab in viewChips.slice(0, 4)"
            :key="tab.value"
            type="button"
            class="inline-flex h-7.5 shrink-0 cursor-pointer items-center gap-1.5 rounded-full px-3 text-xs font-medium transition-colors"
            :class="
              activeView === tab.value
                ? 'bg-primary text-primary-foreground shadow-2xs'
                : 'bg-muted/70 text-muted-foreground hover:bg-muted hover:text-foreground'
            "
            @click="handleViewChange(tab.value)"
          >
            {{ tab.label }}
          </button>
        </div>
      </template>
      <template v-if="isLocalCatalogMode" #filter-sheet>
        <MusicCatalogFilterSheet
          :active-view="activeView"
          :view-chips="viewChips"
          :selected-library="selectedLibrary"
          :selected-genre="selectedGenre"
          :selected-tag="selectedTag"
          :tracks-sort-key="tracksSortKey"
          :album-list-type="albumListType"
          :artist-role-filter="artistRoleFilter"
          :library-options="libraryOptions"
          :genre-options="genreOptions"
          :tag-options="tagOptions"
          :track-sort-options="trackSortOptions"
          :album-type-options="albumTypeOptions"
          :artist-role-options="artistRoleOptions"
          @update:view="handleViewChange"
          @update:library="updateQuery({ library: $event || null }, true)"
          @update:genre="updateQuery({ genre: $event || null }, true)"
          @update:tag="updateQuery({ tag: $event || null }, true)"
          @update:track-sort="handleTrackSortChange"
          @update:album-sort="handleAlbumSortChange"
          @update:artist-role="handleArtistRoleChange"
        />
      </template><template v-if="isLocalCatalogMode" #empty-actions>
        <Button variant="secondary" v-if="activeFilterCount > 0 || committedQuery" @click="resetAllFilters">{{ globalT('common.clearFilters') }}</Button><Button variant="secondary" v-else to="/music/explore"><component :is="LuCompass" class="size-4 shrink-0" aria-hidden="true" />{{ globalT('nav.explore') }}</Button>
      </template><LibraryArtistPanel
        v-if="activeArtistId"
        :artist-id="activeArtistId"
        @back="updateQuery({ artist: null, view: 'artists' }, true)"
      /><template v-else>
        <MusicPlaylistHub
          v-if="activeView === 'playlists'"
          ref="playlistHubRef"
          :search-query="committedQuery"
          @open-tracks="handleViewChange('tracks')"
        /><TrackTable
          v-else-if="activeView === 'tracks'"
          :tracks="tracks"
          @tags-updated="handleTagsUpdated"
        /><div
          v-else-if="activeView === 'items'"
          :class="viewMode === 'list' ? mediaListClass() : mediaGridClassFor('square')"
        >
          <AlbumCard
            v-for="al in albums"
            :key="al.id"
            :album="al"
            :layout="viewMode === 'list' ? 'horizontal' : 'vertical'"
          />
        </div><div
          v-else-if="activeView === 'artists'"
          :class="viewMode === 'list' ? mediaListClass() : 'grid grid-cols-3 gap-3 sm:grid-cols-4 sm:gap-4 md:grid-cols-5 lg:grid-cols-6'"
        >
          <ArtistCard
            v-for="ar in artists"
            :key="ar.id"
            :artist="ar"
            :layout="viewMode === 'list' ? 'horizontal' : 'vertical'"
          />
        </div><div v-else-if="activeView === 'genres'" class="flex flex-wrap gap-2">
          <Button size="xs" variant="outline" v-for="genre in filteredGenres" :key="genre.name" @click="updateQuery({ genre: genre.name, view: 'items' }, true)" class="h-7 rounded-md text-xs"><component :is="LuRadio" class="size-3.5 shrink-0" aria-hidden="true" /><span>{{ `${genre.name} (${genre.song_count})` }}</span></Button>
        </div><div v-else-if="activeView === 'tags'" class="flex flex-wrap gap-2">
          <Button size="xs" variant="outline" v-for="tg in filteredTags" :key="tg.name" @click="updateQuery({ tag: tg.name, view: 'tracks' }, true)" class="h-7 rounded-md text-xs"><component :is="LuTag" class="size-3.5 shrink-0" aria-hidden="true" /><span>{{ `#${tg.name} (${tg.song_count})` }}</span></Button>
        </div>
      </template>
    </DomainLibraryTemplate>
  </div></template>
