<script setup lang="ts">
import {
  computed,
  defineAsyncComponent,
  inject,
  nextTick,
  onBeforeUnmount,
  onMounted,
  ref,
  watch,
  type Component,
} from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter, type LocationQueryRaw } from 'vue-router'
import {
  LuArrowDown,
  LuArrowDownToLine,
  LuArrowLeft,
  LuArrowUp,
  LuArrowUpDown,
  LuArrowUpToLine,
  LuCheck,
  LuChevronRight,
  LuCloud,
  LuCode2,
  LuDatabase,
  LuDownload,
  LuFileUp,
  LuFlaskConical,
  LuGlobe,
  LuGripVertical,
  LuKeyRound,
  LuLibrary,
  LuLink,
  LuMoreVertical,
  LuPencil,
  LuPlus,
  LuPower,
  LuRefreshCw,
  LuSearch,
  LuSlidersHorizontal,
  LuSparkles,
  LuStore,
  LuTrash2,
  LuX,
} from 'vue-icons-plus/lu'
import type { RemoteSourceSummaryDto } from '@/api/appHost'
import { api as coreApi } from '@/api/client'
import { DomainPoolSection } from '@/components/domain'
import OnlineSourceLoginModal from '@/components/online-sources/OnlineSourceLoginModal.vue'
import OnlineSourceStorePanel from '@/components/online-sources/OnlineSourceStorePanel.vue'
import { parseSourceGroups } from '@/components/online-sources/sourceGroups'
import {
  extractApiError,
  hasSourceAuthOrSettings,
  isSafeHttpUrl,
  type OnlineSourceSummaryDto,
} from '@/components/online-sources/types'
import {
  ActionBottomSheet,
  MdButton,
  MdEmptyState,
  MdIconButton,
  MdMenu,
  MdMenuItem,
  MdSkeleton,
  MdTextField,
  PullRefreshIndicator,
  type ActionSheetItem,
} from '@/components/ui'
import { clearOnlineBrowseSnapshot } from '@/composables/useBrowseSessionCache'
import { useDelayedLoading } from '@/composables/useDelayedLoading'
import { useLongPress } from '@/composables/useLongPress'
import { usePullToRefresh } from '@/composables/usePullToRefresh'
import { useSortableList } from '@/composables/useSortableList'
import { WORKSPACE_TOP_BAR_ACTIONS_ID, WORKSPACE_TOP_BAR_HOST_KEY } from '@/layouts/topBarHost'
import { getDomainPlugin, isMediaKind, type SourceScope } from '@/sources'
import { useAppClientStore } from '@/stores/appServers'
import { useDialogStore } from '@/stores/dialog'
import { useDomainStore } from '@/stores/domain'
import { useSnackbarStore } from '@/stores/snackbar'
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

const asyncEditSheetCache = new Map<MediaKind, Component>()
const asyncDebugSheetCache = new Map<MediaKind, Component>()

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const domainStore = useDomainStore()
const appClientStore = useAppClientStore()
const dialogStore = useDialogStore()
const snackbar = useSnackbarStore()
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

const activeEditSheet = computed<Component>(() => {
  const kind = domain.value
  let cached = asyncEditSheetCache.get(kind)
  if (!cached) {
    cached = defineAsyncComponent(getDomainPlugin(kind).onlineSources.loadEditSheet)
    asyncEditSheetCache.set(kind, cached)
  }
  return cached
})

const activeDebugSheet = computed<Component>(() => {
  const kind = domain.value
  let cached = asyncDebugSheetCache.get(kind)
  if (!cached) {
    cached = defineAsyncComponent(getDomainPlugin(kind).onlineSources.loadDebugSheet)
    asyncDebugSheetCache.set(kind, cached)
  }
  return cached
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

// Plugin settings & management state (lives directly inside Explore -> Plugins)
const fileInputRef = ref<HTMLInputElement | null>(null)
const showImportBox = ref(false)
const importMode = ref<'paste' | 'url'>('paste')
const importScriptText = ref('')
const subscriptionUrl = ref('')
const importing = ref(false)
const importError = ref('')
const busySourceId = ref<string | null>(null)
const reorderMode = ref(false)
const pluginListRef = ref<HTMLElement | null>(null)
let reorderSeq = 0

const remoteReorderMode = ref(false)
const remoteListRef = ref<HTMLElement | null>(null)
const remoteActionSheetSource = ref<RemoteSourceSummaryDto | null>(null)

const loginModalSource = ref<OnlineSourceSummaryDto | null>(null)
const editSheetSource = ref<OnlineSourceSummaryDto | null>(null)
const debugSheetSource = ref<OnlineSourceSummaryDto | null>(null)
const actionSheetSource = ref<OnlineSourceSummaryDto | null>(null)

const poolRef = ref<{ refresh?: () => Promise<void> } | null>(null)
const onlineBookRef = ref<{ refresh?: () => Promise<void> } | null>(null)
const onlineComicRef = ref<{ refresh?: () => Promise<void> } | null>(null)
const onlineMusicRef = ref<{ refresh?: () => Promise<void> } | null>(null)
const onlineVideoRef = ref<{ refresh?: () => Promise<void> } | null>(null)
const remoteOpdsRef = ref<{ refresh?: () => Promise<void> } | null>(null)
const remoteSubsonicRef = ref<{ refresh?: () => Promise<void> } | null>(null)
const remoteJellyfinRef = ref<{ refresh?: () => Promise<void> } | null>(null)

let metaSeq = 0
let syncingRoute = false

const enabledOnlineSources = computed(() => onlineSources.value.filter((s) => s.enabled))
const orderedOnlineSources = computed(() => onlineSources.value)
const canDragReorder = computed(
  () => orderedOnlineSources.value.length > 1 && busySourceId.value === null,
)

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

const canDragRemoteReorder = computed(() => remoteProtocolSources.value.length > 1)

const hasRemoteOrPoolSources = computed(
  () => remoteProtocolSources.value.length > 0 || poolLibraries.value.length > 0,
)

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

const pluginLongPress = useLongPress<OnlineSourceSummaryDto>(
  (src) => {
    actionSheetSource.value = src
  },
  {
    disabled: () => busySourceId.value !== null || reorderMode.value,
  },
)

const remoteLongPress = useLongPress<RemoteSourceSummaryDto>(
  (srv) => {
    remoteActionSheetSource.value = srv
  },
  {
    disabled: () => remoteReorderMode.value,
  },
)

const remoteActionSheetItems = computed<ActionSheetItem[]>(() => {
  const srv = remoteActionSheetSource.value
  if (!srv) return []
  const idx = remoteProtocolSources.value.findIndex((item) => item.id === srv.id)
  const total = remoteProtocolSources.value.length
  const canMoveUp = idx > 0
  const canMoveDown = idx >= 0 && idx < total - 1
  const items: ActionSheetItem[] = []
  if (total > 1) {
    if (canMoveUp) {
      items.push({
        id: 'remote-move-up',
        label: t('onlineSources.menu.moveUp'),
        icon: LuArrowUp,
        onSelect: () => void handleMoveRemoteSource(srv, -1),
      })
    }
    if (canMoveDown) {
      items.push({
        id: 'remote-move-down',
        label: t('onlineSources.menu.moveDown'),
        icon: LuArrowDown,
        onSelect: () => void handleMoveRemoteSource(srv, 1),
      })
    }
    if (canMoveUp) {
      items.push({
        id: 'remote-pin-top',
        label: t('onlineSources.menu.pinTop'),
        icon: LuArrowUpToLine,
        onSelect: () => void handlePinRemoteSource(srv, 'top'),
      })
    }
    if (canMoveDown) {
      items.push({
        id: 'remote-pin-bottom',
        label: t('onlineSources.menu.pinBottom'),
        icon: LuArrowDownToLine,
        onSelect: () => void handlePinRemoteSource(srv, 'bottom'),
      })
    }
  }
  items.push({
    id: 'remote-manage',
    label: t('common.manage'),
    icon: LuSlidersHorizontal,
    dividerBefore: items.length > 0,
    onSelect: () => goManageRemote(),
  })
  return items
})

const actionSheetItems = computed<ActionSheetItem[]>(() => {
  const src = actionSheetSource.value
  if (!src) return []
  const srcIndex = orderedOnlineSources.value.findIndex((item) => item.id === src.id)
  const totalSources = orderedOnlineSources.value.length
  const canMoveUp = srcIndex > 0
  const canMoveDown = srcIndex >= 0 && srcIndex < totalSources - 1
  const items: ActionSheetItem[] = []
  if (hasSourceAuthOrSettings(src)) {
    items.push({
      id: 'login',
      label: t('onlineSources.menu.login'),
      icon: LuKeyRound,
      onSelect: () => {
        loginModalSource.value = src
      },
    })
  }
  items.push(
    {
      id: 'toggle-enabled',
      label: src.enabled
        ? t('onlineSources.toolbar.disableBtn')
        : t('onlineSources.toolbar.enableBtn'),
      icon: LuPower,
      onSelect: () => void handleToggleSourceEnabled(src, !src.enabled),
    },
    {
      id: 'edit',
      label: t('onlineSources.menu.edit'),
      icon: LuPencil,
      onSelect: () => {
        editSheetSource.value = src
      },
    },
    {
      id: 'debug',
      label: t('onlineSources.menu.debug'),
      icon: LuFlaskConical,
      onSelect: () => {
        debugSheetSource.value = src
      },
    },
  )
  if (totalSources > 1) {
    let addedDivider = false
    if (canMoveUp) {
      items.push({
        id: 'move-up',
        label: t('onlineSources.menu.moveUp'),
        icon: LuArrowUp,
        dividerBefore: !addedDivider,
        onSelect: () => void handleMoveSource(src, -1),
      })
      addedDivider = true
    }
    if (canMoveDown) {
      items.push({
        id: 'move-down',
        label: t('onlineSources.menu.moveDown'),
        icon: LuArrowDown,
        dividerBefore: !addedDivider,
        onSelect: () => void handleMoveSource(src, 1),
      })
      addedDivider = true
    }
    if (canMoveUp) {
      items.push({
        id: 'pin-top',
        label: t('onlineSources.menu.pinTop'),
        icon: LuArrowUpToLine,
        dividerBefore: !addedDivider,
        onSelect: () => void handlePinSource(src, 'top'),
      })
      addedDivider = true
    }
    if (canMoveDown) {
      items.push({
        id: 'pin-bottom',
        label: t('onlineSources.menu.pinBottom'),
        icon: LuArrowDownToLine,
        dividerBefore: !addedDivider,
        onSelect: () => void handlePinSource(src, 'bottom'),
      })
    }
  }
  items.push(
    {
      id: 'export',
      label: t('onlineSources.menu.exportJs'),
      icon: LuDownload,
      href: activeOnlineAdapter.value.exportSourceUrl(src.id),
      download: `${src.name}.js`,
    },
    {
      id: 'delete',
      label: t('onlineSources.menu.delete'),
      icon: LuTrash2,
      destructive: true,
      dividerBefore: true,
      onSelect: () => void handleDeleteSource(src),
    },
  )
  return items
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
  showImportBox.value = false
  exitReorderMode()
  pushExploreQuery(tab === 'store' ? { tab: 'store' } : {}, true)
}

function handlePluginRowClick(src: OnlineSourceSummaryDto, ev: MouseEvent): void {
  if (pluginLongPress.consumeSuppressedClick(ev)) return
  if (!src.enabled) {
    actionSheetSource.value = src
    return
  }
  enterOnlinePlugin(src.id)
}

function openPluginQuickSettings(src: OnlineSourceSummaryDto): void {
  if (hasSourceAuthOrSettings(src)) {
    loginModalSource.value = src
  } else {
    actionSheetSource.value = src
  }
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

function handleRemoteRowClick(srv: RemoteSourceSummaryDto, ev: MouseEvent): void {
  if (remoteLongPress.consumeSuppressedClick(ev)) return
  enterRemoteSource(srv.id)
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

function backToHub(): void {
  isDrilledIn.value = false
  activeHubTab.value = 'plugins'
  searchInput.value = ''
  committedQuery.value = ''
  searchOpen.value = false
  pushExploreQuery({}, false)
}

function goManageRemote(): void {
  void router.push(`/${domain.value}/settings/remote`)
}

// --- Plugin CRUD / Settings Handlers inside Explore -> Plugins ---
function triggerImportFile(): void {
  fileInputRef.value?.click()
}

function openImportBox(mode: 'paste' | 'url'): void {
  importMode.value = mode
  importError.value = ''
  showImportBox.value = true
}

async function handleImportFileChange(ev: Event): Promise<void> {
  const input = ev.target as HTMLInputElement
  const files = input.files ? Array.from(input.files) : []
  input.value = ''
  if (files.length === 0) return
  importing.value = true
  importError.value = ''
  try {
    let importedTotal = 0
    let updatedTotal = 0
    for (const file of files) {
      const content = await file.text()
      const rep = await activeOnlineAdapter.value.importSources(content)
      importedTotal += rep.imported_count
      updatedTotal += rep.updated_count
    }
    snackbar.show(
      t('onlineSources.manager.importSuccess', {
        imported: importedTotal,
        updated: updatedTotal,
      }),
    )
    await loadSourcesForDomain(domain.value)
  } catch (err) {
    const msg = extractApiError(err)
    importError.value = msg
    snackbar.show({ message: msg, tone: 'error' })
  } finally {
    importing.value = false
  }
}

async function handleImportSubmit(): Promise<void> {
  if (importing.value) return
  importError.value = ''
  if (importMode.value === 'url') {
    const url = subscriptionUrl.value.trim()
    if (!url || !isSafeHttpUrl(url)) {
      importError.value = t('onlineSources.market.invalidRepoUrl')
      return
    }
    importing.value = true
    const controller = new AbortController()
    const timeoutId = setTimeout(() => controller.abort(), 15_000)
    try {
      const res = await fetch(url, {
        method: 'GET',
        mode: 'cors',
        credentials: 'omit',
        referrerPolicy: 'no-referrer',
        headers: { Accept: 'text/javascript, text/plain, */*' },
        signal: controller.signal,
      })
      if (!res.ok) {
        throw new Error(`HTTP ${res.status} ${res.statusText}`.trim())
      }
      const MAX_SCRIPT_BYTES = 2 * 1024 * 1024
      const declaredLen = Number(res.headers.get('content-length') || '0')
      if (Number.isFinite(declaredLen) && declaredLen > MAX_SCRIPT_BYTES) {
        throw new Error(`Script exceeds maximum size limit (${Math.round(MAX_SCRIPT_BYTES / 1024 / 1024)} MB)`)
      }
      const text = await res.text()
      if (new Blob([text]).size > MAX_SCRIPT_BYTES) {
        throw new Error(`Script exceeds maximum size limit (${Math.round(MAX_SCRIPT_BYTES / 1024 / 1024)} MB)`)
      }
      const trimmed = text.trim()
      if (!trimmed) {
        throw new Error(t('onlineSources.edit.jsonEmptyError'))
      }
      const rep = await activeOnlineAdapter.value.importSources(trimmed)
      snackbar.show(
        t('onlineSources.manager.importSuccess', {
          imported: rep.imported_count,
          updated: rep.updated_count,
        }),
      )
      subscriptionUrl.value = ''
      showImportBox.value = false
      await loadSourcesForDomain(domain.value)
    } catch (err) {
      if (err instanceof TypeError) {
        importError.value = `${extractApiError(err)} (CORS or network blocked)`
      } else {
        importError.value = extractApiError(err)
      }
    } finally {
      clearTimeout(timeoutId)
      importing.value = false
    }
    return
  }

  const raw = importScriptText.value.trim()
  if (!raw) return
  importing.value = true
  try {
    const rep = await activeOnlineAdapter.value.importSources(raw)
    snackbar.show(
      t('onlineSources.manager.importSuccess', {
        imported: rep.imported_count,
        updated: rep.updated_count,
      }),
    )
    importScriptText.value = ''
    showImportBox.value = false
    await loadSourcesForDomain(domain.value)
  } catch (err) {
    importError.value = extractApiError(err)
  } finally {
    importing.value = false
  }
}

async function handleToggleSourceEnabled(
  src: OnlineSourceSummaryDto,
  enabled: boolean,
): Promise<void> {
  if (busySourceId.value) return
  busySourceId.value = src.id
  try {
    const updated = await activeOnlineAdapter.value.updateSource(src.id, { enabled })
    onlineSources.value = onlineSources.value.map((item) =>
      item.id === updated.id ? updated : item,
    )
    if (!enabled && isDrilledIn.value && selectedOnlineSourceId.value === src.id) {
      backToHub()
    }
  } catch (err) {
    snackbar.show({ message: extractApiError(err), tone: 'error' })
  } finally {
    busySourceId.value = null
  }
}

function toggleReorderMode(): void {
  if (reorderMode.value) {
    exitReorderMode()
  } else {
    showImportBox.value = false
    reorderMode.value = true
  }
}

function exitReorderMode(): void {
  sortable.cancelDrag()
  reorderMode.value = false
  remoteSortable.cancelDrag()
  remoteReorderMode.value = false
}

function toggleRemoteReorderMode(): void {
  if (remoteReorderMode.value) {
    remoteSortable.cancelDrag()
    remoteReorderMode.value = false
  } else {
    remoteReorderMode.value = true
  }
}

async function persistPluginOrder(
  nextList: OnlineSourceSummaryDto[],
  prevList: OnlineSourceSummaryDto[],
  animate = false,
): Promise<void> {
  if (
    nextList.length === prevList.length &&
    nextList.every((item, idx) => item.id === prevList[idx]?.id)
  ) {
    return
  }
  const seq = ++reorderSeq
  if (animate) {
    await sortable.animateMutation(() => {
      onlineSources.value = nextList
    })
  } else {
    onlineSources.value = nextList
  }
  try {
    const saved = await activeOnlineAdapter.value.reorderSources(nextList.map((s) => s.id))
    if (seq === reorderSeq && Array.isArray(saved) && saved.length > 0) {
      onlineSources.value = saved
    }
  } catch (err) {
    if (seq === reorderSeq) {
      onlineSources.value = prevList
    }
    snackbar.show({ message: extractApiError(err), tone: 'error' })
  }
}

async function handleMoveSource(
  src: OnlineSourceSummaryDto,
  delta: -1 | 1,
): Promise<void> {
  const prev = [...onlineSources.value]
  const idx = prev.findIndex((s) => s.id === src.id)
  const targetIdx = idx + delta
  if (idx < 0 || targetIdx < 0 || targetIdx >= prev.length) return
  const next = [...prev]
  const [moved] = next.splice(idx, 1)
  if (!moved) return
  next.splice(targetIdx, 0, moved)
  await persistPluginOrder(next, prev, true)
}

async function handlePinSource(
  src: OnlineSourceSummaryDto,
  position: 'top' | 'bottom',
): Promise<void> {
  const prev = [...onlineSources.value]
  const rest = prev.filter((s) => s.id !== src.id)
  const next = position === 'top' ? [src, ...rest] : [...rest, src]
  await persistPluginOrder(next, prev, true)
}

const sortable = useSortableList<OnlineSourceSummaryDto>({
  containerRef: pluginListRef,
  items: onlineSources,
  getId: (src) => src.id,
  enabled: canDragReorder,
  onCommit: (next, prev) => persistPluginOrder(next, prev),
})

const remoteSortable = useSortableList<RemoteSourceSummaryDto>({
  containerRef: remoteListRef,
  items: remoteProtocolSources,
  getId: (srv) => srv.id,
  enabled: canDragRemoteReorder,
  onCommit: (next) => {
    const proto = remoteProtocol.value
    if (proto) {
      appClientStore.reorderProtocolSources(
        proto,
        next.map((s) => s.id),
      )
    }
  },
})

async function handleMoveRemoteSource(
  srv: RemoteSourceSummaryDto,
  delta: -1 | 1,
): Promise<void> {
  const proto = remoteProtocol.value
  if (!proto) return
  const prev = [...remoteProtocolSources.value]
  const idx = prev.findIndex((s) => s.id === srv.id)
  const targetIdx = idx + delta
  if (idx < 0 || targetIdx < 0 || targetIdx >= prev.length) return
  const next = [...prev]
  const [moved] = next.splice(idx, 1)
  if (!moved) return
  next.splice(targetIdx, 0, moved)
  await remoteSortable.animateMutation(() => {
    appClientStore.reorderProtocolSources(
      proto,
      next.map((s) => s.id),
    )
  })
}

async function handlePinRemoteSource(
  srv: RemoteSourceSummaryDto,
  position: 'top' | 'bottom',
): Promise<void> {
  const proto = remoteProtocol.value
  if (!proto) return
  const prev = [...remoteProtocolSources.value]
  const rest = prev.filter((s) => s.id !== srv.id)
  const next = position === 'top' ? [srv, ...rest] : [...rest, srv]
  await remoteSortable.animateMutation(() => {
    appClientStore.reorderProtocolSources(
      proto,
      next.map((s) => s.id),
    )
  })
}

async function handleDeleteSource(src: OnlineSourceSummaryDto): Promise<void> {
  const confirmed = await dialogStore.confirm({
    title: t('onlineSources.menu.delete'),
    message: t('onlineSources.manager.deleteConfirm', { name: src.name }),
    confirmText: t('onlineSources.menu.delete'),
    danger: true,
  })
  if (!confirmed) return
  busySourceId.value = src.id
  try {
    await activeOnlineAdapter.value.deleteSource(src.id)
    onlineSources.value = onlineSources.value.filter((s) => s.id !== src.id)
    if (isDrilledIn.value && selectedOnlineSourceId.value === src.id) {
      backToHub()
    }
    snackbar.show(t('common.deleted'))
  } catch (err) {
    snackbar.show({ message: extractApiError(err), tone: 'error' })
  } finally {
    busySourceId.value = null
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

function handleSavedAndDebug(src: OnlineSourceSummaryDto): void {
  editSheetSource.value = null
  debugSheetSource.value = src
  void loadSourcesForDomain(domain.value)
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
        await remoteOpdsRef.value?.refresh?.()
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

const hubPtrEnabled = computed(
  () => !isDrilledIn.value && !reorderMode.value && !remoteReorderMode.value,
)
const hubPtr = usePullToRefresh(hubRootRef, manualRefreshing, handleRefresh, {
  enabled: hubPtrEnabled,
})

watch(
  domain,
  (nextDomain) => {
    exitReorderMode()
    poolLibraries.value = []
    onlineSources.value = []
    selectedOnlineSourceId.value = null
    selectedRemoteSourceId.value = null
    selectedPoolLibraryId.value = null
    searchOpen.value = false
    showImportBox.value = false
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

onBeforeUnmount(() => {
  sortable.cancelDrag()
  remoteSortable.cancelDrag()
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

      <!-- TopAppBar Actions (no spinning loading animation) -->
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
          :disabled="manualRefreshing"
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

        <!-- TAB 1: PLUGINS (Remote Sources on top when present; All Plugins first in plugins list) -->
        <div v-if="activeHubTab === 'plugins'" class="space-y-5">
          <!-- Loading Skeleton -->
          <div v-if="showHubSkeleton && onlineSources.length === 0 && !hasRemoteOrPoolSources" class="space-y-2.5">
            <MdSkeleton v-for="i in 4" :key="`hub-sk-${i}`" variant="rect" height="52px" />
          </div>

          <template v-else>
            <!-- Section 1: Remote Sources & Shared Pool Libraries -->
            <section v-if="hasRemoteOrPoolSources" class="space-y-2.5">
              <div class="flex items-center justify-between gap-2 px-1">
                <div class="min-w-0">
                  <h2 class="text-label-large text-primary">
                    {{ t('domainUi.exploreRemoteSectionTitle') }}
                    <span v-if="remoteProtocolSources.length > 0" class="tabular-nums opacity-75">
                      ({{ remoteProtocolSources.length }})
                    </span>
                  </h2>
                  <p v-if="remoteReorderMode" class="text-body-small mt-0.5 text-on-surface-variant">
                    {{ t('domainUi.exploreReorderHint') }}
                  </p>
                </div>

                <div class="flex shrink-0 items-center gap-1.5">
                  <MdButton
                    v-if="remoteReorderMode"
                    variant="filled"
                    size="sm"
                    :icon="LuCheck"
                    @click="toggleRemoteReorderMode"
                  >
                    {{ t('common.done') }}
                  </MdButton>

                  <template v-else>
                    <MdButton
                      v-if="remoteProtocolSources.length > 1"
                      variant="text"
                      size="sm"
                      :icon="LuArrowUpDown"
                      @click="toggleRemoteReorderMode"
                    >
                      {{ t('domainUi.exploreReorderBtn') }}
                    </MdButton>
                    <MdButton
                      v-if="appClientStore.isStandaloneApp && remoteProtocol"
                      variant="text"
                      size="sm"
                      @click="goManageRemote"
                    >
                      {{ t('common.manage') }}
                    </MdButton>
                  </template>
                </div>
              </div>

              <div class="overflow-visible rounded-corner-xl bg-surface-container-low">
                <!-- FIRST ITEM: All Remote Sources Aggregate Browse & Search -->
                <button
                  v-if="!remoteReorderMode && remoteProtocolSources.length > 0"
                  type="button"
                  class="md-state flex min-h-13 w-full cursor-pointer items-center gap-3 rounded-t-corner-xl border-b border-outline-variant/25 px-4 py-2.5 text-left transition-colors hover:bg-surface-container"
                  @click="enterRemoteSource(null)"
                >
                  <span class="flex h-9 w-9 shrink-0 items-center justify-center rounded-corner-full bg-primary-container/70 text-on-primary-container">
                    <LuCloud class="h-4.5 w-4.5" aria-hidden="true" />
                  </span>
                  <span class="min-w-0 flex-1">
                    <span class="text-body-large block truncate text-on-surface">
                      {{ t('domainUi.exploreAllRemoteSources', { count: remoteProtocolSources.length }) }}
                    </span>
                    <span class="text-body-small block truncate text-on-surface-variant">
                      {{ t('domainUi.exploreAggregateRemoteHint') }}
                    </span>
                  </span>
                  <LuChevronRight class="h-4 w-4 shrink-0 text-on-surface-variant" aria-hidden="true" />
                </button>

                <!-- Standalone App Remote Protocol Servers (GPU drag-and-drop + Reorder Mode) -->
                <div v-if="remoteProtocolSources.length > 0" ref="remoteListRef">
                  <div
                    v-for="(srv, idx) in remoteProtocolSources"
                    :key="`remote-${srv.id}`"
                    :data-sortable-id="srv.id"
                    class="group relative flex min-h-13 items-center gap-2 border-b px-4 py-2"
                    :class="[
                      idx === 0 && remoteReorderMode ? 'rounded-t-corner-xl' : '',
                      idx === remoteProtocolSources.length - 1 && poolLibraries.length === 0
                        ? 'rounded-b-corner-xl'
                        : '',
                      remoteSortable.isDragging(srv.id)
                        ? 'rounded-corner-lg border-transparent bg-surface-container-high shadow-elevation-3 ring-1 ring-primary/35'
                        : [
                            'bg-surface-container-low transition-colors hover:bg-surface-container',
                            idx < remoteProtocolSources.length - 1 || poolLibraries.length > 0
                              ? 'border-outline-variant/25'
                              : 'border-transparent',
                          ],
                    ]"
                    @touchstart.passive="remoteLongPress.onTouchStart(srv, $event)"
                    @touchmove.passive="remoteLongPress.onTouchMove($event)"
                    @touchend="remoteLongPress.onTouchEnd()"
                    @touchcancel="remoteLongPress.onTouchCancel()"
                    @contextmenu="remoteLongPress.onContextMenu(srv, $event)"
                  >
                    <!-- Reorder Mode: Touch & Pointer Drag Handle -->
                    <div
                      v-if="remoteReorderMode"
                      role="button"
                      tabindex="0"
                      :aria-label="t('domainUi.exploreDragRemoteHandleLabel')"
                      :title="t('domainUi.exploreDragRemoteHandleLabel')"
                      class="flex h-9 w-7 shrink-0 touch-none cursor-grab items-center justify-center rounded-corner-sm text-on-surface-variant transition-colors hover:bg-surface-container-high hover:text-on-surface active:cursor-grabbing select-none"
                      @pointerdown.prevent="remoteSortable.startDrag(srv, $event)"
                    >
                      <LuGripVertical class="h-4.5 w-4.5" aria-hidden="true" />
                    </div>

                    <!-- Normal Mode: Desktop Pointer Drag Grip -->
                    <div
                      v-else-if="canDragRemoteReorder"
                      role="button"
                      tabindex="-1"
                      :aria-label="t('domainUi.exploreDragRemoteHandleLabel')"
                      :title="t('domainUi.exploreDragRemoteHandleLabel')"
                      class="hidden h-8 w-5 shrink-0 touch-none cursor-grab items-center justify-center rounded-corner-sm text-on-surface-variant/35 transition-colors group-hover:text-on-surface-variant hover:bg-surface-container-high sm:flex active:cursor-grabbing select-none"
                      @pointerdown.prevent="remoteSortable.startDrag(srv, $event)"
                    >
                      <LuGripVertical class="h-4 w-4" aria-hidden="true" />
                    </div>

                    <component
                      :is="remoteReorderMode ? 'div' : 'button'"
                      :type="remoteReorderMode ? undefined : 'button'"
                      class="flex min-w-0 flex-1 items-center gap-3 py-0.5 text-left"
                      :class="remoteReorderMode ? 'select-none' : 'cursor-pointer'"
                      @click="!remoteReorderMode ? handleRemoteRowClick(srv, $event) : undefined"
                    >
                      <span class="flex h-9 w-9 shrink-0 items-center justify-center rounded-corner-full bg-surface-container-high text-primary">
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
                    </component>

                    <!-- Reorder Mode Trailing Up/Down Buttons -->
                    <div v-if="remoteReorderMode" class="flex shrink-0 items-center gap-0.5">
                      <MdIconButton
                        size="sm"
                        variant="standard"
                        :icon="LuArrowUp"
                        :disabled="idx === 0"
                        :aria-label="t('onlineSources.menu.moveUp')"
                        :tooltip="t('onlineSources.menu.moveUp')"
                        @click.stop="handleMoveRemoteSource(srv, -1)"
                      />
                      <MdIconButton
                        size="sm"
                        variant="standard"
                        :icon="LuArrowDown"
                        :disabled="idx === remoteProtocolSources.length - 1"
                        :aria-label="t('onlineSources.menu.moveDown')"
                        :tooltip="t('onlineSources.menu.moveDown')"
                        @click.stop="handleMoveRemoteSource(srv, 1)"
                      />
                    </div>

                    <!-- Normal Mode Trailing Actions -->
                    <div v-else class="flex shrink-0 items-center gap-0.5">
                      <MdIconButton
                        size="sm"
                        variant="standard"
                        :icon="LuMoreVertical"
                        :aria-label="t('common.moreActions')"
                        :tooltip="t('common.moreActions')"
                        @click.stop="remoteActionSheetSource = srv"
                      />
                    </div>
                  </div>
                </div>

                <!-- Server Shared Pool Libraries -->
                <template v-if="!remoteReorderMode && poolLibraries.length > 0">
                  <button
                    v-if="poolLibraries.length > 1 && remoteProtocolSources.length === 0"
                    type="button"
                    class="md-state flex min-h-13 w-full cursor-pointer items-center gap-3 rounded-t-corner-xl border-b border-outline-variant/25 px-4 py-2.5 text-left transition-colors hover:bg-surface-container"
                    @click="enterPoolLibrary(null)"
                  >
                    <span class="flex h-9 w-9 shrink-0 items-center justify-center rounded-corner-full bg-secondary-container/70 text-on-secondary-container">
                      <LuDatabase class="h-4.5 w-4.5" aria-hidden="true" />
                    </span>
                    <span class="min-w-0 flex-1">
                      <span class="text-body-large block truncate text-on-surface">
                        {{ t('domainUi.exploreAllPools') }} ({{ poolLibraries.length }})
                      </span>
                      <span class="text-body-small block truncate text-on-surface-variant">
                        {{ t('domainUi.exploreAggregateRemoteHint') }}
                      </span>
                    </span>
                    <LuChevronRight class="h-4 w-4 shrink-0 text-on-surface-variant" aria-hidden="true" />
                  </button>

                  <button
                    v-for="(lib, libIdx) in poolLibraries"
                    :key="`pool-${lib.id}`"
                    type="button"
                    class="md-state flex min-h-13 w-full cursor-pointer items-center gap-3 border-b px-4 py-2.5 text-left transition-colors hover:bg-surface-container"
                    :class="[
                      libIdx === 0 && remoteProtocolSources.length === 0 && poolLibraries.length === 1
                        ? 'rounded-t-corner-xl'
                        : '',
                      libIdx === poolLibraries.length - 1
                        ? 'rounded-b-corner-xl border-transparent'
                        : 'border-outline-variant/25',
                    ]"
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
                </template>
              </div>
            </section>

            <!-- Section 2: Installed Plugins List & Direct Settings -->
            <section class="space-y-2.5">
              <div class="flex items-center justify-between gap-2 px-1">
                <div class="min-w-0">
                  <h2 class="text-label-large text-primary">
                    {{ t('domainUi.explorePluginsSectionTitle') }}
                    <span v-if="onlineSources.length > 0" class="tabular-nums opacity-75">
                      ({{ enabledOnlineSources.length }}/{{ onlineSources.length }})
                    </span>
                  </h2>
                  <p v-if="reorderMode" class="text-body-small mt-0.5 text-on-surface-variant">
                    {{ t('domainUi.exploreReorderHint') }}
                  </p>
                </div>

                <div class="flex shrink-0 items-center gap-1.5">
                  <MdButton
                    v-if="reorderMode"
                    variant="filled"
                    size="sm"
                    :icon="LuCheck"
                    @click="exitReorderMode"
                  >
                    {{ t('common.done') }}
                  </MdButton>

                  <template v-else>
                    <MdButton
                      v-if="orderedOnlineSources.length > 1"
                      variant="text"
                      size="sm"
                      :icon="LuArrowUpDown"
                      @click="toggleReorderMode"
                    >
                      {{ t('domainUi.exploreReorderBtn') }}
                    </MdButton>

                    <input
                      ref="fileInputRef"
                      type="file"
                      multiple
                      accept=".js,.mjs,text/javascript"
                      class="hidden"
                      @change="handleImportFileChange"
                    />
                    <MdMenu placement="bottom-end" :min-width="180" :aria-label="t('onlineSources.toolbar.importJsonBtn')">
                      <template #trigger="{ toggle, triggerAttrs }">
                        <MdButton
                          v-bind="triggerAttrs"
                          variant="tonal"
                          size="sm"
                          :icon="LuPlus"
                          @click="toggle"
                        >
                          {{ t('onlineSources.toolbar.importJsonBtn') }}
                        </MdButton>
                      </template>
                      <MdMenuItem
                        :icon="LuFileUp"
                        :label="t('onlineSources.toolbar.importJsonFileOption')"
                        @select="triggerImportFile"
                      />
                      <MdMenuItem
                        :icon="LuCode2"
                        :label="t('onlineSources.toolbar.pasteJsonOption')"
                        @select="openImportBox('paste')"
                      />
                      <MdMenuItem
                        :icon="LuLink"
                        :label="t('onlineSources.toolbar.subscribeUrlOption')"
                        @select="openImportBox('url')"
                      />
                    </MdMenu>
                  </template>
                </div>
              </div>

              <!-- Inline Import Box (Paste JS / Subscribe URL) -->
              <div
                v-if="showImportBox"
                class="space-y-3 rounded-corner-xl bg-surface-container-low p-4"
              >
                <div class="flex items-center justify-between gap-2">
                  <span class="text-title-small text-on-surface">
                    {{
                      importMode === 'url'
                        ? t('onlineSources.toolbar.subscribeUrlOption')
                        : t('onlineSources.toolbar.pasteJsonOption')
                    }}
                  </span>
                  <MdIconButton
                    size="sm"
                    variant="standard"
                    :icon="LuX"
                    :aria-label="t('common.close')"
                    @click="showImportBox = false"
                  />
                </div>

                <div
                  v-if="importError"
                  role="alert"
                  class="text-body-small rounded-corner-md bg-error-container px-3 py-2 text-on-error-container"
                >
                  {{ importError }}
                </div>

                <MdTextField
                  v-if="importMode === 'url'"
                  v-model="subscriptionUrl"
                  type="url"
                  size="sm"
                  :placeholder="t('onlineSources.toolbar.subscribeUrlPlaceholder')"
                  @keydown.enter.prevent="handleImportSubmit"
                />

                <textarea
                  v-else
                  v-model="importScriptText"
                  rows="5"
                  class="md-input w-full resize-y font-mono text-xs"
                  :placeholder="t('onlineSources.toolbar.pasteJsonPlaceholder')"
                />

                <div class="flex justify-end gap-2">
                  <MdButton variant="text" size="sm" @click="showImportBox = false">
                    {{ t('common.cancel') }}
                  </MdButton>
                  <MdButton
                    variant="filled"
                    size="sm"
                    :disabled="importing"
                    @click="handleImportSubmit"
                  >
                    {{ t('onlineSources.toolbar.confirmImportBtn') }}
                  </MdButton>
                </div>
              </div>

              <div
                v-if="orderedOnlineSources.length > 0"
                class="overflow-visible rounded-corner-xl bg-surface-container-low"
              >
                <!-- FIRST ITEM: All Plugins Aggregate Explore (hidden while sorting) -->
                <button
                  v-if="!reorderMode && enabledOnlineSources.length > 0"
                  type="button"
                  class="md-state flex min-h-13 w-full cursor-pointer items-center gap-3 rounded-t-corner-xl border-b border-outline-variant/25 px-4 py-2.5 text-left transition-colors hover:bg-surface-container"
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

                <!-- Individual Installed Plugins (Direct-DOM GPU sortable + manual FLIP for buttons) -->
                <div ref="pluginListRef">
                  <div
                    v-for="(src, idx) in orderedOnlineSources"
                    :key="`plugin-${src.id}`"
                    :data-sortable-id="src.id"
                    class="group relative flex min-h-13 items-center gap-2 border-b px-4 py-2"
                    :class="[
                      !src.enabled ? 'opacity-60' : '',
                      idx === 0 && (reorderMode || enabledOnlineSources.length === 0)
                        ? 'rounded-t-corner-xl'
                        : '',
                      idx === orderedOnlineSources.length - 1 ? 'rounded-b-corner-xl' : '',
                      sortable.isDragging(src.id)
                        ? 'rounded-corner-lg border-transparent bg-surface-container-high shadow-elevation-3 ring-1 ring-primary/35'
                        : [
                            'bg-surface-container-low transition-colors hover:bg-surface-container',
                            idx < orderedOnlineSources.length - 1
                              ? 'border-outline-variant/25'
                              : 'border-transparent',
                          ],
                    ]"
                      @touchstart.passive="pluginLongPress.onTouchStart(src, $event)"
                      @touchmove.passive="pluginLongPress.onTouchMove($event)"
                      @touchend="pluginLongPress.onTouchEnd()"
                      @touchcancel="pluginLongPress.onTouchCancel()"
                      @contextmenu="pluginLongPress.onContextMenu(src, $event)"
                    >
                      <!-- Reorder Mode: Touch & Pointer Drag Handle -->
                      <div
                        v-if="reorderMode"
                        role="button"
                        tabindex="0"
                        :aria-label="t('domainUi.exploreDragHandleLabel')"
                        :title="t('domainUi.exploreDragHandleLabel')"
                        class="flex h-9 w-7 shrink-0 touch-none cursor-grab items-center justify-center rounded-corner-sm text-on-surface-variant transition-colors hover:bg-surface-container-high hover:text-on-surface active:cursor-grabbing select-none"
                        @pointerdown.prevent="sortable.startDrag(src, $event)"
                      >
                        <LuGripVertical class="h-4.5 w-4.5" aria-hidden="true" />
                      </div>

                      <!-- Normal Mode: Desktop Pointer Drag Grip -->
                      <div
                        v-else-if="canDragReorder"
                        role="button"
                        tabindex="-1"
                        :aria-label="t('domainUi.exploreDragHandleLabel')"
                        :title="t('domainUi.exploreDragHandleLabel')"
                        class="hidden h-8 w-5 shrink-0 touch-none cursor-grab items-center justify-center rounded-corner-sm text-on-surface-variant/35 transition-colors group-hover:text-on-surface-variant hover:bg-surface-container-high sm:flex active:cursor-grabbing select-none"
                        @pointerdown.prevent="sortable.startDrag(src, $event)"
                      >
                        <LuGripVertical class="h-4 w-4" aria-hidden="true" />
                      </div>

                  <component
                    :is="reorderMode ? 'div' : 'button'"
                    :type="reorderMode ? undefined : 'button'"
                    class="flex min-w-0 flex-1 items-center gap-3 py-0.5 text-left"
                    :class="reorderMode ? 'select-none' : 'cursor-pointer'"
                    @click="!reorderMode ? handlePluginRowClick(src, $event) : undefined"
                  >
                    <span class="flex h-9 w-9 shrink-0 items-center justify-center rounded-corner-full bg-surface-container-high text-primary">
                      <LuSparkles class="h-4.5 w-4.5" aria-hidden="true" />
                    </span>
                    <span class="min-w-0 flex-1">
                      <span class="flex items-center gap-1.5">
                        <span class="text-body-large truncate text-on-surface">
                          {{ src.name }}
                        </span>
                        <span
                          v-if="!src.enabled"
                          class="text-label-small shrink-0 rounded-corner-xs bg-surface-container-highest px-1.5 py-0.25 text-on-surface-variant"
                        >
                          {{ t('onlineSources.toolbar.disabledLabel') }}
                        </span>
                      </span>
                      <span
                        v-if="!reorderMode && parseSourceGroups(src.group_name).length > 0"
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
                  </component>

                  <!-- Reorder Mode Trailing Up/Down Buttons -->
                  <div v-if="reorderMode" class="flex shrink-0 items-center gap-0.5">
                    <MdIconButton
                      size="sm"
                      variant="standard"
                      :icon="LuArrowUp"
                      :disabled="idx === 0"
                      :aria-label="t('onlineSources.menu.moveUp')"
                      :tooltip="t('onlineSources.menu.moveUp')"
                      @click.stop="handleMoveSource(src, -1)"
                    />
                    <MdIconButton
                      size="sm"
                      variant="standard"
                      :icon="LuArrowDown"
                      :disabled="idx === orderedOnlineSources.length - 1"
                      :aria-label="t('onlineSources.menu.moveDown')"
                      :tooltip="t('onlineSources.menu.moveDown')"
                      @click.stop="handleMoveSource(src, 1)"
                    />
                  </div>

                  <!-- Normal Mode Trailing Settings & More Actions -->
                  <div v-else class="flex shrink-0 items-center gap-0.5">
                    <MdIconButton
                      size="sm"
                      variant="standard"
                      :icon="LuSlidersHorizontal"
                      :aria-label="t('onlineSources.menu.login')"
                      :tooltip="t('onlineSources.menu.login')"
                      @click.stop="openPluginQuickSettings(src)"
                    />
                    <MdIconButton
                      size="sm"
                      variant="standard"
                      :icon="LuMoreVertical"
                      :aria-label="t('common.moreActions')"
                      :tooltip="t('common.moreActions')"
                      @click.stop="actionSheetSource = src"
                    />
                  </div>
                </div>
                </div>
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
                      :icon="LuPlus"
                      @click="openImportBox('paste')"
                    >
                      {{ t('onlineSources.toolbar.importJsonBtn') }}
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
        <!-- Dedicated Subpage Header Bar with Back to Hub + Plugin Settings + Search -->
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
              <MdIconButton
                v-if="activeOnlineSource"
                size="sm"
                variant="standard"
                :icon="LuSlidersHorizontal"
                :aria-label="t('onlineSources.menu.login')"
                :tooltip="t('onlineSources.menu.login')"
                @click="openPluginQuickSettings(activeOnlineSource)"
              />
              <MdIconButton
                v-if="activeOnlineSource"
                size="sm"
                variant="standard"
                :icon="LuMoreVertical"
                :aria-label="t('common.moreActions')"
                :tooltip="t('common.moreActions')"
                @click="actionSheetSource = activeOnlineSource"
              />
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

      <!-- Remote Source Quick Actions (Move Up / Down / Top / Bottom / Manage) -->
      <ActionBottomSheet
        v-if="remoteActionSheetSource !== null"
        :open="remoteActionSheetSource !== null"
        :title="remoteActionSheetSource?.name || ''"
        :subtitle="remoteActionSheetSource?.url || ''"
        :items="remoteActionSheetItems"
        @close="remoteActionSheetSource = null"
      />

      <!-- Plugin Settings / Login / Edit / Debug / Quick Actions -->
      <ActionBottomSheet
        v-if="actionSheetSource !== null"
        :open="actionSheetSource !== null"
        :title="actionSheetSource?.name || ''"
        :subtitle="actionSheetSource?.group_name || domainLabel"
        :items="actionSheetItems"
        @close="actionSheetSource = null"
      />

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

      <component
        :is="activeEditSheet"
        :open="editSheetSource !== null"
        :source="editSheetSource"
        @close="editSheetSource = null"
        @saved="loadSourcesForDomain(domain)"
        @saved-and-debug="handleSavedAndDebug"
      />

      <component
        :is="activeDebugSheet"
        :open="debugSheetSource !== null"
        :source="debugSheetSource"
        @close="debugSheetSource = null"
        @tested="loadSourcesForDomain(domain)"
      />
    </div>
  </div>
</template>


