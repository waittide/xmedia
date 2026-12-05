<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import {
  LuArrowLeft,
  LuCheck,
  LuCompass,
  LuDisc3,
  LuGlobe,
  LuHeart,
  LuListMusic,
  LuListPlus,
  LuLoader2,
  LuLock,
  LuMoreHorizontal,
  LuPencil,
  LuPlay,
  LuPlus,
  LuSearch,
  LuShuffle,
  LuTrash2,
  LuX,
} from 'vue-icons-plus/lu'
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
  Input,
  MdEmptyState,
  MediaCoverImage,
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
  Skeleton,
} from '@/components/ui'
import { navigateBackOrFallback } from '@/composables/useBrowseSessionCache'
import { useAuthStore } from '@/stores/auth'
import { useDialogStore } from '@/stores/dialog'
import { useSnackbarStore } from '@/stores/snackbar'
import { api, buildCoverUrl } from '../api'
import TrackTable from '../components/TrackTable.vue'
import { useMusicI18n as useI18n } from '../i18n'
import { usePlayerStore } from '../player'
import { useMusicStore } from '../store'
import type { PlaylistSummaryDto, TrackDto } from '../types'

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
const route = useRoute()
const router = useRouter()
const authStore = useAuthStore()
const musicStore = useMusicStore()
const playerStore = usePlayerStore()
const dialogStore = useDialogStore()
const snackbarStore = useSnackbarStore()

const playlistId = computed(() => String(route.params.id || '').trim())
const isLikedView = computed(() => playlistId.value === 'liked')

const loading = ref(true)
const error = ref<string | null>(null)
const playlist = ref<PlaylistSummaryDto | null>(null)
const tracks = ref<TrackDto[]>([])
const filterQuery = ref('')

// Add-tracks picker sheet state (for editable custom playlists)
const pickerOpen = ref(false)
const pickerQuery = ref('')
const pickerLoading = ref(false)
const pickerTracks = ref<TrackDto[]>([])
const addingTrackId = ref<string | null>(null)
let pickerDebounce: ReturnType<typeof setTimeout> | null = null
let pickerSeq = 0
let loadSeq = 0

const canEdit = computed(() => {
  if (isLikedView.value || !playlist.value) return false
  return authStore.isAdmin || authStore.user?.id === playlist.value.owner_id
})

const totalDurationSecs = computed(() =>
  tracks.value.reduce((acc, tr) => acc + (tr.duration_secs || 0), 0),
)

const totalMins = computed(() =>
  totalDurationSecs.value > 0 ? Math.max(1, Math.round(totalDurationSecs.value / 60)) : 0,
)

const headerTitle = computed(() =>
  isLikedView.value ? t('playlist.likedTitle') : (playlist.value?.name ?? ''),
)

const headerSubtitle = computed(() => {
  const parts: string[] = []
  if (!isLikedView.value && playlist.value?.owner_username) {
    parts.push(t('playlist.ownerBy', { owner: playlist.value.owner_username }))
  }
  parts.push(t('common.tracksCount', { count: tracks.value.length }))
  if (totalMins.value > 0) {
    parts.push(t('common.minutesCount', { count: totalMins.value }))
  }
  return parts.join(' · ')
})

const mosaicCoverUrls = computed<string[]>(() => {
  if (isLikedView.value) return []
  const seenKeys = new Set<string>()
  const urls: string[] = []
  for (const tr of tracks.value) {
    if (!tr.cover_key || seenKeys.has(tr.cover_key)) continue
    seenKeys.add(tr.cover_key)
    const url = buildCoverUrl(tr.id, 300)
    if (url) urls.push(url)
    if (urls.length >= 4) break
  }
  return urls.length >= 4 ? urls : []
})

const singleCoverUrl = computed<string | null>(() => {
  if (isLikedView.value) return null
  if (playlist.value?.cover_key) {
    return buildCoverUrl(playlist.value.id, 480)
  }
  const firstWithCover = tracks.value.find((tr) => tr.cover_key)
  return firstWithCover ? buildCoverUrl(firstWithCover.id, 480) : null
})

const existingTrackIds = computed(() => new Set(tracks.value.map((tr) => tr.id)))

const filteredTracks = computed(() => {
  const needle = filterQuery.value.trim().toLowerCase()
  if (!needle) return tracks.value
  return tracks.value.filter(
    (tr) =>
      tr.title.toLowerCase().includes(needle) ||
      tr.artist_name.toLowerCase().includes(needle) ||
      tr.album_title.toLowerCase().includes(needle),
  )
})

async function loadPlaylist(): Promise<void> {
  const id = playlistId.value
  if (!id) {
    error.value = t('common.noResults')
    loading.value = false
    return
  }
  const seq = ++loadSeq
  loading.value = true
  error.value = null
  try {
    if (id === 'liked') {
      const starred = await api.getStarred()
      if (seq !== loadSeq) return
      playlist.value = null
      tracks.value = starred.tracks
    } else {
      const detail = await api.getPlaylist(id)
      if (seq !== loadSeq) return
      playlist.value = detail.playlist
      tracks.value = detail.tracks
    }
  } catch (err) {
    if (seq !== loadSeq) return
    error.value = err instanceof Error ? err.message : String(err)
  } finally {
    if (seq === loadSeq) {
      loading.value = false
    }
  }
}

function handleBack(): void {
  navigateBackOrFallback(router, '/music/library')
}

function handlePlayAll(): void {
  const target = filteredTracks.value.length > 0 ? filteredTracks.value : tracks.value
  if (target.length === 0) return
  playerStore.playQueue(target, 0)
}

function handleShufflePlay(): void {
  const target = filteredTracks.value.length > 0 ? filteredTracks.value : tracks.value
  if (target.length === 0) return
  playerStore.shuffleAndPlay(target)
}

function handleEnqueueAll(): void {
  const target = filteredTracks.value.length > 0 ? filteredTracks.value : tracks.value
  if (target.length === 0) return
  playerStore.enqueueTracks(target)
  snackbarStore.show(t('playlist.addedToQueueCount', { count: target.length }))
}

function handleStarToggled(payload: { track: TrackDto; starred: boolean }): void {
  if (isLikedView.value && !payload.starred) {
    tracks.value = tracks.value.filter((tr) => tr.id !== payload.track.id)
  }
}

function handleTagsUpdated(payload: { trackId: string; tags: string[] }): void {
  tracks.value = tracks.value.map((tr) =>
    tr.id === payload.trackId ? { ...tr, tags: payload.tags } : tr,
  )
}

async function handleRemoveTrack(payload: { track: TrackDto; index: number }): Promise<void> {
  if (!playlist.value || !canEdit.value) return
  // Map filtered index back to real index in tracks array
  const realIndex = filterQuery.value.trim()
    ? tracks.value.findIndex((tr) => tr.id === payload.track.id)
    : payload.index
  if (realIndex < 0) return

  try {
    const updated = await api.updatePlaylist(playlist.value.id, {
      remove_indices: [realIndex],
    })
    playlist.value = updated.playlist
    tracks.value = updated.tracks
    musicStore.bumpCatalogVersion()
    void musicStore.refreshSidebar()
    snackbarStore.show(t('playlist.removedTrackToast', { title: payload.track.title }))
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}

async function handleRename(): Promise<void> {
  if (!playlist.value || !canEdit.value) return
  const nextName = await dialogStore.prompt({
    title: t('playlist.renameTitle'),
    message: t('playlist.renamePrompt'),
    initialValue: playlist.value.name,
  })
  if (!nextName || !nextName.trim() || nextName.trim() === playlist.value.name) return
  try {
    const updated = await api.updatePlaylist(playlist.value.id, { name: nextName.trim() })
    playlist.value = updated.playlist
    musicStore.bumpCatalogVersion()
    void musicStore.refreshSidebar()
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}

async function handleEditComment(): Promise<void> {
  if (!playlist.value || !canEdit.value) return
  const nextComment = await dialogStore.prompt({
    title: t('playlist.editCommentTitle'),
    message: t('playlist.editCommentPrompt'),
    placeholder: t('playlist.editCommentPlaceholder'),
    initialValue: playlist.value.comment ?? '',
  })
  if (nextComment === null) return
  try {
    const updated = await api.updatePlaylist(playlist.value.id, { comment: nextComment.trim() })
    playlist.value = updated.playlist
    musicStore.bumpCatalogVersion()
    void musicStore.refreshSidebar()
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}

async function handleTogglePublic(): Promise<void> {
  if (!playlist.value || !canEdit.value) return
  try {
    const updated = await api.updatePlaylist(playlist.value.id, {
      is_public: !playlist.value.is_public,
    })
    playlist.value = updated.playlist
    musicStore.bumpCatalogVersion()
    void musicStore.refreshSidebar()
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}

async function handleDeletePlaylist(): Promise<void> {
  if (!playlist.value || !canEdit.value) return
  const target = playlist.value
  const confirmed = await dialogStore.confirm({
    title: t('playlist.deleteTitle'),
    message: t('playlist.confirmDelete', { name: target.name }),
    danger: true,
  })
  if (!confirmed) return
  try {
    await api.deletePlaylist(target.id)
    musicStore.bumpCatalogVersion()
    await musicStore.refreshSidebar()
    snackbarStore.show(t('playlist.deletedToast', { name: target.name }))
    await router.replace('/music/library')
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}

async function fetchPickerTracks(q: string): Promise<void> {
  const seq = ++pickerSeq
  pickerLoading.value = true
  try {
    const res = await api.queryTracks({
      search: q.trim() || undefined,
      sort_by: 'created_at',
      sort_order: 'desc',
      page: 1,
      page_size: 40,
    })
    if (seq !== pickerSeq) return
    pickerTracks.value = res.items
  } catch {
    if (seq !== pickerSeq) return
    pickerTracks.value = []
  } finally {
    if (seq === pickerSeq) {
      pickerLoading.value = false
    }
  }
}

function openAddTracksPicker(): void {
  pickerQuery.value = ''
  pickerOpen.value = true
  void fetchPickerTracks('')
}

function onPickerQueryInput(val: string | number): void {
  const s = String(val)
  pickerQuery.value = s
  if (pickerDebounce !== null) {
    clearTimeout(pickerDebounce)
  }
  pickerDebounce = setTimeout(() => {
    pickerDebounce = null
    void fetchPickerTracks(pickerQuery.value)
  }, 240)
}

async function handleAddTrackToCurrentPlaylist(track: TrackDto): Promise<void> {
  if (!playlist.value || addingTrackId.value) return
  addingTrackId.value = track.id
  try {
    const updated = await api.updatePlaylist(playlist.value.id, {
      add_track_ids: [track.id],
    })
    playlist.value = updated.playlist
    tracks.value = updated.tracks
    musicStore.bumpCatalogVersion()
    void musicStore.refreshSidebar()
    snackbarStore.show(t('common.addedToPlaylist'))
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    addingTrackId.value = null
  }
}

watch(playlistId, () => {
  filterQuery.value = ''
  void loadPlaylist()
})

watch(
  () => [musicStore.catalogVersion, musicStore.favoritesVersion],
  () => {
    void loadPlaylist()
  },
)

onMounted(() => {
  void loadPlaylist()
})

onBeforeUnmount(() => {
  if (pickerDebounce !== null) {
    clearTimeout(pickerDebounce)
  }
})
</script>

<template>
  <div class="mx-auto w-full max-w-6xl space-y-5 px-4 pt-2 pb-8 sm:px-6 lg:px-8">
    <!-- Top Bar: Back + Overflow Management -->
    <div class="flex items-center justify-between gap-2">
      <Button variant="ghost" size="sm" class="-ml-2 rounded-full" @click="handleBack">
        <LuArrowLeft class="size-4 shrink-0" aria-hidden="true" />
        <span>{{ t('common.back') }}</span>
      </Button>

      <DropdownMenu v-if="canEdit && playlist">
        <DropdownMenuTrigger as-child>
          <Button variant="ghost" size="icon-sm" :aria-label="t('common.moreActions')">
            <LuMoreHorizontal class="size-4" aria-hidden="true" />
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" side="bottom">
          <DropdownMenuItem @select="handleRename">
            <LuPencil class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
            <span class="flex-1 truncate">{{ t('playlist.renameTitle') }}</span>
          </DropdownMenuItem>
          <DropdownMenuItem @select="handleEditComment">
            <LuPencil class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
            <span class="flex-1 truncate">{{ t('playlist.editCommentTitle') }}</span>
          </DropdownMenuItem>
          <DropdownMenuItem @select="handleTogglePublic">
            <component
              :is="playlist.is_public ? LuLock : LuGlobe"
              class="size-4 shrink-0 text-muted-foreground"
              aria-hidden="true"
            />
            <span class="flex-1 truncate">
              {{ playlist.is_public ? t('playlist.makePrivate') : t('playlist.makePublic') }}
            </span>
          </DropdownMenuItem>
          <div class="my-1 border-t border-border/40 pt-1">
            <DropdownMenuItem variant="destructive" @select="handleDeletePlaylist">
              <LuTrash2 class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
              <span class="flex-1 truncate">{{ t('playlist.deleteTitle') }}</span>
            </DropdownMenuItem>
          </div>
        </DropdownMenuContent>
      </DropdownMenu>
    </div>

    <!-- Loading Skeleton -->
    <div v-if="loading && !playlist && tracks.length === 0" class="space-y-5">
      <div class="flex flex-col gap-5 rounded-2xl bg-card p-5 sm:flex-row sm:items-end">
        <Skeleton class="size-36 shrink-0 rounded-2xl sm:size-44" />
        <div class="flex-1 space-y-3">
          <Skeleton class="h-4 w-20 rounded-full" />
          <Skeleton class="h-8 w-56 rounded-lg" />
          <Skeleton class="h-4 w-44 rounded" />
          <div class="flex gap-2 pt-2">
            <Skeleton class="h-9 w-28 rounded-full" />
            <Skeleton class="h-9 w-24 rounded-full" />
          </div>
        </div>
      </div>
      <div class="space-y-2">
        <Skeleton v-for="i in 6" :key="i" class="h-14 w-full rounded-lg" />
      </div>
    </div>

    <!-- Error State -->
    <MdEmptyState
      v-else-if="error"
      compact
      :icon="LuListMusic"
      :title="error"
    >
      <template #action>
        <Button variant="secondary" @click="loadPlaylist">{{ t('common.retry') }}</Button>
      </template>
    </MdEmptyState>

    <template v-else>
      <!-- Hero Banner Card -->
      <section
        class="relative overflow-hidden rounded-2xl p-5 shadow-xs ring-1 ring-border/50 sm:p-6"
        :class="
          isLikedView
            ? 'bg-gradient-to-br from-rose-500/18 via-pink-500/8 to-card'
            : 'bg-gradient-to-br from-primary/12 via-card to-card'
        "
      >
        <div class="flex flex-col gap-5 sm:flex-row sm:items-end">
          <!-- Cover Art / Signature Liked Emblem / 2x2 Mosaic -->
          <div
            class="relative size-36 shrink-0 self-center overflow-hidden rounded-2xl shadow-lg ring-1 ring-black/10 sm:size-44 sm:self-auto"
          >
            <!-- Signature Liked Music Cover -->
            <div
              v-if="isLikedView"
              class="flex h-full w-full items-center justify-center bg-gradient-to-br from-rose-500 via-pink-500 to-fuchsia-600 text-white"
            >
              <LuHeart class="size-16 fill-current drop-shadow-md sm:size-20" aria-hidden="true" />
            </div>

            <!-- 2x2 Collage when playlist has 4+ distinct covers -->
            <div
              v-else-if="mosaicCoverUrls.length === 4"
              class="grid h-full w-full grid-cols-2 grid-rows-2 bg-muted"
            >
              <img
                v-for="(src, idx) in mosaicCoverUrls"
                :key="`mosaic-${idx}`"
                :src="src"
                :alt="headerTitle"
                class="h-full w-full object-cover"
                loading="lazy"
              />
            </div>

            <!-- Single Cover or Fallback -->
            <MediaCoverImage
              v-else
              :src="singleCoverUrl"
              :alt="headerTitle"
              aspect-class="aspect-square h-full w-full"
              rounded="rounded-2xl"
              bg-class="bg-muted"
              :fallback-icon="LuListMusic"
              fallback-icon-class="size-12 text-muted-foreground/50"
            />
          </div>

          <!-- Title, Meta & Action Row -->
          <div class="flex min-w-0 flex-1 flex-col items-center gap-2.5 text-center sm:items-start sm:text-left">
            <div class="flex flex-wrap items-center justify-center gap-2 sm:justify-start">
              <span
                v-if="isLikedView"
                class="inline-flex items-center gap-1 rounded-full bg-rose-500/15 px-2.5 py-0.5 text-[11px] font-semibold text-rose-600 dark:text-rose-400"
              >
                <LuHeart class="size-3 fill-current" aria-hidden="true" />
                {{ t('playlist.likedBadge') }}
              </span>
              <span
                v-else-if="playlist"
                class="inline-flex items-center gap-1 rounded-full bg-muted/80 px-2.5 py-0.5 text-[11px] font-medium text-muted-foreground"
              >
                <component
                  :is="playlist.is_public ? LuGlobe : LuLock"
                  class="size-3"
                  aria-hidden="true"
                />
                {{ playlist.is_public ? t('playlist.publicBadge') : t('playlist.privateBadge') }}
              </span>
            </div>

            <h1 class="w-full truncate text-2xl font-bold tracking-tight text-foreground sm:text-3xl">
              {{ headerTitle }}
            </h1>

            <p
              v-if="isLikedView"
              class="max-w-2xl text-xs text-muted-foreground sm:text-sm"
            >
              {{ t('playlist.likedSubtitle') }}
            </p>
            <p
              v-else-if="playlist?.comment"
              class="max-w-2xl text-xs text-muted-foreground sm:text-sm"
            >
              {{ playlist.comment }}
            </p>

            <p class="text-xs font-medium text-muted-foreground">
              {{ headerSubtitle }}
            </p>

            <!-- Primary Action Buttons -->
            <div class="flex flex-wrap items-center justify-center gap-2 pt-1 sm:justify-start">
              <Button
                size="sm"
                class="rounded-full px-5"
                :disabled="tracks.length === 0"
                @click="handlePlayAll"
              >
                <LuPlay class="size-4 fill-current" aria-hidden="true" />
                <span>{{ t('common.playAll') }}</span>
              </Button>

              <Button
                size="sm"
                variant="secondary"
                class="rounded-full px-4"
                :disabled="tracks.length === 0"
                @click="handleShufflePlay"
              >
                <LuShuffle class="size-4" aria-hidden="true" />
                <span>{{ t('common.shufflePlayBtn') }}</span>
              </Button>

              <Button
                size="sm"
                variant="outline"
                class="rounded-full px-3.5"
                :disabled="tracks.length === 0"
                @click="handleEnqueueAll"
              >
                <LuListPlus class="size-4" aria-hidden="true" />
                <span>{{ t('playlist.enqueueAll') }}</span>
              </Button>

              <Button
                v-if="canEdit"
                size="sm"
                variant="outline"
                class="rounded-full px-3.5"
                @click="openAddTracksPicker"
              >
                <LuPlus class="size-4" aria-hidden="true" />
                <span>{{ t('playlist.addTracksBtn') }}</span>
              </Button>
            </div>
          </div>
        </div>
      </section>

      <!-- Inline Track Search Filter (when playlist has > 5 tracks) -->
      <div v-if="tracks.length > 5" class="flex items-center justify-between gap-3">
        <div class="relative w-full max-w-xs">
          <LuSearch
            class="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground"
            aria-hidden="true"
          />
          <Input
            v-model="filterQuery"
            :placeholder="t('playlist.filterInPlaylist')"
            class="h-9 rounded-full pl-9 pr-8 text-sm"
          />
          <button
            v-if="filterQuery"
            type="button"
            class="absolute top-1/2 right-2.5 -translate-y-1/2 cursor-pointer text-muted-foreground hover:text-foreground"
            @click="filterQuery = ''"
          >
            <LuX class="size-3.5" aria-hidden="true" />
          </button>
        </div>

        <span
          v-if="filterQuery.trim()"
          class="shrink-0 text-xs tabular-nums text-muted-foreground"
        >
          {{ t('common.tracksCount', { count: filteredTracks.length }) }}
        </span>
      </div>

      <!-- Tracks Table or Empty State -->
      <div v-if="tracks.length === 0">
        <MdEmptyState
          compact
          :icon="isLikedView ? LuHeart : LuListMusic"
          :title="isLikedView ? t('favorites.empty') : t('playlist.emptyTracks')"
          :description="isLikedView ? t('playlist.likedEmptyHint') : t('playlist.emptyTracksHint')"
        >
          <template #action>
            <Button v-if="canEdit" size="sm" class="rounded-full" @click="openAddTracksPicker">
              <LuPlus class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ t('playlist.addTracksBtn') }}</span>
            </Button>
            <Button v-else size="sm" variant="secondary" class="rounded-full" to="/music/explore">
              <LuCompass class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ globalT('nav.explore') }}</span>
            </Button>
          </template>
        </MdEmptyState>
      </div>

      <div v-else-if="filteredTracks.length === 0">
        <MdEmptyState
          compact
          :icon="LuSearch"
          :title="t('common.noResults')"
        >
          <template #action>
            <Button size="sm" variant="secondary" @click="filterQuery = ''">
              {{ t('common.clearFilter') }}
            </Button>
          </template>
        </MdEmptyState>
      </div>

      <TrackTable
        v-else
        :tracks="filteredTracks"
        :show-album="true"
        :show-cover="true"
        :removable="canEdit"
        @star-toggled="handleStarToggled"
        @tags-updated="handleTagsUpdated"
        @remove-track="handleRemoveTrack"
      />
    </template>

    <!-- Add Songs Picker Sheet -->
    <Sheet :open="pickerOpen" @update:open="pickerOpen = $event">
      <SheetContent side="responsive" class="p-0 sm:max-w-lg">
        <SheetHeader class="border-b border-border/50 px-5 py-4 pr-11">
          <SheetTitle class="truncate">{{ t('playlist.addTracksTitle') }}</SheetTitle>
          <SheetDescription v-if="playlist" class="truncate">
            {{ playlist.name }}
          </SheetDescription>
        </SheetHeader>

        <div class="flex flex-1 flex-col overflow-hidden">
          <div class="shrink-0 border-b border-border/40 bg-muted/25 px-5 py-3">
            <div class="relative">
              <LuSearch
                class="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground"
                aria-hidden="true"
              />
              <Input
                :model-value="pickerQuery"
                :placeholder="t('playlist.addTracksSearchPlaceholder')"
                class="h-9 pl-9 text-sm"
                @update:model-value="onPickerQueryInput"
              />
            </div>
          </div>

          <div class="flex-1 overflow-y-auto px-3 py-3">
            <div v-if="pickerLoading && pickerTracks.length === 0" class="flex justify-center py-10">
              <LuLoader2 class="size-5 animate-spin text-muted-foreground" aria-hidden="true" />
            </div>

            <div
              v-else-if="pickerTracks.length === 0"
              class="px-4 py-10 text-center text-sm text-muted-foreground"
            >
              {{ t('common.noResults') }}
            </div>

            <div v-else class="space-y-1">
              <div
                v-for="tr in pickerTracks"
                :key="`pick-${tr.id}`"
                class="flex items-center gap-3 rounded-xl px-2.5 py-2 transition-colors hover:bg-muted/70"
              >
                <div class="size-10 shrink-0 overflow-hidden rounded-lg bg-muted">
                  <MediaCoverImage
                    :src="tr.cover_key ? buildCoverUrl(tr.id, 96) : null"
                    :alt="tr.title"
                    aspect-class="aspect-square h-full w-full"
                    rounded="rounded-lg"
                    :fallback-icon="LuDisc3"
                    fallback-icon-class="size-4 text-muted-foreground/60"
                  />
                </div>
                <div class="min-w-0 flex-1">
                  <p class="truncate text-sm font-medium text-foreground">{{ tr.title }}</p>
                  <p class="truncate text-xs text-muted-foreground">
                    {{ [tr.artist_name, tr.album_title].filter(Boolean).join(' · ') }}
                  </p>
                </div>

                <span
                  v-if="existingTrackIds.has(tr.id)"
                  class="inline-flex shrink-0 items-center gap-1 rounded-full bg-emerald-500/12 px-2.5 py-1 text-[11px] font-medium text-emerald-600 dark:text-emerald-400"
                >
                  <LuCheck class="size-3" aria-hidden="true" />
                  {{ t('playlist.inPlaylistBadge') }}
                </span>
                <Button
                  v-else
                  size="xs"
                  variant="secondary"
                  class="h-7 shrink-0 rounded-full px-3 text-xs"
                  :disabled="addingTrackId === tr.id"
                  :loading="addingTrackId === tr.id"
                  @click="handleAddTrackToCurrentPlaylist(tr)"
                >
                  <LuPlus v-if="addingTrackId !== tr.id" class="size-3.5" aria-hidden="true" />
                  <span>{{ t('playlist.addTrackBtn') }}</span>
                </Button>
              </div>
            </div>
          </div>
        </div>
      </SheetContent>
    </Sheet>
  </div>
</template>
