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
  MdSkeleton,
} from '@/components/ui'
import RemoteOpdsDetailSheet from './RemoteOpdsDetailSheet.vue'
import {
  buildOpdsFilename,
  formatOpdsNavTitle as formatOpdsNavTitleRaw,
  opdsImportKey,
  type TaggedOpdsEntry,
} from './opdsLabels'
import { useDelayedLoading } from '@/composables/useDelayedLoading'
import type { MediaItemVM } from '@/sources'
import { useAppClientStore } from '@/stores/appServers'
import { useSnackbarStore } from '@/stores/snackbar'
import { useUploadStore } from '@/stores/uploads'
import type { MediaKind } from '@/types/api'

const props = withDefaults(
  defineProps<{
    domain?: MediaKind
    selectedSourceId: string | null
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

function formatOpdsNavTitle(raw: string): string {
  return formatOpdsNavTitleRaw(raw, t, String(locale.value))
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

const isAggregateMode = computed(() => !props.selectedSourceId)
const internalBrowseSourceId = ref<string>('')

const effectiveBrowseSourceId = computed<string>(() => {
  if (props.selectedSourceId) return props.selectedSourceId
  if (
    internalBrowseSourceId.value &&
    appClientStore.opdsSources.some((s) => s.id === internalBrowseSourceId.value)
  ) {
    return internalBrowseSourceId.value
  }
  return appClientStore.opdsSources[0]?.id ?? ''
})

const rootFeed = ref<OpdsFeedDto | null>(null)
const rootNavLinks = ref<OpdsNavLinkDto[]>([])
const rootHasEntries = ref(false)
const activeRootHref = ref<string | null>(null)

const currentFeed = ref<OpdsFeedDto | null>(null)
const currentUrl = ref<string | undefined>(undefined)
const taggedEntries = ref<TaggedOpdsEntry[]>([])
const nextUrl = ref<string | null>(null)
const subTrail = ref<OpdsTrailItem[]>([])

const loading = ref(false)
const loadingMore = ref(false)
const showSkeleton = useDelayedLoading(() => loading.value && taggedEntries.value.length === 0)
const errorMsg = ref('')

const opdsCoverFailed = ref<Record<string, boolean>>({})
const opdsImportingKeys = ref<Record<string, boolean>>({})
const opdsImportedKeys = ref<Record<string, boolean>>({})
const opdsDetailItem = ref<TaggedOpdsEntry | null>(null)

let requestSeq = 0

const activeKeyword = computed(() => props.keyword.trim())

const showSourceChips = computed(
  () =>
    !props.hideSourceSelector &&
    appClientStore.opdsSources.length > 1 &&
    !(isAggregateMode.value && activeKeyword.value.length > 0),
)

const showRootChipBar = computed(
  () => rootNavLinks.value.length > 0 && !activeKeyword.value,
)

const currentSubNavLinks = computed<OpdsNavLinkDto[]>(() => {
  if (!currentFeed.value || (isAggregateMode.value && activeKeyword.value.length > 0)) return []
  if (activeRootHref.value === '__root__' && subTrail.value.length === 0) return []
  return currentFeed.value.nav_links ?? []
})

function sourceNameFor(sourceId: string): string {
  const src = appClientStore.opdsSources.find((s) => s.id === sourceId)
  return src?.name || t('remote.unnamed')
}

function getPrimaryDownload(entry: OpdsEntryDto): OpdsDownloadLinkDto | null {
  return entry.downloads[0] ?? null
}

function isEntryImported(sourceId: string, entry: OpdsEntryDto): boolean {
  return entry.downloads.some((dl) => Boolean(opdsImportedKeys.value[opdsImportKey(sourceId, dl.href)]))
}

function isEntryImporting(sourceId: string, entry: OpdsEntryDto): boolean {
  return entry.downloads.some((dl) => Boolean(opdsImportingKeys.value[opdsImportKey(sourceId, dl.href)]))
}

interface OpdsCardItem {
  tagged: TaggedOpdsEntry
  vm: MediaItemVM
  primaryDownload: OpdsDownloadLinkDto | null
  importing: boolean
  imported: boolean
}

const cardItems = computed<OpdsCardItem[]>(() =>
  taggedEntries.value.map((tagged) => {
    const { sourceId, sourceName, entry } = tagged
    const primaryDownload = getPrimaryDownload(entry)
    const importing = isEntryImporting(sourceId, entry)
    const imported = isEntryImported(sourceId, entry)
    const formatBadge = primaryDownload?.format ? primaryDownload.format.toUpperCase() : undefined
    const sourceBadge =
      isAggregateMode.value && activeKeyword.value
        ? sourceName
        : formatBadge
    const statusText = importing
      ? t('remote.importingBtn')
      : imported
        ? t('remote.importedBtn')
        : isAggregateMode.value && activeKeyword.value
          ? formatBadge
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
      cover:
        entry.cover_url && !opdsCoverFailed.value[`${sourceId}:${entry.id}`]
          ? entry.cover_url
          : undefined,
      badge: {
        source: sourceBadge,
        sourceKind: 'remote',
        status: statusText,
      },
    }
    return {
      tagged,
      vm,
      primaryDownload,
      importing,
      imported,
    }
  }),
)

function applyFeedResult(sourceId: string, feed: OpdsFeedDto, resolvedUrl?: string): void {
  const sName = sourceNameFor(sourceId)
  currentFeed.value = feed
  currentUrl.value = resolvedUrl ?? feed.url
  taggedEntries.value = (feed.entries ?? []).map((entry) => ({
    sourceId,
    sourceName: sName,
    entry,
  }))
  nextUrl.value = feed.next_url ?? null
  opdsCoverFailed.value = {}
}

async function runAggregateSearch(query: string): Promise<void> {
  const sources = appClientStore.opdsSources
  if (sources.length === 0) {
    taggedEntries.value = []
    nextUrl.value = null
    return
  }

  const seq = ++requestSeq
  loading.value = true
  errorMsg.value = ''
  subTrail.value = []
  nextUrl.value = null

  try {
    const settled = await Promise.allSettled(
      sources.map(async (src) => {
        const feed = await appHostApi.browseOpds(src.id, { q: query })
        return { src, feed }
      }),
    )
    if (seq !== requestSeq) return

    const merged: TaggedOpdsEntry[] = []
    const errors: string[] = []
    let firstFeed: OpdsFeedDto | null = null

    for (const item of settled) {
      if (item.status === 'fulfilled') {
        if (!firstFeed) firstFeed = item.value.feed
        const sName = item.value.src.name || t('remote.unnamed')
        for (const entry of item.value.feed.entries ?? []) {
          merged.push({ sourceId: item.value.src.id, sourceName: sName, entry })
        }
      } else {
        errors.push(item.reason instanceof Error ? item.reason.message : String(item.reason))
      }
    }

    currentFeed.value = firstFeed ?? {
      title: query,
      url: '',
      opds_version: '',
      nav_links: [],
      entries: [],
    }
    taggedEntries.value = merged
    opdsCoverFailed.value = {}
    if (merged.length === 0 && errors.length > 0) {
      errorMsg.value = errors[0]!
    }
  } finally {
    if (seq === requestSeq) {
      loading.value = false
    }
  }
}

async function fetchFeed(opts: {
  url?: string
  q?: string
  sourceId?: string
}): Promise<OpdsFeedDto | null> {
  const sourceId = opts.sourceId ?? effectiveBrowseSourceId.value
  if (!sourceId) {
    currentFeed.value = null
    taggedEntries.value = []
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
    applyFeedResult(sourceId, feed, opts.url)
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

async function loadRootAndInitialCategory(sourceId = effectiveBrowseSourceId.value): Promise<void> {
  if (isAggregateMode.value && activeKeyword.value) {
    await runAggregateSearch(activeKeyword.value)
    return
  }

  if (!sourceId) {
    rootFeed.value = null
    rootNavLinks.value = []
    rootHasEntries.value = false
    activeRootHref.value = null
    currentFeed.value = null
    taggedEntries.value = []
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

    if (activeKeyword.value) {
      const searchFeed = await appHostApi.browseOpds(sourceId, { q: activeKeyword.value })
      if (seq !== requestSeq) return
      applyFeedResult(sourceId, searchFeed)
      return
    }

    if (!rootHasEntries.value && rootNavLinks.value.length > 0) {
      const firstNav = rootNavLinks.value[0]!
      activeRootHref.value = firstNav.href
      const catFeed = await appHostApi.browseOpds(sourceId, { url: firstNav.href })
      if (seq !== requestSeq) return
      applyFeedResult(sourceId, catFeed, firstNav.href)
      return
    }

    activeRootHref.value = '__root__'
    applyFeedResult(sourceId, root, root.url)
  } catch (err) {
    if (seq !== requestSeq) return
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    if (seq === requestSeq) {
      loading.value = false
    }
  }
}

function selectBrowseSource(nextId: string): void {
  if (isAggregateMode.value) {
    if (effectiveBrowseSourceId.value === nextId && rootFeed.value) return
    internalBrowseSourceId.value = nextId
    resetState(false)
    void loadRootAndInitialCategory(nextId)
  } else if (nextId !== props.selectedSourceId) {
    emit('update:selectedSourceId', nextId)
  }
}

function selectRootCategory(link: OpdsNavLinkDto | null): void {
  const sourceId = effectiveBrowseSourceId.value
  subTrail.value = []
  if (!link) {
    activeRootHref.value = '__root__'
    if (rootFeed.value && sourceId) {
      applyFeedResult(sourceId, rootFeed.value, rootFeed.value.url)
    } else {
      void loadRootAndInitialCategory()
    }
    return
  }
  if (activeRootHref.value === link.href && taggedEntries.value.length > 0 && !errorMsg.value) return
  activeRootHref.value = link.href
  taggedEntries.value = []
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
  taggedEntries.value = []
  nextUrl.value = null
  void fetchFeed({ url: link.href })
}

function handleSubBack(): void {
  if (subTrail.value.length === 0) return
  const nextTrail = [...subTrail.value]
  const prev = nextTrail.pop()!
  subTrail.value = nextTrail
  taggedEntries.value = []
  nextUrl.value = null
  void fetchFeed({ url: prev.url })
}

async function handleLoadMore(): Promise<void> {
  const sourceId = effectiveBrowseSourceId.value
  const targetUrl = nextUrl.value
  if (!sourceId || !targetUrl || loading.value || loadingMore.value) return

  const seq = requestSeq
  loadingMore.value = true
  try {
    const moreFeed = await appHostApi.browseOpds(sourceId, { url: targetUrl })
    if (seq !== requestSeq) return
    const existingIds = new Set(taggedEntries.value.map((e) => `${e.sourceId}:${e.entry.id}`))
    const sName = sourceNameFor(sourceId)
    const appended: TaggedOpdsEntry[] = (moreFeed.entries ?? [])
      .filter((e) => !existingIds.has(`${sourceId}:${e.id}`))
      .map((entry) => ({ sourceId, sourceName: sName, entry }))
    taggedEntries.value = [...taggedEntries.value, ...appended]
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
  if (isAggregateMode.value && activeKeyword.value) {
    await runAggregateSearch(activeKeyword.value)
    return
  }
  if (!effectiveBrowseSourceId.value) return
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

function resetState(refetch = false, sourceId?: string): void {
  rootFeed.value = null
  rootNavLinks.value = []
  rootHasEntries.value = false
  activeRootHref.value = null
  currentFeed.value = null
  currentUrl.value = undefined
  taggedEntries.value = []
  nextUrl.value = null
  subTrail.value = []
  errorMsg.value = ''
  opdsDetailItem.value = null
  if (refetch && (sourceId ?? effectiveBrowseSourceId.value)) {
    void loadRootAndInitialCategory(sourceId ?? effectiveBrowseSourceId.value)
  }
}

function closeDetail(): void {
  opdsDetailItem.value = null
}

async function handleImportOpds(
  sourceId: string,
  entry: OpdsEntryDto,
  dl: OpdsDownloadLinkDto,
): Promise<void> {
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
      void loadRootAndInitialCategory()
    }
  },
)

watch(
  () => props.active,
  (isActive) => {
    if (isActive && effectiveBrowseSourceId.value && !rootFeed.value && !loading.value) {
      void loadRootAndInitialCategory()
    }
  },
)

watch(
  activeKeyword,
  (nextKw, prevKw) => {
    if (nextKw === prevKw || !props.active) return
    subTrail.value = []
    taggedEntries.value = []
    nextUrl.value = null
    if (nextKw) {
      if (isAggregateMode.value) {
        void runAggregateSearch(nextKw)
      } else {
        void fetchFeed({ q: nextKw })
      }
    } else if (activeRootHref.value && activeRootHref.value !== '__root__') {
      void fetchFeed({ url: activeRootHref.value })
    } else {
      void loadRootAndInitialCategory()
    }
  },
)

onMounted(() => {
  if (props.active && effectiveBrowseSourceId.value && !rootFeed.value && !loading.value) {
    void loadRootAndInitialCategory()
  }
})

defineExpose({
  selectSource: selectBrowseSource,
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

    <div v-else class="space-y-3.5">
      <!-- Source Selector Chips (shown in All Remote Sources mode when multiple servers exist) -->
      <div
        v-if="showSourceChips"
        class="no-scrollbar flex items-center gap-1.5 overflow-x-auto py-0.5"
      >
        <MdChip
          v-for="src in appClientStore.opdsSources"
          :key="src.id"
          variant="filter"
          hide-check
          :icon="LuCloud"
          :label="src.name || t('remote.unnamed')"
          :selected="effectiveBrowseSourceId === src.id"
          @click="selectBrowseSource(src.id)"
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
          v-if="taggedEntries.length > 0"
          class="text-label-small shrink-0 pr-1 tabular-nums text-on-surface-variant"
        >
          {{ taggedEntries.length }}
        </span>
      </div>

      <!-- Error State -->
      <MediaErrorState
        v-if="errorMsg && taggedEntries.length === 0 && currentSubNavLinks.length === 0"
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
          <div
            v-if="taggedEntries.length > 0"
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
              :key="`${card.tagged.sourceId}:${card.tagged.entry.id}`"
              :item="card.vm"
              aspect="poster"
              :layout="viewMode === 'list' ? 'horizontal' : 'vertical'"
              cover-style="book"
              as-button
              :show-source-badge="true"
              @select="opdsDetailItem = card.tagged"
            >
              <template #menu="{ close }">
                <MdMenuItem
                  :icon="LuExternalLink"
                  :label="t('common.viewDetails')"
                  @select="
                    () => {
                      close()
                      opdsDetailItem = card.tagged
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
                        void handleImportOpds(
                          card.tagged.sourceId,
                          card.tagged.entry,
                          card.primaryDownload,
                        )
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

    <!-- OPDS Entry Detail Sheet (Fixed 2:3 Cover, Clean Layout, Full-Screen Subpage on Mobile) -->
    <RemoteOpdsDetailSheet
      :item="opdsDetailItem"
      :cover-failed="opdsCoverFailed"
      :importing-keys="opdsImportingKeys"
      :imported-keys="opdsImportedKeys"
      @close="opdsDetailItem = null"
      @import="handleImportOpds"
      @cover-error="opdsCoverFailed = { ...opdsCoverFailed, [$event]: true }"
    />
  </div>
</template>
