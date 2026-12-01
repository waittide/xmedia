<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import {
  LuClapperboard,
  LuCloud,
  LuFilm,
  LuPlay,
  LuSettings2,
  LuTv,
} from 'vue-icons-plus/lu'
import {
  appHostApi,
  resolveAppApiUrl,
  type JellyfinEpisodeDto,
  type JellyfinItemDto,
} from '@/api/appHost'
import { MediaErrorState, PaginationBar } from '@/components/domain'
import {
  MdButton,
  MdChip,
  MdDialog,
  MdEmptyState,
  MdSheet,
  MdSkeleton,
  MediaCoverImage,
} from '@/components/ui'
import { useDelayedLoading } from '@/composables/useDelayedLoading'
import { useAppClientStore } from '@/stores/appServers'
import { formatDuration } from '@/utils/format'

const PAGE_SIZE = 36

const props = withDefaults(
  defineProps<{
    keyword: string
    selectedSourceId: string | null
    hideSourceSelector?: boolean
  }>(),
  {
    hideSourceSelector: false,
  },
)

const emit = defineEmits<{
  'update:sourceId': [id: string | null]
}>()

const { t } = useI18n()
const router = useRouter()
const appClientStore = useAppClientStore()

interface TaggedJellyfinItem {
  sourceId: string
  sourceName: string
  item: JellyfinItemDto
}

const jellyfinSources = computed(() => appClientStore.jellyfinSources)
const isAggregateMode = computed(() => !props.selectedSourceId)
const internalBrowseSourceId = ref('')

const activeSourceId = computed<string>(() => {
  if (
    props.selectedSourceId &&
    jellyfinSources.value.some((s) => s.id === props.selectedSourceId)
  ) {
    return props.selectedSourceId
  }
  if (
    internalBrowseSourceId.value &&
    jellyfinSources.value.some((s) => s.id === internalBrowseSourceId.value)
  ) {
    return internalBrowseSourceId.value
  }
  return jellyfinSources.value[0]?.id ?? ''
})

const isAggregateSearch = computed(
  () => isAggregateMode.value && props.keyword.trim().length > 0 && jellyfinSources.value.length > 1,
)

function selectSource(srcId: string): void {
  if (isAggregateMode.value) {
    internalBrowseSourceId.value = srcId
  } else {
    emit('update:sourceId', srcId)
  }
}

const kindFilter = ref<'all' | 'movie' | 'series'>('all')
const page = ref(1)
const totalItems = ref(0)
const items = ref<TaggedJellyfinItem[]>([])
const loading = ref(false)
const errorMsg = ref<string | null>(null)
const showSkeleton = useDelayedLoading(() => loading.value && items.value.length === 0)

const activeShow = ref<TaggedJellyfinItem | null>(null)
const showEpisodes = ref<JellyfinEpisodeDto[]>([])
const loadingShow = ref(false)
const showError = ref<string | null>(null)

const playingTitle = ref('')
const playingSubtitle = ref('')
const playingStreamUrl = ref<string | null>(null)
const playingEpisodeList = ref<JellyfinEpisodeDto[]>([])
const playingEpisodeId = ref<string | null>(null)

let loadSeq = 0

const totalPages = computed(() => Math.max(1, Math.ceil(totalItems.value / PAGE_SIZE)))

async function loadCatalog(): Promise<void> {
  const q = props.keyword.trim() || undefined
  const seq = ++loadSeq

  if (isAggregateSearch.value && q) {
    loading.value = true
    errorMsg.value = null
    try {
      const settled = await Promise.allSettled(
        jellyfinSources.value.map(async (src) => {
          const res = await appHostApi.listJellyfinItems(src.id, {
            kind: kindFilter.value,
            q,
            limit: PAGE_SIZE,
            offset: 0,
          })
          return { sourceId: src.id, sourceName: src.name || src.url || '', res }
        }),
      )
      if (seq !== loadSeq) return
      const merged: TaggedJellyfinItem[] = []
      const errors: string[] = []
      for (const r of settled) {
        if (r.status === 'fulfilled') {
          for (const item of r.value.res.items) {
            merged.push({
              sourceId: r.value.sourceId,
              sourceName: r.value.sourceName,
              item,
            })
          }
        } else {
          errors.push(r.reason instanceof Error ? r.reason.message : String(r.reason))
        }
      }
      items.value = merged
      totalItems.value = merged.length
      if (merged.length === 0 && errors.length > 0) {
        errorMsg.value = errors[0]!
      }
    } finally {
      if (seq === loadSeq) {
        loading.value = false
      }
    }
    return
  }

  const sourceId = activeSourceId.value
  if (!sourceId) {
    items.value = []
    totalItems.value = 0
    return
  }
  const sourceObj = jellyfinSources.value.find((s) => s.id === sourceId)
  const sourceName = sourceObj?.name || sourceObj?.url || ''
  loading.value = true
  errorMsg.value = null
  try {
    const res = await appHostApi.listJellyfinItems(sourceId, {
      kind: kindFilter.value,
      q,
      limit: PAGE_SIZE,
      offset: (page.value - 1) * PAGE_SIZE,
    })
    if (seq !== loadSeq) return
    items.value = res.items.map((item) => ({ sourceId, sourceName, item }))
    totalItems.value = res.total
  } catch (err) {
    if (seq !== loadSeq) return
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    if (seq === loadSeq) {
      loading.value = false
    }
  }
}

async function openItem(entry: TaggedJellyfinItem): Promise<void> {
  const { item, sourceId } = entry
  if (item.kind === 'movie' && item.stream_url) {
    playingTitle.value = item.name
    playingSubtitle.value = item.year ? String(item.year) : ''
    playingEpisodeList.value = []
    playingEpisodeId.value = null
    playingStreamUrl.value = resolveAppApiUrl(item.stream_url)
    return
  }

  if (!sourceId) return
  activeShow.value = entry
  showEpisodes.value = []
  showError.value = null
  loadingShow.value = true
  try {
    const detail = await appHostApi.getJellyfinShow(sourceId, item.id)
    showEpisodes.value = detail.episodes
  } catch (err) {
    showError.value = err instanceof Error ? err.message : String(err)
  } finally {
    loadingShow.value = false
  }
}

function playEpisode(ep: JellyfinEpisodeDto): void {
  const showName = activeShow.value?.item.name ?? ''
  const epCode = formatEpisodeCode(ep)
  playingTitle.value = showName ? `${showName} · ${epCode}` : `${epCode} ${ep.name}`
  playingSubtitle.value = ep.name
  playingEpisodeList.value = showEpisodes.value
  playingEpisodeId.value = ep.id
  playingStreamUrl.value = resolveAppApiUrl(ep.stream_url)
}

function handleVideoEnded(): void {
  if (!playingEpisodeId.value || playingEpisodeList.value.length === 0) return
  const idx = playingEpisodeList.value.findIndex((e) => e.id === playingEpisodeId.value)
  const next = idx >= 0 ? playingEpisodeList.value[idx + 1] : undefined
  if (next) {
    playEpisode(next)
  }
}

function closePlayer(): void {
  playingStreamUrl.value = null
  playingEpisodeId.value = null
}

function formatEpisodeCode(ep: JellyfinEpisodeDto): string {
  const s = ep.season_number ?? 1
  const e = ep.episode_number ?? 1
  return `S${String(s).padStart(2, '0')}E${String(e).padStart(2, '0')}`
}

function selectKind(next: 'all' | 'movie' | 'series'): void {
  if (kindFilter.value === next) return
  kindFilter.value = next
  page.value = 1
  void loadCatalog()
}

function onPageChange(nextPage: number): void {
  page.value = nextPage
  void loadCatalog()
}

function goManageRemote(): void {
  void router.push('/video/settings/remote')
}

function reload(): void {
  page.value = 1
  void loadCatalog()
}

defineExpose({ reload, refresh: reload })

watch(
  [activeSourceId, () => props.keyword],
  () => {
    page.value = 1
    void loadCatalog()
  },
)

onMounted(async () => {
  if (jellyfinSources.value.length === 0) {
    await appClientStore.refreshSources().catch(() => {})
  }
  void loadCatalog()
})
</script>

<template>
  <div class="space-y-3">
    <!-- Empty Remote Jellyfin Sources -->
    <MdEmptyState
      v-if="jellyfinSources.length === 0"
      compact
      :icon="LuClapperboard"
      :title="t('remote.jellyfinEmptySourcesTitle')"
      :description="t('remote.jellyfinEmptySourcesHint')"
    >
      <template #action>
        <MdButton size="sm" variant="filled" :icon="LuSettings2" @click="goManageRemote">
          {{ t('remote.jellyfinAddBtn') }}
        </MdButton>
      </template>
    </MdEmptyState>

    <template v-else>
      <!-- Single-line Type Filter Chips -->
      <div class="no-scrollbar flex items-center justify-between gap-2 overflow-x-auto py-0.5">
        <div class="flex items-center gap-1.5">
          <MdChip
            variant="filter"
            hide-check
            :label="t('remote.jellyfinFilterAll')"
            :selected="kindFilter === 'all'"
            @click="selectKind('all')"
          />
          <MdChip
            variant="filter"
            hide-check
            :icon="LuFilm"
            :label="t('remote.jellyfinFilterMovies')"
            :selected="kindFilter === 'movie'"
            @click="selectKind('movie')"
          />
          <MdChip
            variant="filter"
            hide-check
            :icon="LuTv"
            :label="t('remote.jellyfinFilterSeries')"
            :selected="kindFilter === 'series'"
            @click="selectKind('series')"
          />
        </div>

        <div
          v-if="!hideSourceSelector && !isAggregateSearch && jellyfinSources.length > 1"
          class="flex items-center gap-1.5"
        >
          <MdChip
            v-for="src in jellyfinSources"
            :key="src.id"
            variant="filter"
            hide-check
            :icon="LuCloud"
            :label="src.name || src.url"
            :selected="activeSourceId === src.id"
            @click="selectSource(src.id)"
          />
        </div>
      </div>

      <MediaErrorState
        v-if="errorMsg && items.length === 0"
        :message="errorMsg"
        :retrying="loading"
        @retry="loadCatalog"
      />

      <div
        v-else-if="loading && items.length === 0"
        class="grid grid-cols-3 gap-2.5 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6 xl:grid-cols-7"
      >
        <template v-if="showSkeleton">
          <MdSkeleton
            v-for="n in 12"
            :key="n"
            variant="rect"
            class="aspect-[2/3] rounded-corner-md"
          />
        </template>
      </div>

      <MdEmptyState
        v-else-if="items.length === 0"
        compact
        :icon="LuClapperboard"
        :title="t('remote.jellyfinEmptyItems')"
      />

      <template v-else>
        <div class="grid grid-cols-3 gap-2.5 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6 xl:grid-cols-7">
          <button
            v-for="entry in items"
            :key="`${entry.sourceId}:${entry.item.id}`"
            type="button"
            class="group flex cursor-pointer flex-col text-left focus-visible:outline-none"
            @click="openItem(entry)"
          >
            <div class="relative w-full overflow-hidden rounded-corner-md bg-surface-container-high">
              <MediaCoverImage
                :src="entry.item.poster_url ? resolveAppApiUrl(entry.item.poster_url) : null"
                :alt="entry.item.name"
                aspect-class="aspect-[2/3]"
                rounded="rounded-corner-md"
                :fallback-icon="entry.item.kind === 'series' ? LuTv : LuFilm"
                class="transition-transform duration-200 group-hover:scale-[1.03]"
              />
              <span
                v-if="entry.item.kind === 'series' && entry.item.child_count"
                class="text-label-small absolute right-1.5 bottom-1.5 rounded-corner-xs bg-scrim/75 px-1.5 py-0.5 tabular-nums text-white backdrop-blur-xs"
              >
                {{ t('pool.episodesCount', { count: entry.item.child_count }) }}
              </span>
              <span
                v-else-if="entry.item.duration_secs"
                class="text-label-small absolute right-1.5 bottom-1.5 rounded-corner-xs bg-scrim/75 px-1.5 py-0.5 tabular-nums text-white backdrop-blur-xs"
              >
                {{ formatDuration(entry.item.duration_secs) }}
              </span>
            </div>

            <p class="text-body-small mt-1.5 line-clamp-1 font-medium text-on-surface group-hover:text-primary">
              {{ entry.item.name }}
            </p>
            <p
              v-if="entry.item.year || (isAggregateSearch && entry.sourceName)"
              class="text-label-small truncate tabular-nums text-on-surface-variant"
            >
              <span v-if="entry.item.year">{{ entry.item.year }}</span>
              <span v-if="entry.item.year && isAggregateSearch && entry.sourceName"> · </span>
              <span v-if="isAggregateSearch && entry.sourceName">{{ entry.sourceName }}</span>
            </p>
          </button>
        </div>

        <PaginationBar
          v-if="!isAggregateSearch && totalPages > 1"
          :page="page"
          :total-pages="totalPages"
          :total-items="totalItems"
          @update:page="onPageChange"
        />
      </template>
    </template>

    <!-- Series Episodes Sheet -->
    <MdSheet
      :open="activeShow !== null"
      :title="activeShow?.item.name || t('remote.jellyfinEpisodesTitle')"
      size="lg"
      @close="activeShow = null"
    >
      <div v-if="loadingShow" class="space-y-2 py-2" aria-busy="true">
        <MdSkeleton v-for="n in 6" :key="`jf-ep-sk-${n}`" variant="rect" height="44px" />
      </div>

      <MediaErrorState
        v-else-if="showError"
        :message="showError"
        @retry="activeShow && openItem(activeShow)"
      />

      <MdEmptyState
        v-else-if="showEpisodes.length === 0"
        compact
        :icon="LuTv"
        :title="t('remote.jellyfinNoEpisodes')"
      />

      <div
        v-else
        class="divide-y divide-outline-variant/25 overflow-hidden rounded-corner-xl bg-surface-container-low"
      >
        <button
          v-for="ep in showEpisodes"
          :key="ep.id"
          type="button"
          class="md-state flex h-12 w-full cursor-pointer items-center justify-between gap-2.5 px-4 text-left transition-colors hover:bg-surface-container"
          @click="playEpisode(ep)"
        >
          <div class="flex min-w-0 flex-1 items-center gap-2">
            <span class="text-label-medium shrink-0 font-mono text-primary">
              {{ formatEpisodeCode(ep) }}
            </span>
            <span class="text-body-medium min-w-0 truncate text-on-surface">
              {{ ep.name }}
            </span>
          </div>

          <div class="flex shrink-0 items-center gap-2">
            <span
              v-if="ep.duration_secs"
              class="text-label-small tabular-nums text-on-surface-variant"
            >
              {{ formatDuration(ep.duration_secs) }}
            </span>
            <LuPlay class="h-4 w-4 text-primary" aria-hidden="true" />
          </div>
        </button>
      </div>
    </MdSheet>

    <!-- Direct Jellyfin Video Stream Player Dialog -->
    <MdDialog
      :open="playingStreamUrl !== null"
      :title="playingTitle"
      :subtitle="playingSubtitle || undefined"
      size="lg"
      @close="closePlayer"
    >
      <div class="space-y-3">
        <div class="overflow-hidden rounded-corner-lg bg-black">
          <video
            v-if="playingStreamUrl"
            :key="playingStreamUrl"
            :src="playingStreamUrl"
            controls
            autoplay
            playsinline
            class="aspect-video max-h-[70vh] w-full bg-black"
            @ended="handleVideoEnded"
          />
        </div>

        <div
          v-if="playingEpisodeList.length > 1"
          class="no-scrollbar flex items-center gap-1.5 overflow-x-auto py-0.5"
        >
          <MdChip
            v-for="ep in playingEpisodeList"
            :key="`play-ep-${ep.id}`"
            variant="filter"
            hide-check
            :label="formatEpisodeCode(ep)"
            :selected="playingEpisodeId === ep.id"
            @click="playEpisode(ep)"
          />
        </div>
      </div>
    </MdDialog>
  </div>
</template>
