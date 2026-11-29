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
  LuCheck,
  LuChevronDown,
  LuCloud,
  LuDatabase,
  LuGlobe,
  LuLibrary,
  LuRefreshCw,
  LuSearch,
  LuSettings2,
  LuSparkles,
  LuX,
} from 'vue-icons-plus/lu'
import { api as coreApi } from '@/api/client'
import { DomainPoolSection } from '@/components/domain'
import type { OnlineSourceSummaryDto } from '@/components/online-sources/types'
import {
  MdIconButton,
  MdMenu,
  MdMenuItem,
  MdTextField,
} from '@/components/ui'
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
const activeScope = ref<ExploreScope>('online')
const selectedPoolLibraryId = ref<string | null>(null)
const selectedOnlineSourceId = ref<string | null>(null)
const selectedRemoteSourceId = ref<string | null>(null)

const searchInput = ref(readQueryStr('q'))
const committedQuery = ref(readQueryStr('q'))
const searchOpen = ref(false)
const manualRefreshing = ref(false)
const searchFieldRef = ref<InstanceType<typeof MdTextField> | null>(null)

const poolRef = ref<{ refresh?: () => Promise<unknown> } | null>(null)
const onlineBookRef = ref<{
  submitSearch: (kw?: string) => Promise<void>
  clearSearch: () => void
  refreshSources: () => Promise<void>
} | null>(null)
const onlineComicRef = ref<{
  submitSearch: (kw?: string) => Promise<void>
  clearSearch: () => void
  refresh: () => Promise<void>
} | null>(null)
const onlineMusicRef = ref<{
  submitSearch: (kw?: string) => Promise<void>
  clearSearch: () => void
  retryInit: () => Promise<void>
} | null>(null)
const onlineVideoRef = ref<{
  submitKeyword: (kw: string) => void
  clearKeyword: () => void
  refresh: () => Promise<void>
} | null>(null)
const remoteSubsonicRef = ref<{ reload: () => void } | null>(null)
const remoteJellyfinRef = ref<{ reload: () => void } | null>(null)

let metaSeq = 0
let syncingRoute = false

const enabledOnlineSources = computed<OnlineSourceSummaryDto[]>(() =>
  onlineSources.value.filter((s) => s.enabled),
)

const remoteProtocolSources = computed<Array<{ id: string; name: string }>>(() => {
  if (!appClientStore.isStandaloneApp) return []
  if (domain.value === 'book' || domain.value === 'comic') {
    return appClientStore.opdsSources.map((s) => ({
      id: s.id,
      name: s.name || t('remote.unnamed'),
    }))
  }
  if (domain.value === 'music') {
    return appClientStore.subsonicSources.map((s) => ({
      id: s.id,
      name: s.name || s.url || t('remote.unnamed'),
    }))
  }
  if (domain.value === 'video') {
    return appClientStore.jellyfinSources.map((s) => ({
      id: s.id,
      name: s.name || s.url || t('remote.unnamed'),
    }))
  }
  return []
})

const supportsTopSearch = computed(
  () => !(activeScope.value === 'remote' && (domain.value === 'book' || domain.value === 'comic')),
)

const isSearchExpanded = computed(
  () => searchOpen.value || searchInput.value.trim().length > 0,
)

const searchPlaceholder = computed(() => {
  const domainName = t(`app.domains.${domain.value}`)
  if (activeScope.value === 'pool') {
    return t('pool.searchPlaceholder', { domain: domainName })
  }
  if (activeScope.value === 'remote') {
    return domain.value === 'video'
      ? t('remote.jellyfinSearchPlaceholder')
      : t('remote.subsonicSearchPlaceholder')
  }
  return t('onlineSearch.placeholder', { domain: domainName })
})

const activeTriggerIcon = computed(() => {
  if (activeScope.value === 'pool') return LuDatabase
  if (activeScope.value === 'remote') return LuCloud
  return LuGlobe
})

const activeTriggerLabel = computed(() => {
  if (activeScope.value === 'pool') {
    if (selectedPoolLibraryId.value) {
      const lib = poolLibraries.value.find((l) => l.id === selectedPoolLibraryId.value)
      if (lib) return `${lib.name} (${lib.item_count})`
    }
    return t('domainUi.exploreAllPools')
  }
  if (activeScope.value === 'remote') {
    const hit = remoteProtocolSources.value.find((s) => s.id === selectedRemoteSourceId.value)
    return hit?.name || t('domainUi.exploreRemoteGroup')
  }
  if (selectedOnlineSourceId.value) {
    const src = enabledOnlineSources.value.find((s) => s.id === selectedOnlineSourceId.value)
    if (src) return src.name
  }
  return t('onlineSearch.allSources', { count: enabledOnlineSources.value.length })
})

function syncUrlState(): void {
  const query: LocationQueryRaw = {}
  query.scope = activeScope.value
  if (activeScope.value === 'pool' && selectedPoolLibraryId.value) {
    query.library = selectedPoolLibraryId.value
  } else if (activeScope.value === 'online' && selectedOnlineSourceId.value) {
    query.source = selectedOnlineSourceId.value
  } else if (activeScope.value === 'remote' && selectedRemoteSourceId.value) {
    query.source = selectedRemoteSourceId.value
  }
  const kw = committedQuery.value.trim()
  if (kw) {
    query.q = kw
  }
  syncingRoute = true
  void router
    .replace({ path: `/${domain.value}/explore`, query })
    .finally(() => {
      syncingRoute = false
    })
}

function applyRouteQuery(hasLoadedSources: boolean): void {
  const rawScope = readQueryStr('scope')
  const rawSource = readQueryStr('source') || readQueryStr('source_id') || readQueryStr('sourceId')
  const rawLib = readQueryStr('library')
  const rawQ = readQueryStr('q')

  searchInput.value = rawQ
  committedQuery.value = rawQ

  if (rawScope === 'pool') {
    activeScope.value = 'pool'
    selectedPoolLibraryId.value = rawLib || null
    return
  }

  if (rawScope === 'remote' && remoteProtocolSources.value.length > 0) {
    activeScope.value = 'remote'
    selectedRemoteSourceId.value =
      rawSource && remoteProtocolSources.value.some((s) => s.id === rawSource)
        ? rawSource
        : (remoteProtocolSources.value[0]?.id ?? null)
    return
  }

  if (rawScope === 'online') {
    activeScope.value = 'online'
    if (!hasLoadedSources) {
      selectedOnlineSourceId.value = rawSource || null
      return
    }
    if (rawSource && enabledOnlineSources.value.some((s) => s.id === rawSource)) {
      selectedOnlineSourceId.value = rawSource
    } else if (rawQ) {
      selectedOnlineSourceId.value = null
    } else {
      selectedOnlineSourceId.value = enabledOnlineSources.value[0]?.id ?? null
    }
    return
  }

  if (!hasLoadedSources) return

  // Smart default when entering /:domain/explore without explicit ?scope=
  if (enabledOnlineSources.value.length > 0) {
    activeScope.value = 'online'
    if (rawSource && enabledOnlineSources.value.some((s) => s.id === rawSource)) {
      selectedOnlineSourceId.value = rawSource
    } else if (rawQ) {
      selectedOnlineSourceId.value = null
    } else {
      selectedOnlineSourceId.value = enabledOnlineSources.value[0]?.id ?? null
    }
    return
  }

  if (poolLibraries.value.length > 0) {
    activeScope.value = 'pool'
    selectedPoolLibraryId.value = null
    return
  }

  if (remoteProtocolSources.value.length > 0) {
    activeScope.value = 'remote'
    selectedRemoteSourceId.value = remoteProtocolSources.value[0]?.id ?? null
    return
  }

  activeScope.value = 'online'
  selectedOnlineSourceId.value = null
}

const sourcesLoaded = ref(false)

async function loadSourcesForDomain(targetDomain: MediaKind): Promise<void> {
  const seq = ++metaSeq
  sourcesLoaded.value = false
  const plugin = getDomainPlugin(targetDomain)

  const [libsRes, onlineRes] = await Promise.allSettled([
    coreApi.listLibraries(targetDomain),
    plugin.onlineSources.getAdapter().listSources(),
  ])
  if (seq !== metaSeq) return

  poolLibraries.value = libsRes.status === 'fulfilled' ? libsRes.value : []
  onlineSources.value = onlineRes.status === 'fulfilled' ? onlineRes.value : []
  sourcesLoaded.value = true

  applyRouteQuery(true)
}

function selectPoolSource(libraryId: string | null): void {
  activeScope.value = 'pool'
  selectedPoolLibraryId.value = libraryId
  syncUrlState()
}

function selectOnlineSource(sourceId: string | null): void {
  activeScope.value = 'online'
  selectedOnlineSourceId.value = sourceId
  syncUrlState()
}

function selectRemoteSource(sourceId: string): void {
  activeScope.value = 'remote'
  selectedRemoteSourceId.value = sourceId
  syncUrlState()
}

function goManageSources(): void {
  const section = activeScope.value === 'remote' ? 'remote' : 'sources'
  void router.push(`/${domain.value}/settings/${section}`)
}

function toggleSearch(): void {
  if (isSearchExpanded.value && !searchInput.value.trim()) {
    searchOpen.value = false
  } else {
    searchOpen.value = true
    void nextTick(() => {
      searchFieldRef.value?.focus()
    })
  }
}

function closeSearch(): void {
  searchOpen.value = false
}

function handleSearchSubmit(): void {
  const trimmed = searchInput.value.trim()
  committedQuery.value = trimmed
  syncUrlState()

  if (activeScope.value === 'online') {
    if (domain.value === 'book') void onlineBookRef.value?.submitSearch(trimmed)
    else if (domain.value === 'comic') void onlineComicRef.value?.submitSearch(trimmed)
    else if (domain.value === 'music') void onlineMusicRef.value?.submitSearch(trimmed)
    else if (domain.value === 'video') onlineVideoRef.value?.submitKeyword(trimmed)
  } else if (activeScope.value === 'remote' && domain.value === 'music') {
    remoteSubsonicRef.value?.reload()
  } else if (activeScope.value === 'remote' && domain.value === 'video') {
    remoteJellyfinRef.value?.reload()
  }
}

function handleSearchClear(): void {
  searchOpen.value = false
  searchInput.value = ''
  committedQuery.value = ''
  syncUrlState()

  if (activeScope.value === 'online') {
    if (domain.value === 'book') onlineBookRef.value?.clearSearch()
    else if (domain.value === 'comic') onlineComicRef.value?.clearSearch()
    else if (domain.value === 'music') onlineMusicRef.value?.clearSearch()
    else if (domain.value === 'video') onlineVideoRef.value?.clearKeyword()
  }
}

function handleOnlineKeywordSync(kw: string): void {
  searchInput.value = kw
  committedQuery.value = kw.trim()
  syncUrlState()
}

function handleOnlineSourceSync(sourceId: string | null): void {
  selectedOnlineSourceId.value = sourceId
  syncUrlState()
}

async function handleRefresh(): Promise<void> {
  if (manualRefreshing.value) return
  manualRefreshing.value = true
  try {
    await loadSourcesForDomain(domain.value)
    if (activeScope.value === 'pool') {
      await poolRef.value?.refresh?.()
    } else if (activeScope.value === 'online') {
      if (domain.value === 'book') await onlineBookRef.value?.refreshSources()
      else if (domain.value === 'comic') await onlineComicRef.value?.refresh()
      else if (domain.value === 'music') await onlineMusicRef.value?.retryInit()
      else if (domain.value === 'video') await onlineVideoRef.value?.refresh()
    } else if (activeScope.value === 'remote' && domain.value === 'music') {
      remoteSubsonicRef.value?.reload()
    } else if (activeScope.value === 'remote' && domain.value === 'video') {
      remoteJellyfinRef.value?.reload()
    }
  } finally {
    manualRefreshing.value = false
  }
}

watch(
  domain,
  (nextDomain) => {
    sourcesLoaded.value = false
    poolLibraries.value = []
    onlineSources.value = []
    selectedOnlineSourceId.value = null
    searchOpen.value = false
    applyRouteQuery(false)
    void loadSourcesForDomain(nextDomain)
  },
  { immediate: true },
)

watch(
  () => route.query,
  () => {
    if (syncingRoute) return
    applyRouteQuery(sourcesLoaded.value)
  },
)

onMounted(() => {
  applyRouteQuery(false)
})
</script>

<template>
  <div class="px-4 pt-1 pb-6 sm:px-6 sm:pt-2.5 sm:pb-8 lg:px-8">
    <div class="mx-auto w-full max-w-7xl space-y-3 sm:space-y-3.5">
      <!-- TopAppBar Actions (Search toggle on <600px + Refresh) -->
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

      <!-- Unified Source Selector Bar + Inline Desktop Search -->
      <div class="flex flex-col gap-2.5">
        <div class="flex items-center justify-between gap-2.5">
          <MdMenu
            placement="bottom-start"
            :min-width="240"
            :max-width="320"
            :aria-label="t('domainUi.scopeAriaLabel')"
          >
            <template #trigger="{ open, toggle, triggerAttrs }">
              <button
                type="button"
                v-bind="triggerAttrs"
                data-explore-source-trigger
                class="md-state md-touch-target text-label-large inline-flex h-9 max-w-[min(100%,18rem)] cursor-pointer items-center gap-2 rounded-corner-md bg-surface-container-high px-3.5 font-medium text-on-surface transition-colors duration-150 ease-standard hover:bg-surface-container-highest"
                @click="toggle"
              >
                <component
                  :is="activeTriggerIcon"
                  class="h-4 w-4 shrink-0 text-primary"
                  aria-hidden="true"
                />
                <span class="truncate">{{ activeTriggerLabel }}</span>
                <LuChevronDown
                  class="h-4 w-4 shrink-0 text-on-surface-variant transition-transform duration-150"
                  :class="open ? 'rotate-180' : ''"
                  aria-hidden="true"
                />
              </button>
            </template>

            <!-- Group 1: Server Shared Pool Libraries -->
            <div class="px-3 pt-1.5 pb-1">
              <span class="text-label-small font-semibold text-on-surface-variant">
                {{ t('domainUi.explorePoolGroup') }}
              </span>
            </div>
            <MdMenuItem
              :icon="LuDatabase"
              :label="t('domainUi.exploreAllPools')"
              :selected="activeScope === 'pool' && selectedPoolLibraryId === null"
              @select="selectPoolSource(null)"
            >
              <template
                v-if="activeScope === 'pool' && selectedPoolLibraryId === null"
                #trailing
              >
                <LuCheck class="h-4 w-4 text-primary" aria-hidden="true" />
              </template>
            </MdMenuItem>
            <template v-if="poolLibraries.length > 1">
              <MdMenuItem
                v-for="lib in poolLibraries"
                :key="`pool-${lib.id}`"
                :icon="LuLibrary"
                :label="lib.name"
                :trailing-text="String(lib.item_count)"
                :selected="activeScope === 'pool' && selectedPoolLibraryId === lib.id"
                @select="selectPoolSource(lib.id)"
              />
            </template>

            <!-- Group 2: Enabled Online Plugin Sources -->
            <hr class="mx-2 my-1 border-outline-variant/35" />
            <div class="px-3 pt-1 pb-1">
              <span class="text-label-small font-semibold text-on-surface-variant">
                {{ t('domainUi.exploreOnlineGroup') }}
              </span>
            </div>
            <MdMenuItem
              :icon="LuGlobe"
              :label="t('onlineSearch.allSources', { count: enabledOnlineSources.length })"
              :selected="activeScope === 'online' && selectedOnlineSourceId === null"
              @select="selectOnlineSource(null)"
            >
              <template
                v-if="activeScope === 'online' && selectedOnlineSourceId === null"
                #trailing
              >
                <LuCheck class="h-4 w-4 text-primary" aria-hidden="true" />
              </template>
            </MdMenuItem>
            <MdMenuItem
              v-for="src in enabledOnlineSources"
              :key="`online-${src.id}`"
              :icon="LuSparkles"
              :label="src.name"
              :selected="activeScope === 'online' && selectedOnlineSourceId === src.id"
              @select="selectOnlineSource(src.id)"
            >
              <template
                v-if="activeScope === 'online' && selectedOnlineSourceId === src.id"
                #trailing
              >
                <LuCheck class="h-4 w-4 text-primary" aria-hidden="true" />
              </template>
            </MdMenuItem>

            <!-- Group 3: Standalone Remote Protocol Servers (OPDS / OpenSubsonic) -->
            <template v-if="remoteProtocolSources.length > 0">
              <hr class="mx-2 my-1 border-outline-variant/35" />
              <div class="px-3 pt-1 pb-1">
                <span class="text-label-small font-semibold text-on-surface-variant">
                  {{ t('domainUi.exploreRemoteGroup') }}
                </span>
              </div>
              <MdMenuItem
                v-for="srv in remoteProtocolSources"
                :key="`remote-${srv.id}`"
                :icon="LuCloud"
                :label="srv.name"
                :selected="activeScope === 'remote' && selectedRemoteSourceId === srv.id"
                @select="selectRemoteSource(srv.id)"
              >
                <template
                  v-if="activeScope === 'remote' && selectedRemoteSourceId === srv.id"
                  #trailing
                >
                  <LuCheck class="h-4 w-4 text-primary" aria-hidden="true" />
                </template>
              </MdMenuItem>
            </template>

            <hr class="mx-2 my-1 border-outline-variant/35" />
            <MdMenuItem
              :icon="LuSettings2"
              :label="t('domainUi.manageSourcesEntry')"
              @select="goManageSources"
            />
          </MdMenu>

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
        @update:library-id="selectPoolSource($event)"
      />

      <!-- 2. Remote Protocol Content (OPDS / OpenSubsonic) -->
      <template v-else-if="activeScope === 'remote'">
        <RemoteOpdsBrowser
          v-if="domain === 'book' || domain === 'comic'"
          :selected-source-id="selectedRemoteSourceId ?? ''"
          :active="true"
          hide-source-selector
          @update:selected-source-id="selectRemoteSource"
          @add-source="goManageSources"
        />
        <RemoteSubsonicSection
          v-else-if="domain === 'music'"
          ref="remoteSubsonicRef"
          :keyword="committedQuery"
          :selected-source-id="selectedRemoteSourceId"
          hide-source-selector
          @update:source-id="
            (id) => {
              if (id) selectRemoteSource(id)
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
              if (id) selectRemoteSource(id)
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
    </div>
  </div>
</template>
