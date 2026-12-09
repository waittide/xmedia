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
  Button,
  DropdownMenuItem,
  MdEmptyState,
  Skeleton,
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
import { resolveLocalizedName } from '@/utils/localizedName'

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
    appClientStore.opdsRepositories.some((s) => s.id === internalBrowseSourceId.value)
  ) {
    return internalBrowseSourceId.value
  }
  return appClientStore.opdsRepositories[0]?.id ?? ''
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
    appClientStore.opdsRepositories.length > 1 &&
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
  const src = appClientStore.opdsRepositories.find((s) => s.id === sourceId)
  if (!src) return t('repository.unnamed')
  return resolveLocalizedName(src.name, src.localized_names, String(locale.value)) || src.url || t('repository.unnamed')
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
      ? t('repository.importingBtn')
      : imported
        ? t('repository.importedBtn')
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
      subtitle: entry.authors.join(', ') || t('repository.opdsUnknownAuthor'),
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
  const sources = appClientStore.opdsRepositories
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
        const sName =
          resolveLocalizedName(
            item.value.src.name,
            item.value.src.localized_names,
            String(locale.value),
          ) ||
          item.value.src.url ||
          t('repository.unnamed')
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
        title: currentFeed.value?.title || t('repository.opdsCategories'),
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
      message: t('repository.importSuccess', { title: res.title || entry.title }),
      actionLabel: t('repository.viewInLibrary'),
      onAction: () => {
        void router.push(targetRoute)
      },
    })
  } catch (err) {
    snackbarStore.show({
      message: t('repository.importFailed', {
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
      v-if="appClientStore.opdsRepositories.length === 0"
      compact
      :icon="LuCloud"
      :title="t('repository.opdsEmptyTitle')"
      :description="t('repository.opdsEmptyHint')"
    >
      <template #action>
        <Button size="sm" @click="emit('add-source')"><LuPlus class="size-3.5" /><span>
          {{ t('repository.opdsAddBtn') }}
        </span></Button>
      </template>
    </MdEmptyState>

    <div v-else class="space-y-3.5">
      <!-- Source Selector Chips (shown in All Remote Sources mode when multiple servers exist) -->
      <div
        v-if="showSourceChips"
        class="no-scrollbar flex items-center gap-1.5 overflow-x-auto py-0.5"
      >
        <Button v-for="src in appClientStore.opdsRepositories" :key="src.id" size="xs" :variant="effectiveBrowseSourceId === src.id ? 'default' : 'outline'" class="shrink-0" @click="selectBrowseSource(src.id)"><LuCloud class="size-3.5" /><span>{{ resolveLocalizedName(src.name, src.localized_names, String(locale)) || src.url || t('repository.unnamed') }}</span></Button>
      </div>

      <!-- Persistent Top Root Category Chips (single-line horizontal scroll, matching online plugins) -->
      <div
        v-if="showRootChipBar"
        class="no-scrollbar flex items-center gap-2 overflow-x-auto py-0.5"
      >
        <Button v-if="rootHasEntries" size="xs" :variant="activeRootHref === '__root__' ? 'default' : 'outline'" class="shrink-0" @click="selectRootCategory(null)">{{ t('repository.opdsRoot') }}</Button>
        <Button v-for="link in rootNavLinks" :key="`${link.href}-${link.title}`" size="xs" :variant="activeRootHref === link.href ? 'default' : 'outline'" class="shrink-0" @click="selectRootCategory(link)">{{ link.count !== undefined && link.count !== null ? `${formatOpdsNavTitle(link.title)} (${link.count})` : formatOpdsNavTitle(link.title) }}</Button>
      </div>

      <!-- Lightweight Breadcrumb Bar (only when drilled into a nested sub-directory) -->
      <div
        v-if="subTrail.length > 0 && currentFeed"
        class="flex items-center gap-1.5 rounded-lg bg-card px-2.5 py-1.5"
      >
        <Button variant="ghost" size="icon-xs" :aria-label="t('repository.opdsBack')" :title="t('repository.opdsBack')" @click="handleSubBack"><LuArrowLeft class="size-4" /></Button>
        <span class="text-xs font-medium min-w-0 flex-1 truncate text-foreground">
          {{ formatOpdsNavTitle(currentFeed.title) }}
        </span>
        <span
          v-if="taggedEntries.length > 0"
          class="text-[11px] font-medium shrink-0 pr-1 tabular-nums text-muted-foreground"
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
        <div v-for="n in 10" :key="`opds-sk-${n}`" class="flex flex-col gap-2"><Skeleton :class="viewMode === 'list' ? 'h-[88px] w-full rounded-lg' : 'aspect-[2/3] w-full rounded-lg'" /><Skeleton v-if="viewMode !== 'list'" class="h-4 w-3/4" /></div>
      </div>

      <!-- Feed Content -->
      <template v-else-if="currentFeed">
        <!-- Nested Sub-Directories (e.g. Libraries / Authors / Tags / Shelves) -->
        <section v-if="currentSubNavLinks.length > 0" class="space-y-2.5">
          <div
            v-if="taggedEntries.length > 0"
            class="no-scrollbar flex items-center gap-2 overflow-x-auto py-0.5"
          >
            <Button v-for="link in currentSubNavLinks" :key="`sub-chip-${link.href}-${link.title}`" size="xs" variant="outline" class="shrink-0" @click="openSubNavLink(link)"><LuFolder class="size-3.5" /><span>{{ link.count !== undefined && link.count !== null ? `${formatOpdsNavTitle(link.title)} (${link.count})` : formatOpdsNavTitle(link.title) }}</span></Button>
          </div>

          <div
            v-else
            class="grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-3"
          >
            <button
              v-for="link in currentSubNavLinks"
              :key="`sub-card-${link.href}-${link.title}`"
              type="button"
              class="flex min-h-13 cursor-pointer items-center gap-3 rounded-lg bg-card px-4 py-2.5 text-left transition-colors hover:bg-muted"
              @click="openSubNavLink(link)"
            >
              <span class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-muted text-primary">
                <LuFolder class="h-4 w-4" aria-hidden="true" />
              </span>
              <span class="text-sm font-medium min-w-0 flex-1 truncate text-foreground">
                {{ formatOpdsNavTitle(link.title) }}
              </span>
              <span
                v-if="link.count !== undefined && link.count !== null"
                class="text-[11px] font-medium shrink-0 rounded-full bg-muted px-2 py-0.5 tabular-nums text-muted-foreground"
              >
                {{ link.count }}
              </span>
              <LuChevronRight class="h-4 w-4 shrink-0 text-muted-foreground" aria-hidden="true" />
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
                <DropdownMenuItem @select="
                    () => {
                      close()
                      opdsDetailItem = card.tagged
                    }
                  "><LuExternalLink class="size-4 text-muted-foreground" /><span>{{ t('common.viewDetails') }}</span></DropdownMenuItem>
                <DropdownMenuItem v-if="card.primaryDownload" :disabled="card.importing" @select="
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
                  "><component :is="card.imported ? LuCheck : LuDownload" class="size-4 text-muted-foreground" /><span>{{ 
                    card.importing
                      ? t('repository.importingBtn')
                      : card.imported
                        ? t('repository.importedBtn')
                        : t('repository.importBtn')
                   }}</span></DropdownMenuItem>
              </template>
            </MediaItemCard>
          </div>

          <!-- Preloading Infinite Scroll / Load More (no spinners) -->
          <PaginationBar
            v-if="nextUrl"
            mode="load-more"
            :has-more="Boolean(nextUrl)"
            :loading="loadingMore"
            :load-more-label="t('repository.opdsNextPage')"
            @load-more="handleLoadMore"
          />
        </section>

        <!-- Empty State -->
        <MdEmptyState
          v-if="!loading && currentSubNavLinks.length === 0 && cardItems.length === 0"
          compact
          :icon="LuBookOpen"
          :title="activeKeyword ? t('common.noResults') : t('repository.opdsEmptyFeed')"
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
