import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import { useRoute, useRouter, type LocationQueryRaw } from 'vue-router'
import { getSwr, invalidateSwr, setSwr } from '@/composables/useSwrCache'
import {
  LuDisc3,
  LuListMusic,
  LuMic,
  LuMusic,
  LuRadio,
  LuTag,
} from 'vue-icons-plus/lu'
import type { SelectOption } from '@/components/ui'
import { useSourceFilter, type SourceScope } from '@/sources'
import { useUploadStore } from '@/stores/uploads'
import { resolveLocalizedName } from '@/utils/localizedName'
import { api } from '../api'
import { useMusicI18n as useI18n } from '../i18n'
import { useMusicStore } from '../store'
import type {
  AlbumDto,
  AlbumListType,
  ArtistDto,
  ArtistRoleFilter,
  SortOrder,
  TrackDto,
  TrackSortField,
} from '../types'

export type MusicViewMode = 'playlists' | 'items' | 'tracks' | 'artists' | 'genres' | 'tags'

const VALID_VIEWS: readonly MusicViewMode[] = [
  'playlists',
  'items',
  'tracks',
  'artists',
  'genres',
  'tags',
]
const TRACKS_PAGE_SIZE = 50
const ALBUMS_PAGE_SIZE = 36
const ARTISTS_PAGE_SIZE = 48

export function useMusicLibraryCatalog() {
  const { t } = useI18n()
  const { t: globalT, locale } = useGlobalI18n()
  const route = useRoute()
  const router = useRouter()
  const musicStore = useMusicStore()
  const uploadStore = useUploadStore()
  const sourceFilter = useSourceFilter('music')

  function readSingleQuery(key: string): string {
    const raw = route.query[key]
    if (typeof raw === 'string') return raw.trim()
    if (Array.isArray(raw)) {
      const first = raw.find((v): v is string => typeof v === 'string' && v.trim().length > 0)
      return first ? first.trim() : ''
    }
    return ''
  }

  const activeScope = computed<SourceScope>(() => sourceFilter.filter.value.scope)
  const activeSourceId = computed<string | null>(() => sourceFilter.filter.value.sourceId)

  const activeArtistId = computed(() =>
    activeScope.value === 'local' ? readSingleQuery('artist') : '',
  )
  const isSubDetailView = computed(() => Boolean(activeArtistId.value))

  const activeView = computed<MusicViewMode>(() => {
    const raw = readSingleQuery('view')
    if (raw === 'albums') return 'items'
    if (VALID_VIEWS.includes(raw as MusicViewMode)) return raw as MusicViewMode
    if (readSingleQuery('tag')) return 'tracks'
    if (readSingleQuery('genre') || readSingleQuery('library')) return 'items'
    return 'playlists'
  })

  const selectedLibrary = computed(() => readSingleQuery('library'))
  const selectedGenre = computed(() => readSingleQuery('genre'))
  const selectedTag = computed(() => readSingleQuery('tag'))
  const committedQuery = computed(() => readSingleQuery('q'))

  const currentPage = computed(() => {
    const n = Number(readSingleQuery('page'))
    return Number.isFinite(n) && n >= 1 ? Math.floor(n) : 1
  })

  const tracksSortKey = computed(() => {
    const sort = readSingleQuery('sort')
    const order = readSingleQuery('order')
    if (sort) {
      const validOrder = order === 'asc' || order === 'desc' ? order : 'asc'
      return `${sort}:${validOrder}`
    }
    return 'created_at:desc'
  })

  const albumListType = computed<AlbumListType>(() => {
    const sort = readSingleQuery('sort') as AlbumListType
    const allowed: AlbumListType[] = [
      'newest',
      'recent',
      'frequent',
      'random',
      'alphabeticalByName',
      'alphabeticalByArtist',
      'byYear',
      'byGenre',
    ]
    return allowed.includes(sort) ? sort : 'newest'
  })

  const artistRoleFilter = ref<ArtistRoleFilter>('all')
  const searchInput = ref(committedQuery.value)
  const filterSheetOpen = ref(false)
  let searchDebounceTimer: ReturnType<typeof setTimeout> | null = null
  let fetchSeq = 0

  const loading = ref(false)
  const fetchError = ref<string | null>(null)
  const tracks = ref<TrackDto[]>([])
  const tracksTotal = ref(0)
  const albums = ref<AlbumDto[]>([])
  const albumsTotal = ref(0)
  const artists = ref<ArtistDto[]>([])
  const artistsTotal = ref(0)

  const isLocalCatalogMode = computed(
    () => activeScope.value === 'local' && !isSubDetailView.value,
  )

  const viewChips = computed<Array<{ value: MusicViewMode; label: string; icon: typeof LuDisc3 }>>(
    () => [
      { value: 'playlists', label: t('nav.collections'), icon: LuListMusic },
      { value: 'items', label: t('nav.albums'), icon: LuDisc3 },
      { value: 'tracks', label: t('nav.songs'), icon: LuMusic },
      { value: 'artists', label: t('nav.artists'), icon: LuMic },
      { value: 'genres', label: t('nav.genres'), icon: LuRadio },
      { value: 'tags', label: t('nav.tags'), icon: LuTag },
    ],
  )

  const activeLibraryName = computed(() => {
    if (!selectedLibrary.value) return ''
    const lib = musicStore.libraries.find((l) => l.id === selectedLibrary.value)
    return lib ? resolveLocalizedName(lib.name, lib.localized_names, String(locale.value)) : ''
  })

  const filteredGenres = computed(() => {
    const needle = searchInput.value.trim().toLowerCase()
    return needle
      ? musicStore.genres.filter((g) => g.name.toLowerCase().includes(needle))
      : musicStore.genres
  })

  const filteredTags = computed(() => {
    const needle = searchInput.value.trim().toLowerCase()
    return needle
      ? musicStore.tags.filter((tg) => tg.name.toLowerCase().includes(needle))
      : musicStore.tags
  })

  const pageTitle = computed(() => {
    if (activeScope.value === 'pool') return globalT('pool.title')
    if (activeScope.value === 'online') return t('online.scopeOnline')
    if (activeScope.value === 'remote') return globalT('repository.subsonicTab')
    if (activeLibraryName.value) return activeLibraryName.value
    if (selectedTag.value) return `#${selectedTag.value}`
    if (selectedGenre.value) return selectedGenre.value
    return t('nav.library')
  })

  const headerCount = computed<number | null>(() => {
    if (!isLocalCatalogMode.value) return null
    if (activeView.value === 'tracks') return tracksTotal.value
    if (activeView.value === 'items') return albumsTotal.value
    if (activeView.value === 'artists') return artistsTotal.value
    if (activeView.value === 'genres') return filteredGenres.value.length
    if (activeView.value === 'tags') return filteredTags.value.length
    return null
  })

  const activeFilterCount = computed(() => {
    if (!isLocalCatalogMode.value) return 0
    return (
      (activeView.value !== 'playlists' ? 1 : 0) +
      (selectedLibrary.value ? 1 : 0) +
      (selectedGenre.value ? 1 : 0) +
      (selectedTag.value ? 1 : 0)
    )
  })

  const libraryOptions = computed<SelectOption[]>(() => [
    { value: '', label: t('catalog.allLibraries') },
    ...musicStore.libraries.map((l) => ({ value: l.id, label: l.name, badge: l.track_count })),
  ])

  const genreOptions = computed<SelectOption[]>(() => [
    { value: '', label: t('catalog.allGenres') },
    ...musicStore.genres.map((g) => ({
      value: g.name,
      label: g.name,
      badge: activeView.value === 'items' ? g.album_count : g.song_count,
    })),
  ])

  const tagOptions = computed<SelectOption[]>(() => [
    { value: '', label: globalT('musicTags.allTagsFilter') },
    ...musicStore.tags.map((tg) => ({
      value: tg.name,
      label: `#${tg.name}`,
      badge: tg.song_count,
    })),
  ])

  const trackSortOptions = computed<SelectOption[]>(() => [
    { value: 'created_at:desc', label: t('catalog.sortCreatedDesc') },
    { value: 'title:asc', label: t('catalog.sortTitleAsc') },
    { value: 'artist:asc', label: t('catalog.sortArtistAsc') },
    { value: 'album:asc', label: t('catalog.sortAlbumAsc') },
    { value: 'year:desc', label: t('catalog.sortYearDesc') },
    { value: 'duration:desc', label: t('catalog.sortDurationDesc') },
  ])

  const albumTypeOptions = computed<SelectOption[]>(() => [
    { value: 'newest', label: t('catalog.albumSortNewest') },
    { value: 'recent', label: t('catalog.albumSortRecent') },
    { value: 'frequent', label: t('catalog.albumSortFrequent') },
    { value: 'random', label: t('catalog.albumSortRandom') },
    { value: 'alphabeticalByName', label: t('catalog.albumSortAlphaName') },
    { value: 'alphabeticalByArtist', label: t('catalog.albumSortAlphaArtist') },
  ])

  const artistRoleOptions = computed<SelectOption[]>(() => [
    { value: 'all', label: t('catalog.artistRoleAll') },
    { value: 'album_artist', label: t('catalog.artistRoleAlbum') },
    { value: 'track_artist', label: t('catalog.artistRoleTrack') },
  ])

  const activePagination = computed(() => {
    if (!isLocalCatalogMode.value) {
      return { page: 1, pageSize: 24, total: null as number | null, totalPages: 1 }
    }
    if (activeView.value === 'tracks') {
      return {
        page: currentPage.value,
        pageSize: TRACKS_PAGE_SIZE,
        total: tracksTotal.value,
        totalPages: Math.max(1, Math.ceil(tracksTotal.value / TRACKS_PAGE_SIZE)),
      }
    }
    if (activeView.value === 'items') {
      return {
        page: currentPage.value,
        pageSize: ALBUMS_PAGE_SIZE,
        total: albumsTotal.value,
        totalPages: Math.max(1, Math.ceil(albumsTotal.value / ALBUMS_PAGE_SIZE)),
      }
    }
    if (activeView.value === 'artists') {
      return {
        page: currentPage.value,
        pageSize: ARTISTS_PAGE_SIZE,
        total: artistsTotal.value,
        totalPages: Math.max(1, Math.ceil(artistsTotal.value / ARTISTS_PAGE_SIZE)),
      }
    }
    return { page: 1, pageSize: 24, total: null as number | null, totalPages: 1 }
  })

  const isLocalCatalogEmpty = computed(() => {
    if (!isLocalCatalogMode.value || loading.value || fetchError.value) return false
    if (activeView.value === 'tracks') return tracks.value.length === 0
    if (activeView.value === 'items') return albums.value.length === 0
    if (activeView.value === 'artists') return artists.value.length === 0
    if (activeView.value === 'genres') return filteredGenres.value.length === 0
    if (activeView.value === 'tags') return filteredTags.value.length === 0
    return false
  })

  const searchPlaceholder = computed(() => {
    if (activeScope.value === 'online') return t('online.searchPlaceholder')
    if (activeScope.value === 'remote') return globalT('repository.subsonicSearchPlaceholder')
    return t('common.filterPlaceholder')
  })

  function updateQuery(patch: Record<string, string | null | undefined>, resetPage = false): void {
    const next: LocationQueryRaw = {}
    for (const [k, v] of Object.entries(route.query)) {
      if (v !== undefined && v !== null && k !== 'tab' && k !== 'collection') {
        next[k] = v
      }
    }
    for (const [k, v] of Object.entries(patch)) {
      if (v === null || v === undefined || v === '') {
        delete next[k]
      } else {
        next[k] = v
      }
    }
    if (resetPage) delete next.page
    void router.replace({ path: '/music/library', query: next })
  }

  function clearDebounce(): void {
    if (searchDebounceTimer !== null) {
      clearTimeout(searchDebounceTimer)
      searchDebounceTimer = null
    }
  }

  function handleSearchInputUpdate(val: string): void {
    searchInput.value = val
    clearDebounce()
    searchDebounceTimer = setTimeout(() => {
      searchDebounceTimer = null
      const trimmed = searchInput.value.trim()
      if (trimmed !== committedQuery.value) {
        updateQuery({ q: trimmed || null }, true)
      }
    }, 320)
  }

  async function fetchLocalCatalog(): Promise<void> {
    if (!isLocalCatalogMode.value) return
    if (activeView.value === 'playlists') {
      fetchError.value = null
      loading.value = false
      return
    }
    if (activeView.value === 'genres' || activeView.value === 'tags') {
      fetchError.value = null
      loading.value = false
      if (musicStore.genres.length === 0 && musicStore.tags.length === 0) {
        await musicStore.refreshSidebar()
      }
      return
    }

    const seq = ++fetchSeq
    const cacheKey = `music:catalog:${JSON.stringify({
      v: activeView.value,
      lib: selectedLibrary.value,
      gn: selectedGenre.value,
      tg: selectedTag.value,
      q: committedQuery.value,
      ts: tracksSortKey.value,
      at: albumListType.value,
      ar: artistRoleFilter.value,
      p: currentPage.value,
    })}`
    const cached = getSwr<{
      tracks?: TrackDto[]
      tracksTotal?: number
      albums?: AlbumDto[]
      albumsTotal?: number
      artists?: ArtistDto[]
      artistsTotal?: number
    }>(cacheKey)
    if (cached) {
      if (cached.tracks) {
        tracks.value = cached.tracks
        tracksTotal.value = cached.tracksTotal ?? cached.tracks.length
      }
      if (cached.albums) {
        albums.value = cached.albums
        albumsTotal.value = cached.albumsTotal ?? cached.albums.length
      }
      if (cached.artists) {
        artists.value = cached.artists
        artistsTotal.value = cached.artistsTotal ?? cached.artists.length
      }
      loading.value = false
    } else {
      loading.value = true
    }
    fetchError.value = null
    try {
      if (activeView.value === 'tracks') {
        const [field, order] = tracksSortKey.value.split(':') as [TrackSortField, SortOrder]
        const res = await api.queryTracks({
          library_id: selectedLibrary.value || undefined,
          genre: selectedGenre.value || undefined,
          tag: selectedTag.value || undefined,
          search: committedQuery.value || undefined,
          sort_by: field,
          sort_order: order,
          page: currentPage.value,
          page_size: TRACKS_PAGE_SIZE,
        })
        if (seq !== fetchSeq) return
        tracks.value = res.items
        tracksTotal.value = res.total
        setSwr(cacheKey, { tracks: res.items, tracksTotal: res.total })
      } else if (activeView.value === 'items') {
        const res = await api.listAlbums({
          type: albumListType.value,
          library_id: selectedLibrary.value || undefined,
          genre: selectedGenre.value || undefined,
          search: committedQuery.value || undefined,
          offset: (currentPage.value - 1) * ALBUMS_PAGE_SIZE,
          size: ALBUMS_PAGE_SIZE,
        })
        if (seq !== fetchSeq) return
        albums.value = res.items
        albumsTotal.value = res.total
        setSwr(cacheKey, { albums: res.items, albumsTotal: res.total })
      } else if (activeView.value === 'artists') {
        const res = await api.listArtists({
          search: committedQuery.value || undefined,
          role: artistRoleFilter.value,
          offset: (currentPage.value - 1) * ARTISTS_PAGE_SIZE,
          size: ARTISTS_PAGE_SIZE,
        })
        if (seq !== fetchSeq) return
        artists.value = res.items
        artistsTotal.value = res.total
        setSwr(cacheKey, { artists: res.items, artistsTotal: res.total })
      }
    } catch (err) {
      if (seq !== fetchSeq) return
      fetchError.value = err instanceof Error ? err.message : String(err)
    } finally {
      if (seq === fetchSeq) {
        loading.value = false
      }
    }
  }

  watch(committedQuery, (next) => {
    if (next !== searchInput.value.trim()) {
      searchInput.value = next
    }
  })

  watch(
    () => [
      activeScope.value,
      activeView.value,
      activeArtistId.value,
      selectedLibrary.value,
      selectedGenre.value,
      selectedTag.value,
      committedQuery.value,
      tracksSortKey.value,
      albumListType.value,
      currentPage.value,
    ],
    () => {
      if (isLocalCatalogMode.value) void fetchLocalCatalog()
    },
    { immediate: true },
  )

  watch(
    () => [musicStore.catalogVersion, uploadStore.versionCounter],
    () => {
      invalidateSwr('music:')
      if (isLocalCatalogMode.value) void fetchLocalCatalog()
    },
  )

  onMounted(() => {
    if (musicStore.libraries.length === 0 && musicStore.genres.length === 0) {
      void musicStore.refreshSidebar()
    }
  })

  onBeforeUnmount(clearDebounce)

  return {
    musicStore,
    sourceFilter,
    activeScope,
    activeSourceId,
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
  }
}
