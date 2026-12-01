<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import {
  LuArrowLeft,
  LuBookOpen,
  LuCheck,
  LuChevronRight,
  LuCloud,
  LuDownload,
  LuExternalLink,
  LuFolder,
  LuPlus,
} from 'vue-icons-plus/lu'
import {
  appHostApi,
  type OpdsDownloadLinkDto,
  type OpdsEntryDto,
  type OpdsFeedDto,
  type OpdsNavLinkDto,
} from '@/api/appHost'
import {
  MediaErrorState,
  MediaItemCard,
  PaginationBar,
  mediaGridClassFor,
  mediaListClass,
  useLibraryViewMode,
} from '@/components/domain'
import {
  MdButton,
  MdChip,
  MdEmptyState,
  MdIconButton,
  MdMenuItem,
  MdSelect,
  MdSheet,
  MdSkeleton,
  type SelectOption,
} from '@/components/ui'
import { useDelayedLoading } from '@/composables/useDelayedLoading'
import type { MediaItemVM } from '@/sources'
import { useAppClientStore } from '@/stores/appServers'
import { useSnackbarStore } from '@/stores/snackbar'
import { useUploadStore } from '@/stores/uploads'
import type { MediaKind } from '@/types/api'

const props = withDefaults(
  defineProps<{
    domain?: MediaKind
    selectedSourceId: string
    active: boolean
    keyword?: string
    hideSourceSelector?: boolean
  }>(),
  {
    domain: 'book',
    keyword: '',
    hideSourceSelector: false,
  },
)

const emit = defineEmits<{
  'update:selectedSourceId': [id: string]
  'add-source': []
}>()

const { t, locale } = useI18n()

const OPDS_STANDARD_LABEL_KEYS: Record<string, string> = {
  'recently added': 'remote.opdsNavLabels.recentlyAdded',
  'new arrivals': 'remote.opdsNavLabels.recentlyAdded',
  'all books': 'remote.opdsNavLabels.allBooks',
  'all books (a-z)': 'remote.opdsNavLabels.allBooks',
  'continue reading': 'remote.opdsNavLabels.continueReading',
  'keep reading': 'remote.opdsNavLabels.continueReading',
  'my favorites': 'remote.opdsNavLabels.favorites',
  favorites: 'remote.opdsNavLabels.favorites',
  libraries: 'remote.opdsNavLabels.libraries',
  'by library': 'remote.opdsNavLabels.libraries',
  'comic libraries': 'remote.opdsNavLabels.libraries',
  authors: 'remote.opdsNavLabels.authors',
  'by author': 'remote.opdsNavLabels.authors',
  tags: 'remote.opdsNavLabels.tags',
  'by tag': 'remote.opdsNavLabels.tags',
  'tags & genres': 'remote.opdsNavLabels.tagsAndGenres',
  genres: 'remote.opdsNavLabels.genres',
  'personal shelves': 'remote.opdsNavLabels.shelves',
  shelves: 'remote.opdsNavLabels.shelves',
  'shelves & favorites': 'remote.opdsNavLabels.shelvesAndFavorites',
  'latest updated': 'remote.opdsNavLabels.latestUpdated',
  'latest updated series': 'remote.opdsNavLabels.latestUpdated',
  'recently updated': 'remote.opdsNavLabels.latestUpdated',
  'all series': 'remote.opdsNavLabels.allSeries',
  'all comic series': 'remote.opdsNavLabels.allSeries',
  series: 'remote.opdsNavLabels.series',
  collections: 'remote.opdsNavLabels.collections',
  'read lists': 'remote.opdsNavLabels.readLists',
  'reading lists': 'remote.opdsNavLabels.readLists',
  publishers: 'remote.opdsNavLabels.publishers',
  'on deck': 'remote.opdsNavLabels.onDeck',
}

function formatOpdsNavTitle(raw: string): string {
  const trimmed = raw.trim()
  if (!trimmed) return raw

  // Handle bilingual "English / 中文" titles (e.g. xmedia comic OPDS root feed)
  if (trimmed.includes(' / ')) {
    const parts = trimmed.split(' / ').map((p) => p.trim()).filter(Boolean)
    if (parts.length === 2) {
      const enKey = OPDS_STANDARD_LABEL_KEYS[parts[0]!.toLowerCase()]
      if (enKey) return t(enKey)
      return String(locale.value).startsWith('zh') ? parts[1]! : parts[0]!
    }
  }

  const key = OPDS_STANDARD_LABEL_KEYS[trimmed.toLowerCase()]
  return key ? t(key) : trimmed
}
const router = useRouter()
const appClientStore = useAppClientStore()
const snackbarStore = useSnackbarStore()
const uploadStore = useUploadStore()
const viewMode = useLibraryViewMode(() => props.domain)

interface OpdsTrailItem {
  title: string
  url: string
}

const rootFeed = ref<OpdsFeedDto | null>(null)
const rootNavLinks = ref<OpdsNavLinkDto[]>([])
const rootHasEntries = ref(false)
const activeRootHref = ref<string | null>(null)

const currentFeed = ref<OpdsFeedDto | null>(null)
const currentUrl = ref<string | undefined>(undefined)
const entries = ref<OpdsEntryDto[]>([])
const nextUrl = ref<string | null>(null)
const subTrail = ref<OpdsTrailItem[]>([])

const loading = ref(false)
const loadingMore = ref(false)
const showSkeleton = useDelayedLoading(() => loading.value && entries.value.length === 0)
const errorMsg = ref('')

const opdsCoverFailed = ref<Record<string, boolean>>({})
const opdsImportingKeys = ref<Record<string, boolean>>({})
const opdsImportedKeys = ref<Record<string, boolean>>({})
const opdsDetailEntry = ref<OpdsEntryDto | null>(null)

let requestSeq = 0

const activeKeyword = computed(() => props.keyword.trim())
const opdsSourceOptions = computed<SelectOption[]>(() =>
  appClientStore.opdsSources.map((src) => ({
    value: src.id,
    label: src.name || t('remote.unnamed'),
  })),
)

const showRootChipBar = computed(
  () => rootNavLinks.value.length > 0 && !activeKeyword.value,
)

const currentSubNavLinks = computed<OpdsNavLinkDto[]>(() => {
  if (!currentFeed.value) return []
  // Avoid repeating root nav links when viewing the root feed directly
  if (activeRootHref.value === '__root__' && subTrail.value.length === 0) return []
  return currentFeed.value.nav_links ?? []
})

function opdsImportKey(sourceId: string, href: string): string {
  return `${sourceId}::${href}`
}

function getPrimaryDownload(entry: OpdsEntryDto): OpdsDownloadLinkDto | null {
  return entry.downloads[0] ?? null
}

function isEntryImported(entry: OpdsEntryDto): boolean {
  const sourceId = props.selectedSourceId
  return entry.downloads.some((dl) => Boolean(opdsImportedKeys.value[opdsImportKey(sourceId, dl.href)]))
}

function isEntryImporting(entry: OpdsEntryDto): boolean {
  const sourceId = props.selectedSourceId
  return entry.downloads.some((dl) => Boolean(opdsImportingKeys.value[opdsImportKey(sourceId, dl.href)]))
}

interface OpdsCardItem {
  entry: OpdsEntryDto
  vm: MediaItemVM
  primaryDownload: OpdsDownloadLinkDto | null
  importing: boolean
  imported: boolean
}

const cardItems = computed<OpdsCardItem[]>(() => {
  const sourceId = props.selectedSourceId
  return entries.value.map((entry) => {
    const primaryDownload = getPrimaryDownload(entry)
    const importing = isEntryImporting(entry)
    const imported = isEntryImported(entry)
    const formatBadge = primaryDownload?.format ? primaryDownload.format.toUpperCase() : undefined
    const statusText = importing
      ? t('remote.importingBtn')
      : imported
        ? t('remote.importedBtn')
        : undefined
    const vm: MediaItemVM = {
      ref: {
        scope: 'remote',
        domain: props.domain,
        sourceId,
        ref: entry.id,
      },
      title: entry.title,
      subtitle: entry.authors.join(', ') || t('remote.opdsUnknownAuthor'),
      cover: entry.cover_url && !opdsCoverFailed.value[entry.id] ? entry.cover_url : undefined,
      badge: {
        source: formatBadge,
        sourceKind: 'remote',
        status: statusText,
      },
    }
    return {
      entry,
      vm,
      primaryDownload,
      importing,
      imported,
    }
  })
})

function buildOpdsFilename(entry: OpdsEntryDto, dl: OpdsDownloadLinkDto): string {
  const safeBase = (entry.title || 'book')
    .replace(/[\\/:*?"<>|]+/g, '_')
    .trim()
    .slice(0, 120)
  const ext = dl.format.replace(/^\.+/, '').toLowerCase()
  return ext ? `${safeBase}.${ext}` : safeBase
}

function applyFeedResult(feed: OpdsFeedDto, resolvedUrl?: string): void {
  currentFeed.value = feed
  currentUrl.value = resolvedUrl ?? feed.url
  entries.value = [...(feed.entries ?? [])]
  nextUrl.value = feed.next_url ?? null
  opdsCoverFailed.value = {}
}

async function fetchFeed(opts: {
  url?: string
  q?: string
  sourceId?: string
}): Promise<OpdsFeedDto | null> {
  const sourceId = opts.sourceId ?? props.selectedSourceId
  if (!sourceId) {
    currentFeed.value = null
    entries.value = []
    nextUrl.value = null
    return null
  }
  const seq = ++requestSeq
  loading.value = true
  errorMsg.value = ''
  try {
    const feed = await appHostApi.browseOpds(sourceId, {
      url: opts.url,
      q: opts.q,
    })
    if (seq !== requestSeq) return null
    applyFeedResult(feed, opts.url)
    return feed
  } catch (err) {
    if (seq !== requestSeq) return null
    errorMsg.value = err instanceof Error ? err.message : String(err)
    return null
  } finally {
    if (seq === requestSeq) {
      loading.value = false
    }
  }
}

async function loadRootAndInitialCategory(sourceId = props.selectedSourceId): Promise<void> {
  if (!sourceId) {
    rootFeed.value = null
    rootNavLinks.value = []
    rootHasEntries.value = false
    activeRootHref.value = null
    currentFeed.value = null
    entries.value = []
    nextUrl.value = null
    subTrail.value = []
    return
  }

  const seq = ++requestSeq
  loading.value = true
  errorMsg.value = ''
  subTrail.value = []

  try {
    const root = await appHostApi.browseOpds(sourceId)
    if (seq !== requestSeq) return

    rootFeed.value = root
    rootNavLinks.value = [...(root.nav_links ?? [])]
    rootHasEntries.value = (root.entries?.length ?? 0) > 0

    // If an external search keyword is already present, execute search directly
    if (activeKeyword.value) {
      const searchFeed = await appHostApi.browseOpds(sourceId, { q: activeKeyword.value })
      if (seq !== requestSeq) return
      applyFeedResult(searchFeed)
      return
    }

    // Standard OPDS root catalogs expose only navigation links; auto-load the first category
    if (!rootHasEntries.value && rootNavLinks.value.length > 0) {
      const firstNav = rootNavLinks.value[0]!
      activeRootHref.value = firstNav.href
      const catFeed = await appHostApi.browseOpds(sourceId, { url: firstNav.href })
      if (seq !== requestSeq) return
      applyFeedResult(catFeed, firstNav.href)
      return
    }

    activeRootHref.value = '__root__'
    applyFeedResult(root, root.url)
  } catch (err) {
    if (seq !== requestSeq) return
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    if (seq === requestSeq) {
      loading.value = false
    }
  }
}

function selectRootCategory(link: OpdsNavLinkDto | null): void {
  subTrail.value = []
  if (!link) {
    activeRootHref.value = '__root__'
    if (rootFeed.value) {
      applyFeedResult(rootFeed.value, rootFeed.value.url)
    } else {
      void loadRootAndInitialCategory()
    }
    return
  }
  if (activeRootHref.value === link.href && entries.value.length > 0 && !errorMsg.value) return
  activeRootHref.value = link.href
  entries.value = []
  nextUrl.value = null
  void fetchFeed({ url: link.href })
}

function openSubNavLink(link: OpdsNavLinkDto): void {
  if (currentFeed.value?.url || currentUrl.value) {
    subTrail.value = [
      ...subTrail.value,
      {
        title: currentFeed.value?.title || t('remote.opdsCategories'),
        url: currentUrl.value || currentFeed.value?.url || '',
      },
    ]
  }
  entries.value = []
  nextUrl.value = null
  void fetchFeed({ url: link.href })
}

function handleSubBack(): void {
  if (subTrail.value.length === 0) return
  const nextTrail = [...subTrail.value]
  const prev = nextTrail.pop()!
  subTrail.value = nextTrail
  entries.value = []
  nextUrl.value = null
  void fetchFeed({ url: prev.url })
}

async function handleLoadMore(): Promise<void> {
  const sourceId = props.selectedSourceId
  const targetUrl = nextUrl.value
  if (!sourceId || !targetUrl || loading.value || loadingMore.value) return

  const seq = requestSeq
  loadingMore.value = true
  try {
    const moreFeed = await appHostApi.browseOpds(sourceId, { url: targetUrl })
    if (seq !== requestSeq) return
    const existingIds = new Set(entries.value.map((e) => e.id))
    const appended = (moreFeed.entries ?? []).filter((e) => !existingIds.has(e.id))
    entries.value = [...entries.value, ...appended]
    nextUrl.value = moreFeed.next_url ?? null
  } catch (err) {
    if (seq !== requestSeq) return
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    loadingMore.value = false
  }
}

async function refresh(): Promise<void> {
  if (!props.selectedSourceId) return
  if (activeKeyword.value) {
    await fetchFeed({ q: activeKeyword.value })
    return
  }
  if (!rootFeed.value) {
    await loadRootAndInitialCategory()
    return
  }
  if (currentUrl.value) {
    await fetchFeed({ url: currentUrl.value })
    return
  }
  await loadRootAndInitialCategory()
}

function selectSource(nextId: string): void {
  emit('update:selectedSourceId', nextId)
  resetState(false)
  if (nextId) {
    void loadRootAndInitialCategory(nextId)
  }
}

function resetState(refetch = false, sourceId?: string): void {
  rootFeed.value = null
  rootNavLinks.value = []
  rootHasEntries.value = false
  activeRootHref.value = null
  currentFeed.value = null
  currentUrl.value = undefined
  entries.value = []
  nextUrl.value = null
  subTrail.value = []
  errorMsg.value = ''
  opdsDetailEntry.value = null
  if (refetch && (sourceId ?? props.selectedSourceId)) {
    void loadRootAndInitialCategory(sourceId ?? props.selectedSourceId)
  }
}

function closeDetail(): void {
  opdsDetailEntry.value = null
}

async function handleImportOpds(entry: OpdsEntryDto, dl: OpdsDownloadLinkDto): Promise<void> {
  const sourceId = props.selectedSourceId
  if (!sourceId) return
  const key = opdsImportKey(sourceId, dl.href)
  if (opdsImportingKeys.value[key]) return

  opdsImportingKeys.value = { ...opdsImportingKeys.value, [key]: true }
  try {
    const res = await appHostApi.importOpdsEntry(sourceId, {
      url: dl.href,
      filename: buildOpdsFilename(entry, dl),
    })
    opdsImportedKeys.value = { ...opdsImportedKeys.value, [key]: true }
    uploadStore.notifyCatalogChanged(res.media_kind)
    const targetRoute =
      res.media_kind === 'comic'
        ? `/comic/item/${encodeURIComponent(res.imported_id)}`
        : `/book/item/${encodeURIComponent(res.imported_id)}`
    snackbarStore.show({
      message: t('remote.importSuccess', { title: res.title || entry.title }),
      actionLabel: t('remote.viewInLibrary'),
      onAction: () => {
        void router.push(targetRoute)
      },
    })
  } catch (err) {
    snackbarStore.show({
      message: t('remote.importFailed', {
        message: err instanceof Error ? err.message : String(err),
      }),
      tone: 'error',
    })
  } finally {
    const next = { ...opdsImportingKeys.value }
    delete next[key]
    opdsImportingKeys.value = next
  }
}

watch(
  () => props.selectedSourceId,
  (nextId, prevId) => {
    if (nextId !== prevId && props.active) {
      resetState(false)
      if (nextId) {
        void loadRootAndInitialCategory(nextId)
      }
    }
  },
)

watch(
  () => props.active,
  (isActive) => {
    if (isActive && props.selectedSourceId && !rootFeed.value && !loading.value) {
      void loadRootAndInitialCategory()
    }
  },
)

watch(
  activeKeyword,
  (nextKw, prevKw) => {
    if (nextKw === prevKw || !props.active || !props.selectedSourceId) return
    subTrail.value = []
    entries.value = []
    nextUrl.value = null
    if (nextKw) {
      void fetchFeed({ q: nextKw })
    } else if (activeRootHref.value && activeRootHref.value !== '__root__') {
      void fetchFeed({ url: activeRootHref.value })
    } else {
      void loadRootAndInitialCategory()
    }
  },
)

onMounted(() => {
  if (props.active && props.selectedSourceId && !rootFeed.value && !loading.value) {
    void loadRootAndInitialCategory()
  }
})

defineExpose({
  selectSource,
  resetState,
  closeDetail,
  refresh,
  hasFeed: computed(() => currentFeed.value !== null),
})
</script>

<template>
  <div>
    <!-- Empty Remote OPDS Sources -->
    <MdEmptyState
      v-if="appClientStore.opdsSources.length === 0"
      compact
      :icon="LuCloud"
      :title="t('remote.opdsEmptySourcesTitle')"
      :description="t('remote.opdsEmptySourcesHint')"
    >
      <template #action>
        <MdButton variant="filled" size="sm" :icon="LuPlus" @click="emit('add-source')">
          {{ t('remote.opdsAddBtn') }}
        </MdButton>
      </template>
    </MdEmptyState>

    <div v-else class="space-y-4">
      <!-- Optional Source Selector (hidden when embedded in DomainExploreView subpage) -->
      <div v-if="!hideSourceSelector" class="w-52">
        <MdSelect
          :model-value="selectedSourceId"
          :options="opdsSourceOptions"
          :placeholder="t('remote.opdsSelectSource')"
          size="sm"
          @update:model-value="selectSource"
        />
      </div>

      <!-- Persistent Top Root Category Chips (single-line horizontal scroll, matching online plugins) -->
      <div
        v-if="showRootChipBar"
        class="no-scrollbar flex items-center gap-2 overflow-x-auto py-0.5"
      >
        <MdChip
          v-if="rootHasEntries"
          variant="filter"
          hide-check
          :label="t('remote.opdsRoot')"
          :selected="activeRootHref === '__root__'"
          @click="selectRootCategory(null)"
        />
        <MdChip
          v-for="link in rootNavLinks"
          :key="`${link.href}-${link.title}`"
          variant="filter"
          hide-check
          :label="
            link.count !== undefined && link.count !== null
              ? `${formatOpdsNavTitle(link.title)} (${link.count})`
              : formatOpdsNavTitle(link.title)
          "
          :selected="activeRootHref === link.href"
          @click="selectRootCategory(link)"
        />
      </div>

      <!-- Lightweight Breadcrumb Bar (only when drilled into a nested sub-directory) -->
      <div
        v-if="subTrail.length > 0 && currentFeed"
        class="flex items-center gap-1.5 rounded-corner-lg bg-surface-container-low px-2.5 py-1.5"
      >
        <MdIconButton
          size="sm"
          variant="standard"
          :icon="LuArrowLeft"
          :aria-label="t('remote.opdsBack')"
          :tooltip="t('remote.opdsBack')"
          @click="handleSubBack"
        />
        <span class="text-label-large min-w-0 flex-1 truncate text-on-surface">
          {{ formatOpdsNavTitle(currentFeed.title) }}
        </span>
        <span
          v-if="entries.length > 0"
          class="text-label-small shrink-0 pr-1 tabular-nums text-on-surface-variant"
        >
          {{ entries.length }}
        </span>
      </div>

      <!-- Error State -->
      <MediaErrorState
        v-if="errorMsg && entries.length === 0 && currentSubNavLinks.length === 0"
        :message="errorMsg"
        :retrying="loading"
        @retry="refresh"
      />

      <!-- Loading Skeleton Grid (zero spinning loaders) -->
      <div
        v-else-if="showSkeleton && currentSubNavLinks.length === 0"
        :class="viewMode === 'list' ? mediaListClass() : mediaGridClassFor('poster')"
        aria-busy="true"
      >
        <MdSkeleton
          v-for="n in 10"
          :key="`opds-sk-${n}`"
          :variant="viewMode === 'list' ? 'rect' : 'card'"
          :aspect="viewMode === 'list' ? undefined : 'poster'"
          :height="viewMode === 'list' ? '88px' : undefined"
        />
      </div>

      <!-- Feed Content -->
      <template v-else-if="currentFeed">
        <!-- Nested Sub-Directories (e.g. Libraries / Authors / Tags / Shelves) -->
        <section v-if="currentSubNavLinks.length > 0" class="space-y-2.5">
          <!-- Compact chips when books are also shown below; tidy multi-column cards when directory-only -->
          <div
            v-if="entries.length > 0"
            class="no-scrollbar flex items-center gap-2 overflow-x-auto py-0.5"
          >
            <MdChip
              v-for="link in currentSubNavLinks"
              :key="`sub-chip-${link.href}-${link.title}`"
              variant="assist"
              :icon="LuFolder"
              :label="
                link.count !== undefined && link.count !== null
                  ? `${formatOpdsNavTitle(link.title)} (${link.count})`
                  : formatOpdsNavTitle(link.title)
              "
              @click="openSubNavLink(link)"
            />
          </div>

          <div
            v-else
            class="grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-3"
          >
            <button
              v-for="link in currentSubNavLinks"
              :key="`sub-card-${link.href}-${link.title}`"
              type="button"
              class="md-state flex min-h-13 cursor-pointer items-center gap-3 rounded-corner-xl bg-surface-container-low px-4 py-2.5 text-left transition-colors hover:bg-surface-container"
              @click="openSubNavLink(link)"
            >
              <span class="flex h-9 w-9 shrink-0 items-center justify-center rounded-corner-full bg-surface-container-high text-primary">
                <LuFolder class="h-4 w-4" aria-hidden="true" />
              </span>
              <span class="text-body-large min-w-0 flex-1 truncate text-on-surface">
                {{ formatOpdsNavTitle(link.title) }}
              </span>
              <span
                v-if="link.count !== undefined && link.count !== null"
                class="text-label-small shrink-0 rounded-corner-full bg-surface-container-highest px-2 py-0.5 tabular-nums text-on-surface-variant"
              >
                {{ link.count }}
              </span>
              <LuChevronRight class="h-4 w-4 shrink-0 text-on-surface-variant" aria-hidden="true" />
            </button>
          </div>
        </section>

        <!-- Unified MediaItemCard Grid / List (respects Domain Appearance Display Mode) -->
        <section v-if="cardItems.length > 0" class="space-y-4">
          <div :class="viewMode === 'list' ? mediaListClass() : mediaGridClassFor('poster')">
            <MediaItemCard
              v-for="card in cardItems"
              :key="card.entry.id"
              :item="card.vm"
              aspect="poster"
              :layout="viewMode === 'list' ? 'horizontal' : 'vertical'"
              cover-style="book"
              as-button
              :show-source-badge="true"
              @select="opdsDetailEntry = card.entry"
            >
              <template #menu="{ close }">
                <MdMenuItem
                  :icon="LuExternalLink"
                  :label="t('common.viewDetails')"
                  @select="
                    () => {
                      close()
                      opdsDetailEntry = card.entry
                    }
                  "
                />
                <MdMenuItem
                  v-if="card.primaryDownload"
                  :icon="card.imported ? LuCheck : LuDownload"
                  :label="
                    card.importing
                      ? t('remote.importingBtn')
                      : card.imported
                        ? t('remote.importedBtn')
                        : t('remote.importBtn')
                  "
                  :disabled="card.importing"
                  @select="
                    () => {
                      close()
                      if (card.primaryDownload) {
                        void handleImportOpds(card.entry, card.primaryDownload)
                      }
                    }
                  "
                />
              </template>
            </MediaItemCard>
          </div>

          <!-- Preloading Infinite Scroll / Load More (no spinners) -->
          <PaginationBar
            v-if="nextUrl"
            mode="load-more"
            :has-more="Boolean(nextUrl)"
            :loading="loadingMore"
            :load-more-label="t('remote.opdsNextPage')"
            @load-more="handleLoadMore"
          />
        </section>

        <!-- Empty State -->
        <MdEmptyState
          v-if="!loading && currentSubNavLinks.length === 0 && cardItems.length === 0"
          compact
          :icon="LuBookOpen"
          :title="activeKeyword ? t('common.noResults') : t('remote.opdsEmptyFeed')"
        />
      </template>
    </div>

    <!-- OPDS Entry Detail Sheet (Full-Screen Subpage on Mobile) -->
    <MdSheet
      :open="opdsDetailEntry !== null"
      :title="opdsDetailEntry?.title || t('remote.opdsDetailTitle')"
      :subtitle="opdsDetailEntry?.authors.join(', ') || t('remote.opdsUnknownAuthor')"
      size="md"
      @close="opdsDetailEntry = null"
    >
      <template v-if="opdsDetailEntry">
        <div class="space-y-5">
          <div class="flex gap-4">
            <div
              class="book-shadow relative aspect-[2/3] w-28 shrink-0 overflow-hidden rounded-corner-md bg-surface-container"
            >
              <img
                v-if="opdsDetailEntry.cover_url && !opdsCoverFailed[opdsDetailEntry.id]"
                :src="opdsDetailEntry.cover_url"
                :alt="opdsDetailEntry.title"
                class="absolute inset-0 block h-full w-full object-cover"
                @error="opdsCoverFailed = { ...opdsCoverFailed, [opdsDetailEntry.id]: true }"
              />
              <div
                v-else
                class="flex h-full w-full items-center justify-center text-on-surface-variant/50"
              >
                <LuBookOpen class="h-8 w-8" />
              </div>
            </div>

            <div class="min-w-0 flex-1 space-y-2">
              <p
                v-if="opdsDetailEntry.updated"
                class="font-mono text-[11px] text-on-surface-variant"
              >
                {{ opdsDetailEntry.updated }}
              </p>
              <p
                v-if="opdsDetailEntry.summary"
                class="whitespace-pre-line text-xs leading-relaxed text-on-surface-variant"
              >
                {{ opdsDetailEntry.summary }}
              </p>
            </div>
          </div>

          <div class="space-y-2">
            <h4 class="text-label-medium text-on-surface-variant">
              {{ t('remote.opdsFormats') }}
            </h4>
            <div
              v-if="opdsDetailEntry.downloads.length === 0"
              class="text-body-small rounded-corner-lg bg-surface-container p-4 text-center text-on-surface-variant"
            >
              {{ t('remote.opdsNoDownload') }}
            </div>
            <div v-else class="space-y-2">
              <div
                v-for="dl in opdsDetailEntry.downloads"
                :key="dl.href"
                class="flex items-center justify-between gap-3 rounded-corner-lg bg-surface-container px-3.5 py-2.5"
              >
                <div class="min-w-0">
                  <div class="flex items-center gap-2">
                    <span
                      class="text-label-small rounded-corner-xs bg-primary-container px-1.5 py-0.5 font-mono uppercase text-on-primary-container"
                    >
                      {{ dl.format || 'FILE' }}
                    </span>
                    <span class="truncate text-xs font-medium text-on-surface">
                      {{ dl.title || dl.format }}
                    </span>
                  </div>
                  <p class="mt-0.5 truncate font-mono text-[10px] text-on-surface-variant">
                    {{ dl.media_type }}
                  </p>
                </div>

                <MdButton
                  variant="filled"
                  size="sm"
                  :icon="opdsImportedKeys[opdsImportKey(selectedSourceId, dl.href)] ? LuCheck : LuDownload"
                  :disabled="Boolean(opdsImportingKeys[opdsImportKey(selectedSourceId, dl.href)])"
                  @click="handleImportOpds(opdsDetailEntry, dl)"
                >
                  {{
                    opdsImportingKeys[opdsImportKey(selectedSourceId, dl.href)]
                      ? t('remote.importingBtn')
                      : opdsImportedKeys[opdsImportKey(selectedSourceId, dl.href)]
                        ? t('remote.importedBtn')
                        : t('remote.importBtn')
                  }}
                </MdButton>
              </div>
            </div>
          </div>
        </div>
      </template>
    </MdSheet>
  </div>
</template>
