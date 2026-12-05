<script setup lang="ts">
import {
  computed,
  defineAsyncComponent,
  inject,
  nextTick,
  onMounted,
  ref,
  watch,
} from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter, type LocationQueryRaw } from 'vue-router'
import {
  LuArrowLeft,
  LuCloud,
  LuDatabase,
  LuGlobe,
  LuRefreshCw,
  LuSearch,
  LuSlidersHorizontal,
  LuSparkles,
  LuX,
} from 'vue-icons-plus/lu'
import { api as coreApi } from '@/api/client'
import { DomainPoolSection } from '@/components/domain'
import ExploreAppleTvHome from '@/components/explore/ExploreAppleTvHome.vue'
import ExploreBookHome from '@/components/explore/ExploreBookHome.vue'
import ExploreComicHome from '@/components/explore/ExploreComicHome.vue'
import ExploreMusicHome from '@/components/explore/ExploreMusicHome.vue'
import { useExploreHomeData } from '@/components/explore/useExploreHomeData'
import OnlineSourceLoginModal from '@/components/online-sources/OnlineSourceLoginModal.vue'
import {
  hasSourceAuthOrSettings,
  type OnlineSourceSummaryDto,
} from '@/components/online-sources/types'
import {
  Button,
  Input,
  PullRefreshIndicator,
} from '@/components/ui'
import { clearOnlineBrowseSnapshot } from '@/composables/useBrowseSessionCache'
import { usePullToRefresh } from '@/composables/usePullToRefresh'
import { WORKSPACE_TOP_BAR_ACTIONS_ID, WORKSPACE_TOP_BAR_HOST_KEY } from '@/layouts/topBarHost'
import { getDomainPlugin, isMediaKind, type SourceScope } from '@/sources'
import { useAppClientStore } from '@/stores/appServers'
import { useDomainStore } from '@/stores/domain'
import type { CoreLibraryDto, MediaKind } from '@/types/api'

defineOptions({ name: 'DomainExploreView' })

const OnlineBookSearchSection = defineAsyncComponent(
  () => import('@/domains/book/components/OnlineBookSearchSection.vue'),
)
const OnlineComicSearchSection = defineAsyncComponent(
  () => import('@/domains/comic/components/OnlineComicSearchSection.vue'),
)
const OnlineMusicSearchSection = defineAsyncComponent(
  () => import('@/domains/music/components/OnlineMusicSearchSection.vue'),
)
const OnlineVideoSearchSection = defineAsyncComponent(
  () => import('@/domains/video/components/OnlineVideoSearchSection.vue'),
)
const RemoteOpdsBrowser = defineAsyncComponent(
  () => import('@/components/remote/RemoteOpdsBrowser.vue'),
)
const RemoteSubsonicSection = defineAsyncComponent(
  () => import('@/domains/music/components/RemoteSubsonicSection.vue'),
)
const RemoteJellyfinSection = defineAsyncComponent(
  () => import('@/domains/video/components/RemoteJellyfinSection.vue'),
)

type ExploreScope = Exclude<SourceScope, 'local'>

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const domainStore = useDomainStore()
const appClientStore = useAppClientStore()
const hasTopBarHost = inject(WORKSPACE_TOP_BAR_HOST_KEY, false)

const domain = computed<MediaKind>(() => {
  const metaDomain = route.meta.domain
  if (isMediaKind(metaDomain)) return metaDomain
  return domainStore.activeDomain
})

const domainLabel = computed(() => t(`onlineSources.domainLabel.${domain.value}`))
const activePlugin = computed(() => getDomainPlugin(domain.value))
const activeOnlineAdapter = computed(() => activePlugin.value.onlineSources.getAdapter())

const hasStoreSupport = computed(
  () =>
    typeof activeOnlineAdapter.value.fetchRepoCatalog === 'function' &&
    typeof activeOnlineAdapter.value.installRepoPlugins === 'function',
)

function readQueryStr(key: string): string {
  const raw = route.query[key]
  if (typeof raw === 'string') return raw.trim()
  if (Array.isArray(raw)) {
    const first = raw.find((v): v is string => typeof v === 'string' && v.trim().length > 0)
    return first?.trim() ?? ''
  }
  return ''
}

const isDrilledIn = ref(false)
const activeScope = ref<ExploreScope>('online')
const selectedOnlineSourceId = ref<string | null>(null)
const selectedRemoteSourceId = ref<string | null>(null)
const selectedPoolLibraryId = ref<string | null>(null)

const poolLibraries = ref<CoreLibraryDto[]>([])
const onlineSources = ref<OnlineSourceSummaryDto[]>([])
const manualRefreshing = ref(false)

const searchInput = ref('')
const committedQuery = ref('')
const searchOpen = ref(false)
const searchFieldRef = ref<InstanceType<typeof Input> | null>(null)
const loginModalSource = ref<OnlineSourceSummaryDto | null>(null)

const hubRootRef = ref<HTMLElement | null>(null)
const poolRef = ref<{ refresh?: () => Promise<void> } | null>(null)
const onlineBookRef = ref<{ refresh?: () => Promise<void> } | null>(null)
const onlineComicRef = ref<{ refresh?: () => Promise<void> } | null>(null)
const onlineMusicRef = ref<{ refresh?: () => Promise<void> } | null>(null)
const onlineVideoRef = ref<{ refresh?: () => Promise<void> } | null>(null)
const remoteOpdsRef = ref<{ refresh?: () => Promise<void> } | null>(null)
const remoteSubsonicRef = ref<{ refresh?: () => Promise<void> } | null>(null)
const remoteJellyfinRef = ref<{ refresh?: () => Promise<void> } | null>(null)

const homeData = useExploreHomeData(domain)

let metaSeq = 0
let syncingRoute = false

const enabledOnlineSources = computed(() => onlineSources.value.filter((s) => s.enabled))

const activeOnlineSource = computed<OnlineSourceSummaryDto | null>(() => {
  if (activeScope.value !== 'online' || !selectedOnlineSourceId.value) return null
  return onlineSources.value.find((s) => s.id === selectedOnlineSourceId.value) ?? null
})

const remoteProtocol = computed(() => getDomainPlugin(domain.value).onlineSources.remoteProtocol)

const remoteProtocolSources = computed(() => {
  if (!appClientStore.isStandaloneApp) return []
  if (remoteProtocol.value === 'opds') return appClientStore.opdsSources
  if (remoteProtocol.value === 'subsonic') return appClientStore.subsonicSources
  if (remoteProtocol.value === 'jellyfin') return appClientStore.jellyfinSources
  return []
})

const isSearchExpanded = computed(
  () => searchOpen.value || searchInput.value.trim().length > 0,
)

const supportsTopSearch = computed(() => isDrilledIn.value)

const searchPlaceholder = computed(() => {
  switch (domain.value) {
    case 'comic':
      return t('common.searchComic')
    case 'music':
      return t('common.searchMusic')
    case 'video':
      return t('common.searchVideo')
    case 'book':
    default:
      return t('common.searchBook')
  }
})

const activeSourceIcon = computed(() => {
  if (activeScope.value === 'pool') return LuDatabase
  if (activeScope.value === 'remote') return LuCloud
  return selectedOnlineSourceId.value ? LuSparkles : LuGlobe
})

const activeSourceLabel = computed(() => {
  if (activeScope.value === 'pool') {
    if (selectedPoolLibraryId.value) {
      const lib = poolLibraries.value.find((l) => l.id === selectedPoolLibraryId.value)
      if (lib) return lib.name
    }
    return t('domainUi.exploreAllPools')
  }
  if (activeScope.value === 'remote') {
    if (selectedRemoteSourceId.value) {
      const srv = remoteProtocolSources.value.find((s) => s.id === selectedRemoteSourceId.value)
      if (srv) return srv.name
    }
    return t('domainUi.exploreAllRemoteSources', { count: remoteProtocolSources.value.length })
  }
  if (selectedOnlineSourceId.value) {
    const src = onlineSources.value.find((s) => s.id === selectedOnlineSourceId.value)
    if (src) return src.name
  }
  return t('onlineSearch.allSources', { count: enabledOnlineSources.value.length })
})

function pushExploreQuery(query: LocationQueryRaw, replace = false): void {
  syncingRoute = true
  const nav = replace
    ? router.replace({ path: `/${domain.value}/explore`, query })
    : router.push({ path: `/${domain.value}/explore`, query })
  void nav.finally(() => {
    syncingRoute = false
  })
}

function applyRouteQuery(): void {
  const rawTab = readQueryStr('tab')
  const rawScope = readQueryStr('scope')
  const rawSource = readQueryStr('source') || readQueryStr('source_id') || readQueryStr('sourceId')
  const rawLib = readQueryStr('library')
  const rawAll = readQueryStr('all')
  const rawQ = readQueryStr('q')

  // Legacy bookmark redirect: /{domain}/explore?tab=store -> /{domain}/settings/store
  if (rawTab === 'store' && !rawScope && !rawQ) {
    void router.replace(`/${domain.value}/settings/store`)
    return
  }

  searchInput.value = rawQ
  committedQuery.value = rawQ

  if (rawScope === 'pool') {
    isDrilledIn.value = true
    activeScope.value = 'pool'
    selectedPoolLibraryId.value = rawLib || null
    return
  }

  if (rawScope === 'remote') {
    isDrilledIn.value = true
    activeScope.value = 'remote'
    selectedRemoteSourceId.value =
      rawAll === '1' ? null : rawSource || remoteProtocolSources.value[0]?.id || null
    return
  }

  if (rawScope === 'online' && (rawSource || rawAll === '1' || rawQ)) {
    isDrilledIn.value = true
    activeScope.value = 'online'
    selectedOnlineSourceId.value = rawSource || null
    return
  }

  if (rawQ) {
    isDrilledIn.value = true
    activeScope.value = 'online'
    selectedOnlineSourceId.value = rawSource || null
    return
  }

  isDrilledIn.value = false
}

async function loadSourcesForDomain(targetDomain: MediaKind): Promise<void> {
  const seq = ++metaSeq
  const plugin = getDomainPlugin(targetDomain)

  const [libsRes, onlineRes] = await Promise.allSettled([
    coreApi.listLibraries(targetDomain),
    plugin.onlineSources.getAdapter().listSources(),
  ])
  if (seq !== metaSeq) return

  if (libsRes.status === 'fulfilled') {
    poolLibraries.value = libsRes.value.filter(
      (l) => l.media_kind === targetDomain && l.kind.type === 'local_mount',
    )
    void homeData.loadPoolCovers(
      targetDomain,
      poolLibraries.value.map((l) => l.id),
    )
  } else {
    poolLibraries.value = []
    void homeData.loadPoolCovers(targetDomain, [])
  }

  if (onlineRes.status === 'fulfilled') {
    onlineSources.value = onlineRes.value
  } else {
    onlineSources.value = []
  }

  if (appClientStore.isStandaloneApp && appClientStore.remoteSources.length === 0) {
    await appClientStore.refreshSources().catch(() => {})
    if (seq !== metaSeq) return
  }

  applyRouteQuery()
}

function enterOnlinePlugin(sourceId: string | null): void {
  isDrilledIn.value = true
  activeScope.value = 'online'
  selectedOnlineSourceId.value = sourceId
  searchInput.value = ''
  committedQuery.value = ''
  searchOpen.value = false
  const query: LocationQueryRaw = sourceId
    ? { scope: 'online', source: sourceId }
    : { scope: 'online', all: '1' }
  pushExploreQuery(query, false)
}

function enterRemoteSource(sourceId: string | null): void {
  isDrilledIn.value = true
  activeScope.value = 'remote'
  selectedRemoteSourceId.value = sourceId
  searchInput.value = ''
  committedQuery.value = ''
  searchOpen.value = false
  const query: LocationQueryRaw = sourceId
    ? { scope: 'remote', source: sourceId }
    : { scope: 'remote', all: '1' }
  pushExploreQuery(query, false)
}

function enterPoolLibrary(libraryId: string | null): void {
  isDrilledIn.value = true
  activeScope.value = 'pool'
  selectedPoolLibraryId.value = libraryId
  searchInput.value = ''
  committedQuery.value = ''
  searchOpen.value = false
  const query: LocationQueryRaw = libraryId
    ? { scope: 'pool', library: libraryId }
    : { scope: 'pool' }
  pushExploreQuery(query, false)
}

function handleQuickSearch(keyword: string): void {
  const trimmed = keyword.trim()
  if (!trimmed) return
  searchInput.value = trimmed
  committedQuery.value = trimmed
  searchOpen.value = false
  isDrilledIn.value = true

  if (enabledOnlineSources.value.length > 0) {
    activeScope.value = 'online'
    selectedOnlineSourceId.value = null
    pushExploreQuery({ scope: 'online', all: '1', q: trimmed }, false)
    return
  }
  if (poolLibraries.value.length > 0) {
    activeScope.value = 'pool'
    selectedPoolLibraryId.value = null
    pushExploreQuery({ scope: 'pool', q: trimmed }, false)
    return
  }
  if (remoteProtocolSources.value.length > 0) {
    activeScope.value = 'remote'
    selectedRemoteSourceId.value = remoteProtocolSources.value[0]?.id ?? null
    const query: LocationQueryRaw = selectedRemoteSourceId.value
      ? { scope: 'remote', source: selectedRemoteSourceId.value, q: trimmed }
      : { scope: 'remote', all: '1', q: trimmed }
    pushExploreQuery(query, false)
    return
  }
  activeScope.value = 'online'
  selectedOnlineSourceId.value = null
  pushExploreQuery({ scope: 'online', all: '1', q: trimmed }, false)
}

function backToHub(): void {
  isDrilledIn.value = false
  searchInput.value = ''
  committedQuery.value = ''
  searchOpen.value = false
  pushExploreQuery({}, false)
}

function goManageRemote(): void {
  void router.push(`/${domain.value}/settings/remote`)
}

function openPluginQuickSettings(src: OnlineSourceSummaryDto): void {
  if (hasSourceAuthOrSettings(src)) {
    loginModalSource.value = src
  } else {
    void router.push(`/${domain.value}/settings/sources`)
  }
}

function handleSourceUpdated(updated: OnlineSourceSummaryDto): void {
  onlineSources.value = onlineSources.value.map((s) => (s.id === updated.id ? updated : s))
  if (loginModalSource.value?.id === updated.id) {
    loginModalSource.value = updated
  }
  clearOnlineBrowseSnapshot(domain.value)
  if (isDrilledIn.value && activeScope.value === 'online') {
    void handleRefresh()
  }
}

function openSearch(): void {
  searchOpen.value = true
  void nextTick(() => {
    searchFieldRef.value?.focus()
  })
}

function closeSearch(): void {
  searchOpen.value = false
}

function toggleSearch(): void {
  if (isSearchExpanded.value) {
    if (searchInput.value.trim()) {
      handleSearchClear()
    } else {
      closeSearch()
    }
  } else {
    openSearch()
  }
}

function handleSearchSubmit(): void {
  committedQuery.value = searchInput.value.trim()
  const query: LocationQueryRaw = { ...route.query }
  if (committedQuery.value) {
    query.q = committedQuery.value
  } else {
    delete query.q
  }
  pushExploreQuery(query, true)
}

function handleSearchClear(): void {
  searchInput.value = ''
  committedQuery.value = ''
  searchOpen.value = false
  const query: LocationQueryRaw = { ...route.query }
  delete query.q
  pushExploreQuery(query, true)
}

function handleOnlineKeywordSync(nextKw: string): void {
  const trimmed = nextKw.trim()
  searchInput.value = trimmed
  committedQuery.value = trimmed
  const query: LocationQueryRaw = { ...route.query }
  if (trimmed) query.q = trimmed
  else delete query.q
  pushExploreQuery(query, true)
}

function handleOnlineSourceSync(nextSourceId: string | null): void {
  selectedOnlineSourceId.value = nextSourceId
  const query: LocationQueryRaw = { ...route.query, scope: 'online' }
  if (nextSourceId) {
    query.source = nextSourceId
    delete query.all
  } else {
    delete query.source
    query.all = '1'
  }
  pushExploreQuery(query, true)
}

async function handleRefresh(): Promise<void> {
  if (manualRefreshing.value) return
  manualRefreshing.value = true
  try {
    if (!isDrilledIn.value) {
      await Promise.allSettled([
        homeData.load(domain.value),
        loadSourcesForDomain(domain.value),
      ])
    } else if (activeScope.value === 'pool') {
      await poolRef.value?.refresh?.()
    } else if (activeScope.value === 'remote') {
      if (domain.value === 'book' || domain.value === 'comic') {
        await remoteOpdsRef.value?.refresh?.()
      } else if (domain.value === 'music') {
        await remoteSubsonicRef.value?.refresh?.()
      } else if (domain.value === 'video') {
        await remoteJellyfinRef.value?.refresh?.()
      }
    } else {
      clearOnlineBrowseSnapshot(domain.value)
      if (domain.value === 'book') await onlineBookRef.value?.refresh?.()
      else if (domain.value === 'comic') await onlineComicRef.value?.refresh?.()
      else if (domain.value === 'music') await onlineMusicRef.value?.refresh?.()
      else if (domain.value === 'video') await onlineVideoRef.value?.refresh?.()
    }
  } finally {
    manualRefreshing.value = false
  }
}

const hubPtrEnabled = computed(() => !isDrilledIn.value)
const hubPtr = usePullToRefresh(hubRootRef, manualRefreshing, handleRefresh, {
  enabled: hubPtrEnabled,
})

watch(
  domain,
  (nextDomain) => {
    poolLibraries.value = []
    onlineSources.value = []
    selectedOnlineSourceId.value = null
    selectedRemoteSourceId.value = null
    selectedPoolLibraryId.value = null
    searchOpen.value = false
    applyRouteQuery()
    void homeData.load(nextDomain)
    void loadSourcesForDomain(nextDomain)
  },
  { immediate: true },
)

watch(
  () => route.query,
  () => {
    if (syncingRoute) return
    applyRouteQuery()
  },
)

onMounted(() => {
  applyRouteQuery()
})
</script>

<template>
  <div
    ref="hubRootRef"
    class="px-4 pt-1 pb-8 sm:px-6 sm:pt-3 sm:pb-10 lg:px-8"
    @touchstart.passive="hubPtr.onTouchStart"
    @touchmove="hubPtr.onTouchMove"
    @touchend="hubPtr.onTouchEnd"
    @touchcancel="hubPtr.onTouchEnd"
  >
    <div class="mx-auto w-full max-w-7xl space-y-4">
      <PullRefreshIndicator
        v-if="hubPtrEnabled"
        :pull-distance="hubPtr.pullDistance.value"
        :progress="hubPtr.progress.value"
        :ready="hubPtr.readyToRelease.value"
        :refreshing="manualRefreshing"
      />

      <!-- TopAppBar Actions -->
      <Teleport v-if="hasTopBarHost" :to="`#${WORKSPACE_TOP_BAR_ACTIONS_ID}`" defer>
        <Button
          v-if="supportsTopSearch"
          class="sm:hidden"
          size="icon-sm"
          :variant="isSearchExpanded ? 'secondary' : 'ghost'"
          :aria-label="searchPlaceholder"
          @click="toggleSearch"
        >
          <LuSearch class="size-4" />
        </Button>

        <Button
          variant="ghost"
          size="icon-sm"
          :disabled="manualRefreshing"
          :aria-label="t('common.refresh')"
          :title="t('common.refresh')"
          @click="handleRefresh"
        >
          <LuRefreshCw class="size-4" />
        </Button>
      </Teleport>

      <!-- =============================================================== -->
      <!-- MODE A: DOMAIN-TAILORED EXPLORE HOME                            -->
      <!-- =============================================================== -->
      <template v-if="!isDrilledIn">
        <ExploreBookHome
          v-if="domain === 'book'"
          :loading="homeData.loading.value"
          :error="homeData.error.value"
          :overview="homeData.bookOverview.value"
          :pool-covers="homeData.poolCovers.value"
          :pool-preview="homeData.poolPreview.value"
          :binding-ids="homeData.bindingPoolIds.value"
          :online-sources="onlineSources"
          :remote-sources="remoteProtocolSources"
          :pool-libraries="poolLibraries"
          :has-store-support="hasStoreSupport"
          @retry="homeData.load(domain)"
          @quick-search="handleQuickSearch"
          @enter-plugin="enterOnlinePlugin"
          @enter-remote="enterRemoteSource"
          @enter-pool="enterPoolLibrary"
          @bind-pool-item="homeData.bindPoolPreviewItem('book', $event)"
        />
        <ExploreComicHome
          v-else-if="domain === 'comic'"
          :loading="homeData.loading.value"
          :error="homeData.error.value"
          :overview="homeData.comicOverview.value"
          :pool-covers="homeData.poolCovers.value"
          :pool-preview="homeData.poolPreview.value"
          :binding-ids="homeData.bindingPoolIds.value"
          :online-sources="onlineSources"
          :remote-sources="remoteProtocolSources"
          :pool-libraries="poolLibraries"
          :has-store-support="hasStoreSupport"
          @retry="homeData.load(domain)"
          @quick-search="handleQuickSearch"
          @enter-plugin="enterOnlinePlugin"
          @enter-remote="enterRemoteSource"
          @enter-pool="enterPoolLibrary"
          @bind-pool-item="homeData.bindPoolPreviewItem('comic', $event)"
        />
        <ExploreMusicHome
          v-else-if="domain === 'music'"
          :loading="homeData.loading.value"
          :error="homeData.error.value"
          :overview="homeData.musicOverview.value"
          :refreshing-random="homeData.refreshingRandomMusic.value"
          :pool-covers="homeData.poolCovers.value"
          :pool-preview="homeData.poolPreview.value"
          :binding-ids="homeData.bindingPoolIds.value"
          :online-sources="onlineSources"
          :remote-sources="remoteProtocolSources"
          :pool-libraries="poolLibraries"
          :has-store-support="hasStoreSupport"
          @retry="homeData.load(domain)"
          @refresh-random="homeData.refreshRandomMusic()"
          @quick-search="handleQuickSearch"
          @enter-plugin="enterOnlinePlugin"
          @enter-remote="enterRemoteSource"
          @enter-pool="enterPoolLibrary"
          @bind-pool-item="homeData.bindPoolPreviewItem('music', $event)"
        />
        <ExploreAppleTvHome
          v-else
          :domain="domain"
          :loading="homeData.loading.value"
          :error="homeData.error.value"
          :shelves="homeData.shelves.value"
          :pool-covers="homeData.poolCovers.value"
          :pool-preview="homeData.poolPreview.value"
          :binding-ids="homeData.bindingPoolIds.value"
          :online-sources="onlineSources"
          :remote-sources="remoteProtocolSources"
          :pool-libraries="poolLibraries"
          :has-store-support="hasStoreSupport"
          @retry="homeData.load(domain)"
          @enter-plugin="enterOnlinePlugin"
          @enter-remote="enterRemoteSource"
          @enter-pool="enterPoolLibrary"
          @bind-pool-item="homeData.bindPoolPreviewItem(domain, $event)"
        />
      </template>

      <!-- =============================================================== -->
      <!-- MODE B: DEDICATED PLUGIN / REMOTE / POOL EXPLORE DISPLAY PAGE   -->
      <!-- =============================================================== -->
      <template v-else>
        <!-- Dedicated Subpage Header Bar with Back to Explore + Search -->
        <div class="flex flex-col gap-2.5">
          <div class="flex items-center justify-between gap-2.5">
            <div class="flex min-w-0 flex-1 items-center gap-1.5">
              <Button
                variant="ghost"
                size="icon-sm"
                :aria-label="t('common.back')"
                :title="t('common.back')"
                @click="backToHub"
              >
                <LuArrowLeft class="size-4" />
              </Button>
              <component
                :is="activeSourceIcon"
                class="h-4.5 w-4.5 shrink-0 text-primary"
                aria-hidden="true"
              />
              <h2 class="min-w-0 truncate text-base font-semibold text-foreground">
                {{ activeSourceLabel }}
              </h2>
              <Button
                v-if="activeOnlineSource"
                variant="ghost"
                size="icon-sm"
                :aria-label="t('onlineSources.menu.login')"
                :title="t('onlineSources.menu.login')"
                @click="openPluginQuickSettings(activeOnlineSource)"
              >
                <LuSlidersHorizontal class="size-4" />
              </Button>
            </div>

            <!-- Desktop (>=600px) Inline Search Capsule -->
            <form
              v-if="supportsTopSearch"
              class="hidden sm:block sm:w-64 md:w-72 lg:w-80"
              @submit.prevent="handleSearchSubmit"
            >
              <div class="relative">
                <Input
                  :model-value="searchInput"
                  type="search"
                  class="h-8 pr-8"
                  :placeholder="searchPlaceholder"
                  @update:model-value="searchInput = $event"
                />
                <button
                  v-if="searchInput"
                  type="button"
                  class="absolute top-1/2 right-2 -translate-y-1/2 cursor-pointer rounded-sm p-0.5 text-muted-foreground hover:text-foreground"
                  :aria-label="t('common.clear')"
                  @click="handleSearchClear"
                >
                  <LuX class="size-3.5" />
                </button>
              </div>
            </form>
          </div>

          <!-- Mobile (<600px) On-Demand Collapsible Search Bar -->
          <form
            v-if="supportsTopSearch && isSearchExpanded"
            class="flex items-center gap-1.5 sm:hidden"
            @submit.prevent="handleSearchSubmit"
            @keydown.esc="!searchInput.trim() ? closeSearch() : undefined"
          >
            <div class="min-w-0 flex-1">
              <div class="relative flex-1">
                <Input
                  ref="searchFieldRef"
                  :model-value="searchInput"
                  type="search"
                  class="h-8 pr-8"
                  :placeholder="searchPlaceholder"
                  @update:model-value="searchInput = $event"
                />
                <button
                  v-if="searchInput"
                  type="button"
                  class="absolute top-1/2 right-2 -translate-y-1/2 cursor-pointer rounded-sm p-0.5 text-muted-foreground hover:text-foreground"
                  :aria-label="t('common.clear')"
                  @click="handleSearchClear"
                >
                  <LuX class="size-3.5" />
                </button>
              </div>
            </div>
            <Button
              v-if="!searchInput.trim()"
              variant="ghost"
              size="icon-sm"
              :aria-label="t('common.close')"
              @click="handleSearchClear"
            >
              <LuX class="size-4" />
            </Button>
          </form>
        </div>

        <!-- 1. Server Shared Pool Content -->
        <DomainPoolSection
          v-if="activeScope === 'pool'"
          ref="poolRef"
          :domain="domain"
          :search-query="searchInput"
          :library-id="selectedPoolLibraryId"
          hide-library-selector
          @update:library-id="enterPoolLibrary($event)"
        />

        <!-- 2. Remote Protocol Content (OPDS / OpenSubsonic / Jellyfin) -->
        <template v-else-if="activeScope === 'remote'">
          <RemoteOpdsBrowser
            v-if="domain === 'book' || domain === 'comic'"
            ref="remoteOpdsRef"
            :domain="domain"
            :selected-source-id="selectedRemoteSourceId"
            :keyword="committedQuery"
            :active="true"
            :hide-source-selector="Boolean(selectedRemoteSourceId)"
            @update:selected-source-id="enterRemoteSource"
            @add-source="goManageRemote"
          />
          <RemoteSubsonicSection
            v-else-if="domain === 'music'"
            ref="remoteSubsonicRef"
            :keyword="committedQuery"
            :selected-source-id="selectedRemoteSourceId"
            :hide-source-selector="Boolean(selectedRemoteSourceId)"
            @update:source-id="
              (id) => {
                if (id) enterRemoteSource(id)
              }
            "
          />
          <RemoteJellyfinSection
            v-else-if="domain === 'video'"
            ref="remoteJellyfinRef"
            :keyword="committedQuery"
            :selected-source-id="selectedRemoteSourceId"
            :hide-source-selector="Boolean(selectedRemoteSourceId)"
            @update:source-id="
              (id) => {
                if (id) enterRemoteSource(id)
              }
            "
          />
        </template>

        <!-- 3. Online Plugin Sources Discovery & Search -->
        <template v-else>
          <OnlineBookSearchSection
            v-if="domain === 'book'"
            ref="onlineBookRef"
            :keyword="committedQuery"
            :initial-source-id="selectedOnlineSourceId"
            :show-search-input="false"
            hide-source-selector
            @update:keyword="handleOnlineKeywordSync"
            @update:source-id="handleOnlineSourceSync"
          />
          <OnlineComicSearchSection
            v-else-if="domain === 'comic'"
            ref="onlineComicRef"
            :keyword="committedQuery"
            :initial-source-id="selectedOnlineSourceId"
            :show-search-input="false"
            hide-source-selector
            @update:keyword="handleOnlineKeywordSync"
            @update:source-id="handleOnlineSourceSync"
          />
          <OnlineMusicSearchSection
            v-else-if="domain === 'music'"
            ref="onlineMusicRef"
            :keyword="committedQuery"
            :initial-source-id="selectedOnlineSourceId"
            :show-search-input="false"
            hide-source-selector
            @update:keyword="handleOnlineKeywordSync"
            @update:source-id="handleOnlineSourceSync"
          />
          <OnlineVideoSearchSection
            v-else-if="domain === 'video'"
            ref="onlineVideoRef"
            :keyword="committedQuery"
            :initial-source-id="selectedOnlineSourceId"
            :show-search-input="false"
            hide-source-selector
            @update:keyword="handleOnlineKeywordSync"
            @update:source-id="handleOnlineSourceSync"
          />
        </template>
      </template>

      <!-- Plugin Login / Quick Settings Modal (when drilled into a single plugin) -->
      <OnlineSourceLoginModal
        :open="loginModalSource !== null"
        :domain-label="domainLabel"
        :source="loginModalSource"
        :run-plugin-auth="activeOnlineAdapter.runPluginAuth"
        :update-plugin-settings="activeOnlineAdapter.updatePluginSettings"
        :build-proxy-image-url="activeOnlineAdapter.buildProxyImageUrl"
        @close="loginModalSource = null"
        @updated="handleSourceUpdated"
      />
    </div>
  </div>
</template>
