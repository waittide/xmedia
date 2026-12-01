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
  LuChevronRight,
  LuCloud,
  LuDatabase,
  LuGlobe,
  LuLibrary,
  LuRefreshCw,
  LuSearch,
  LuSettings2,
  LuSparkles,
  LuStore,
  LuX,
} from 'vue-icons-plus/lu'
import { api as coreApi } from '@/api/client'
import { DomainPoolSection } from '@/components/domain'
import OnlineSourceStorePanel from '@/components/online-sources/OnlineSourceStorePanel.vue'
import { parseSourceGroups } from '@/components/online-sources/sourceGroups'
import type { OnlineSourceSummaryDto } from '@/components/online-sources/types'
import {
  MdButton,
  MdEmptyState,
  MdIconButton,
  MdSkeleton,
  MdTextField,
  PullRefreshIndicator,
} from '@/components/ui'
import { useDelayedLoading } from '@/composables/useDelayedLoading'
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
type ExploreHubTab = 'plugins' | 'store'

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
const activeOnlineAdapter = computed(() =>
  getDomainPlugin(domain.value).onlineSources.getAdapter(),
)
const hasStoreSupport = computed(() =>
  Boolean(activeOnlineAdapter.value.fetchRepoCatalog && activeOnlineAdapter.value.installRepoPlugins),
)

function readQueryStr(key: string): string {
  const raw = route.query[key]
  if (typeof raw === 'string') return raw.trim()
  if (Array.isArray(raw)) {
    const hit = raw.find((v): v is string => typeof v === 'string' && v.trim().length > 0)
    return hit ? hit.trim() : ''
  }
  return ''
}

const poolLibraries = ref<CoreLibraryDto[]>([])
const onlineSources = ref<OnlineSourceSummaryDto[]>([])
const loadingHub = ref(false)
const showHubSkeleton = useDelayedLoading(loadingHub)

const activeHubTab = ref<ExploreHubTab>('plugins')
const isDrilledIn = ref(false)
const activeScope = ref<ExploreScope>('online')
const selectedPoolLibraryId = ref<string | null>(null)
const selectedOnlineSourceId = ref<string | null>(null)
const selectedRemoteSourceId = ref<string | null>(null)

const searchInput = ref(readQueryStr('q'))
const committedQuery = ref(readQueryStr('q'))
const searchOpen = ref(false)
const manualRefreshing = ref(false)
const searchFieldRef = ref<InstanceType<typeof MdTextField> | null>(null)
const hubRootRef = ref<HTMLElement | null>(null)
const storePanelRef = ref<{ refresh?: () => Promise<void> } | null>(null)

const poolRef = ref<{ refresh?: () => Promise<void> } | null>(null)
const onlineBookRef = ref<{ refresh?: () => Promise<void> } | null>(null)
const onlineComicRef = ref<{ refresh?: () => Promise<void> } | null>(null)
const onlineMusicRef = ref<{ refresh?: () => Promise<void> } | null>(null)
const onlineVideoRef = ref<{ refresh?: () => Promise<void> } | null>(null)
const remoteSubsonicRef = ref<{ refresh?: () => Promise<void> } | null>(null)
const remoteJellyfinRef = ref<{ refresh?: () => Promise<void> } | null>(null)

let metaSeq = 0
let syncingRoute = false

const enabledOnlineSources = computed(() => onlineSources.value.filter((s) => s.enabled))

const remoteProtocol = computed(() => getDomainPlugin(domain.value).onlineSources.remoteProtocol)

const remoteProtocolSources = computed(() => {
  if (!appClientStore.isStandaloneApp) return []
  if (remoteProtocol.value === 'opds') return appClientStore.opdsSources
  if (remoteProtocol.value === 'subsonic') return appClientStore.subsonicSources
  if (remoteProtocol.value === 'jellyfin') return appClientStore.jellyfinSources
  return []
})

const hasRemoteOrPoolSources = computed(
  () => remoteProtocolSources.value.length > 0 || poolLibraries.value.length > 0,
)

const isSearchExpanded = computed(
  () => searchOpen.value || searchInput.value.trim().length > 0,
)

const supportsTopSearch = computed(() => {
  if (!isDrilledIn.value) return false
  if (activeScope.value === 'remote' && (domain.value === 'book' || domain.value === 'comic')) {
    return false
  }
  return true
})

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
    const srv = remoteProtocolSources.value.find((s) => s.id === selectedRemoteSourceId.value)
    if (srv) return srv.name
    return t('settings.navDomainRemote')
  }
  if (selectedOnlineSourceId.value) {
    const src = enabledOnlineSources.value.find((s) => s.id === selectedOnlineSourceId.value)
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

  searchInput.value = rawQ
  committedQuery.value = rawQ

  // Explicit deep link into a plugin, remote source, pool library, or search query
  if (rawScope === 'pool') {
    isDrilledIn.value = true
    activeScope.value = 'pool'
    selectedPoolLibraryId.value = rawLib || null
    return
  }

  if (rawScope === 'remote') {
    isDrilledIn.value = true
    activeScope.value = 'remote'
    selectedRemoteSourceId.value = rawSource || remoteProtocolSources.value[0]?.id || null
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

  // Otherwise stay on the Explore Hub (50/50 Plugins & Store tabs)
  isDrilledIn.value = false
  activeHubTab.value = rawTab === 'store' && hasStoreSupport.value ? 'store' : 'plugins'
}

async function loadSourcesForDomain(targetDomain: MediaKind): Promise<void> {
  const seq = ++metaSeq
  loadingHub.value = true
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
  } else {
    poolLibraries.value = []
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

  loadingHub.value = false
  applyRouteQuery()
}

function selectHubTab(tab: ExploreHubTab): void {
  if (activeHubTab.value === tab && !isDrilledIn.value) return
  activeHubTab.value = tab
  isDrilledIn.value = false
  pushExploreQuery(tab === 'store' ? { tab: 'store' } : {}, true)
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

function enterRemoteSource(sourceId: string): void {
  isDrilledIn.value = true
  activeScope.value = 'remote'
  selectedRemoteSourceId.value = sourceId
  searchInput.value = ''
  committedQuery.value = ''
  searchOpen.value = false
  pushExploreQuery({ scope: 'remote', source: sourceId }, false)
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

function backToHub(): void {
  isDrilledIn.value = false
  activeHubTab.value = 'plugins'
  searchInput.value = ''
  committedQuery.value = ''
  searchOpen.value = false
  pushExploreQuery({}, false)
}

function goManageSources(): void {
  void router.push(`/${domain.value}/settings/sources`)
}

function goManageRemote(): void {
  void router.push(`/${domain.value}/settings/remote`)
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

function handleOnlineKeywordSync(next: string): void {
  searchInput.value = next
  committedQuery.value = next
}

function handleOnlineSourceSync(next: string | null): void {
  if (selectedOnlineSourceId.value === next) return
  selectedOnlineSourceId.value = next
  const query: LocationQueryRaw = { ...route.query, scope: 'online' }
  if (next) {
    query.source = next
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
      if (activeHubTab.value === 'store') {
        await storePanelRef.value?.refresh?.()
      } else {
        await loadSourcesForDomain(domain.value)
      }
      return
    }
    if (activeScope.value === 'pool') {
      await poolRef.value?.refresh?.()
    } else if (activeScope.value === 'remote') {
      if (domain.value === 'music') {
        await remoteSubsonicRef.value?.refresh?.()
      } else if (domain.value === 'video') {
        await remoteJellyfinRef.value?.refresh?.()
      } else {
        await appClientStore.refreshSources()
      }
    } else {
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
    class="px-4 pt-1 pb-6 sm:px-6 sm:pt-3 sm:pb-8 lg:px-8"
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
        <MdIconButton
          v-if="supportsTopSearch"
          class="sm:hidden"
          size="sm"
          :variant="isSearchExpanded ? 'tonal' : 'standard'"
          :icon="LuSearch"
          :aria-label="searchPlaceholder"
          @click="toggleSearch"
        />

        <MdIconButton
          variant="standard"
          size="sm"
          :icon="LuRefreshCw"
          :loading="manualRefreshing"
          :aria-label="t('common.refresh')"
          :tooltip="t('common.refresh')"
          @click="handleRefresh"
        />
      </Teleport>

      <!-- =============================================================== -->
      <!-- MODE A: EXPLORE HUB (50% / 50% Plugins & Store Tabs)            -->
      <!-- =============================================================== -->
      <template v-if="!isDrilledIn">
        <!-- Equal-Width 50% / 50% Tab Switcher -->
        <div
          role="tablist"
          :aria-label="t('nav.explore')"
          class="grid w-full grid-cols-2 gap-1 rounded-corner-full bg-surface-container-low p-1 select-none"
        >
          <button
            type="button"
            role="tab"
            :aria-selected="activeHubTab === 'plugins'"
            class="md-state text-label-large inline-flex h-10 cursor-pointer items-center justify-center gap-2 rounded-corner-full transition-colors duration-150 ease-standard"
            :class="
              activeHubTab === 'plugins'
                ? 'bg-secondary-container font-medium text-on-secondary-container'
                : 'text-on-surface-variant hover:text-on-surface'
            "
            @click="selectHubTab('plugins')"
          >
            <LuGlobe class="h-4 w-4 shrink-0" aria-hidden="true" />
            <span>{{ t('domainUi.exploreTabPlugins') }}</span>
          </button>

          <button
            type="button"
            role="tab"
            :aria-selected="activeHubTab === 'store'"
            :disabled="!hasStoreSupport"
            class="md-state text-label-large inline-flex h-10 cursor-pointer items-center justify-center gap-2 rounded-corner-full transition-colors duration-150 ease-standard disabled:cursor-not-allowed disabled:opacity-40"
            :class="
              activeHubTab === 'store'
                ? 'bg-secondary-container font-medium text-on-secondary-container'
                : 'text-on-surface-variant hover:text-on-surface'
            "
            @click="selectHubTab('store')"
          >
            <LuStore class="h-4 w-4 shrink-0" aria-hidden="true" />
            <span>{{ t('domainUi.exploreTabStore') }}</span>
          </button>
        </div>

        <!-- TAB 1: PLUGINS (Remote Sources + Shared Pools on top, Installed Plugins below) -->
        <div v-if="activeHubTab === 'plugins'" class="space-y-5">
          <!-- Loading Skeleton -->
          <div v-if="showHubSkeleton && enabledOnlineSources.length === 0 && !hasRemoteOrPoolSources" class="space-y-2.5">
            <MdSkeleton v-for="i in 4" :key="`hub-sk-${i}`" variant="rect" height="52px" />
          </div>

          <template v-else>
            <!-- Section 1: Remote Sources & Shared Pool Libraries -->
            <section v-if="hasRemoteOrPoolSources" class="space-y-2">
              <div class="flex items-center justify-between gap-2 px-1">
                <h2 class="text-label-large text-primary">
                  {{ t('domainUi.exploreRemoteSectionTitle') }}
                </h2>
                <button
                  v-if="appClientStore.isStandaloneApp && remoteProtocol"
                  type="button"
                  class="text-label-medium cursor-pointer text-on-surface-variant transition-colors hover:text-primary"
                  @click="goManageRemote"
                >
                  {{ t('common.manage') }}
                </button>
              </div>

              <div class="divide-y divide-outline-variant/25 overflow-hidden rounded-corner-xl bg-surface-container-low">
                <!-- Standalone App Remote Protocol Servers -->
                <button
                  v-for="srv in remoteProtocolSources"
                  :key="`remote-${srv.id}`"
                  type="button"
                  class="md-state flex min-h-13 w-full cursor-pointer items-center gap-3 px-4 py-2.5 text-left transition-colors hover:bg-surface-container"
                  @click="enterRemoteSource(srv.id)"
                >
                  <span class="flex h-9 w-9 shrink-0 items-center justify-center rounded-corner-full bg-primary-container/70 text-on-primary-container">
                    <LuCloud class="h-4.5 w-4.5" aria-hidden="true" />
                  </span>
                  <span class="min-w-0 flex-1">
                    <span class="text-body-large block truncate text-on-surface">
                      {{ srv.name }}
                    </span>
                    <span class="text-body-small block truncate text-on-surface-variant">
                      {{ srv.protocol.toUpperCase() }} · {{ srv.url }}
                    </span>
                  </span>
                  <LuChevronRight class="h-4 w-4 shrink-0 text-on-surface-variant" aria-hidden="true" />
                </button>

                <!-- Server Shared Pool Libraries -->
                <button
                  v-for="lib in poolLibraries"
                  :key="`pool-${lib.id}`"
                  type="button"
                  class="md-state flex min-h-13 w-full cursor-pointer items-center gap-3 px-4 py-2.5 text-left transition-colors hover:bg-surface-container"
                  @click="enterPoolLibrary(lib.id)"
                >
                  <span class="flex h-9 w-9 shrink-0 items-center justify-center rounded-corner-full bg-secondary-container/70 text-on-secondary-container">
                    <LuLibrary class="h-4.5 w-4.5" aria-hidden="true" />
                  </span>
                  <span class="min-w-0 flex-1">
                    <span class="text-body-large block truncate text-on-surface">
                      {{ lib.name }}
                    </span>
                    <span class="text-body-small block truncate text-on-surface-variant">
                      {{ t('domainUi.explorePoolGroup') }} · {{ lib.item_count }}
                    </span>
                  </span>
                  <LuChevronRight class="h-4 w-4 shrink-0 text-on-surface-variant" aria-hidden="true" />
                </button>
              </div>
            </section>

            <!-- Section 2: Installed Plugins List -->
            <section class="space-y-2">
              <div class="flex items-center justify-between gap-2 px-1">
                <h2 class="text-label-large text-primary">
                  {{ t('domainUi.explorePluginsSectionTitle') }}
                  <span v-if="enabledOnlineSources.length > 0" class="tabular-nums opacity-75">
                    ({{ enabledOnlineSources.length }})
                  </span>
                </h2>
                <button
                  type="button"
                  class="text-label-medium inline-flex cursor-pointer items-center gap-1 text-on-surface-variant transition-colors hover:text-primary"
                  @click="goManageSources"
                >
                  <LuSettings2 class="h-3.5 w-3.5" aria-hidden="true" />
                  <span>{{ t('domainUi.manageSourcesEntry') }}</span>
                </button>
              </div>

              <div
                v-if="enabledOnlineSources.length > 0"
                class="divide-y divide-outline-variant/25 overflow-hidden rounded-corner-xl bg-surface-container-low"
              >
                <!-- Individual Plugins -->
                <button
                  v-for="src in enabledOnlineSources"
                  :key="`plugin-${src.id}`"
                  type="button"
                  class="md-state flex min-h-13 w-full cursor-pointer items-center gap-3 px-4 py-2.5 text-left transition-colors hover:bg-surface-container"
                  @click="enterOnlinePlugin(src.id)"
                >
                  <span class="flex h-9 w-9 shrink-0 items-center justify-center rounded-corner-full bg-surface-container-high text-primary">
                    <LuSparkles class="h-4.5 w-4.5" aria-hidden="true" />
                  </span>
                  <span class="min-w-0 flex-1">
                    <span class="text-body-large block truncate text-on-surface">
                      {{ src.name }}
                    </span>
                    <span
                      v-if="parseSourceGroups(src.group_name).length > 0"
                      class="mt-0.5 flex flex-wrap items-center gap-1"
                    >
                      <span
                        v-for="grp in parseSourceGroups(src.group_name)"
                        :key="grp"
                        class="text-label-small rounded-corner-xs bg-surface-container-highest px-1.5 py-0.25 text-on-surface-variant"
                      >
                        {{ grp }}
                      </span>
                    </span>
                  </span>
                  <LuChevronRight class="h-4 w-4 shrink-0 text-on-surface-variant" aria-hidden="true" />
                </button>

                <!-- Aggregate Multi-Plugin Search Entry -->
                <button
                  v-if="enabledOnlineSources.length > 1"
                  type="button"
                  class="md-state flex min-h-13 w-full cursor-pointer items-center gap-3 px-4 py-2.5 text-left transition-colors hover:bg-surface-container"
                  @click="enterOnlinePlugin(null)"
                >
                  <span class="flex h-9 w-9 shrink-0 items-center justify-center rounded-corner-full bg-secondary-container/70 text-on-secondary-container">
                    <LuGlobe class="h-4.5 w-4.5" aria-hidden="true" />
                  </span>
                  <span class="min-w-0 flex-1">
                    <span class="text-body-large block truncate text-on-surface">
                      {{ t('onlineSearch.allSources', { count: enabledOnlineSources.length }) }}
                    </span>
                    <span class="text-body-small block truncate text-on-surface-variant">
                      {{ t('domainUi.exploreAggregateSearchHint') }}
                    </span>
                  </span>
                  <LuChevronRight class="h-4 w-4 shrink-0 text-on-surface-variant" aria-hidden="true" />
                </button>
              </div>

              <MdEmptyState
                v-else
                compact
                :icon="LuGlobe"
                :title="t('domainUi.exploreNoPluginsTitle')"
                :description="t('domainUi.exploreNoPluginsHint')"
              >
                <template #action>
                  <div class="flex flex-wrap items-center justify-center gap-2">
                    <MdButton
                      v-if="hasStoreSupport"
                      variant="filled"
                      :icon="LuStore"
                      @click="selectHubTab('store')"
                    >
                      {{ t('domainUi.exploreGoStoreBtn') }}
                    </MdButton>
                    <MdButton
                      variant="tonal"
                      :icon="LuSettings2"
                      @click="goManageSources"
                    >
                      {{ t('domainUi.manageSourcesEntry') }}
                    </MdButton>
                  </div>
                </template>
              </MdEmptyState>
            </section>
          </template>
        </div>

        <!-- TAB 2: PLUGIN STORE (Inline Full Page, No Modal) -->
        <OnlineSourceStorePanel
          v-else-if="hasStoreSupport"
          ref="storePanelRef"
          :domain-label="domainLabel"
          :adapter="activeOnlineAdapter"
          :active="activeHubTab === 'store'"
          @installed="loadSourcesForDomain(domain)"
        />
      </template>

      <!-- =============================================================== -->
      <!-- MODE B: DEDICATED PLUGIN / REMOTE / POOL EXPLORE DISPLAY PAGE   -->
      <!-- =============================================================== -->
      <template v-else>
        <!-- Dedicated Subpage Header Bar with Back to Hub + Search -->
        <div class="flex flex-col gap-2.5">
          <div class="flex items-center justify-between gap-2.5">
            <div class="flex min-w-0 flex-1 items-center gap-1.5">
              <MdIconButton
                size="sm"
                variant="standard"
                :icon="LuArrowLeft"
                :aria-label="t('common.back')"
                :tooltip="t('common.back')"
                @click="backToHub"
              />
              <component
                :is="activeSourceIcon"
                class="h-4.5 w-4.5 shrink-0 text-primary"
                aria-hidden="true"
              />
              <h2 class="text-title-medium min-w-0 truncate text-on-surface">
                {{ activeSourceLabel }}
              </h2>
            </div>

            <!-- Desktop (>=600px) Inline Search Capsule -->
            <form
              v-if="supportsTopSearch"
              class="hidden sm:block sm:w-64 md:w-72 lg:w-80"
              @submit.prevent="handleSearchSubmit"
            >
              <MdTextField
                :model-value="searchInput"
                type="search"
                size="sm"
                clearable
                :placeholder="searchPlaceholder"
                @update:model-value="searchInput = $event"
                @clear="handleSearchClear"
              />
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
              <MdTextField
                ref="searchFieldRef"
                :model-value="searchInput"
                type="search"
                size="sm"
                clearable
                :placeholder="searchPlaceholder"
                @update:model-value="searchInput = $event"
                @clear="handleSearchClear"
              />
            </div>
            <MdIconButton
              v-if="!searchInput.trim()"
              class="shrink-0"
              size="sm"
              :icon="LuX"
              :aria-label="t('common.close')"
              @click="closeSearch"
            />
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
            :selected-source-id="selectedRemoteSourceId ?? ''"
            :active="true"
            hide-source-selector
            @update:selected-source-id="enterRemoteSource"
            @add-source="goManageRemote"
          />
          <RemoteSubsonicSection
            v-else-if="domain === 'music'"
            ref="remoteSubsonicRef"
            :keyword="committedQuery"
            :selected-source-id="selectedRemoteSourceId"
            hide-source-selector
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
            hide-source-selector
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
    </div>
  </div>
</template>
