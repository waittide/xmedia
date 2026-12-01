import { computed, ref } from 'vue'
import { defineStore } from 'pinia'
import {
  appHostApi,
  clearServerRaceCache,
  normalizeServerBaseUrl,
  raceServerCandidates,
  type CreateRemoteSourcePayload,
  type RemoteSourceSummaryDto,
  type ServerRaceResult,
  type TestRemoteSourcePayload,
  type TestRemoteSourceResponse,
  type UpdateRemoteSourcePayload,
} from '@/api/appHost'
import type { AuthSessionDto, MediaKind } from '@/types/api'

const SAVED_HOSTS_STORAGE_KEY = 'xmedia.host_groups.v1'
const REMOTE_ORDER_STORAGE_KEY = 'xmedia.remote_source_order.v1'

type RemoteOrderMap = Record<string, string[]>

function loadRemoteOrderMap(): RemoteOrderMap {
  if (typeof localStorage === 'undefined') return {}
  try {
    const raw = localStorage.getItem(REMOTE_ORDER_STORAGE_KEY)
    if (!raw) return {}
    const parsed = JSON.parse(raw) as unknown
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return {}
    const out: RemoteOrderMap = {}
    for (const [k, v] of Object.entries(parsed as Record<string, unknown>)) {
      if (Array.isArray(v)) {
        out[k] = v.filter((id): id is string => typeof id === 'string' && id.trim().length > 0)
      }
    }
    return out
  } catch {
    return {}
  }
}

function persistRemoteOrderMap(map: RemoteOrderMap): void {
  if (typeof localStorage === 'undefined') return
  try {
    localStorage.setItem(REMOTE_ORDER_STORAGE_KEY, JSON.stringify(map))
  } catch {
    // ignore storage errors
  }
}

function applySourceOrder(
  sources: RemoteSourceSummaryDto[],
  orderIds: string[] | undefined,
): RemoteSourceSummaryDto[] {
  if (!orderIds || orderIds.length === 0) return sources
  const rank = new Map<string, number>()
  orderIds.forEach((id, idx) => rank.set(id, idx))
  return [...sources].sort((a, b) => {
    const ra = rank.get(a.id)
    const rb = rank.get(b.id)
    if (ra !== undefined && rb !== undefined) return ra - rb
    if (ra !== undefined) return -1
    if (rb !== undefined) return 1
    return 0
  })
}

export interface SavedHostGroup {
  hostId: string
  label: string
  candidateUrls: string[]
  preferredUrl: string
  updatedAt: number
}

function loadSavedHosts(): SavedHostGroup[] {
  if (typeof localStorage === 'undefined') return []
  try {
    const raw = localStorage.getItem(SAVED_HOSTS_STORAGE_KEY)
    if (!raw) return []
    const parsed = JSON.parse(raw) as unknown
    if (!Array.isArray(parsed)) return []
    const out: SavedHostGroup[] = []
    for (const entry of parsed) {
      if (!entry || typeof entry !== 'object') continue
      const item = entry as Partial<SavedHostGroup>
      const hostId = typeof item.hostId === 'string' ? item.hostId.trim() : ''
      if (!hostId || !Array.isArray(item.candidateUrls)) continue
      const urls = Array.from(
        new Set(item.candidateUrls.map((u) => normalizeServerBaseUrl(String(u))).filter(Boolean)),
      )
      if (urls.length === 0) continue
      const preferred = normalizeServerBaseUrl(item.preferredUrl ?? '') || urls[0]!
      out.push({
        hostId,
        label: typeof item.label === 'string' && item.label.trim() ? item.label.trim() : hostId.slice(0, 8),
        candidateUrls: urls,
        preferredUrl: urls.includes(preferred) ? preferred : urls[0]!,
        updatedAt: typeof item.updatedAt === 'number' ? item.updatedAt : Date.now(),
      })
    }
    return out
  } catch {
    return []
  }
}

function persistSavedHosts(groups: SavedHostGroup[]): void {
  if (typeof localStorage === 'undefined') return
  try {
    localStorage.setItem(SAVED_HOSTS_STORAGE_KEY, JSON.stringify(groups))
  } catch {
    // ignore storage errors
  }
}

export const useAppClientStore = defineStore('appClient', () => {
  const initialized = ref(false)
  const isStandaloneApp = ref(false)
  const appVersion = ref<string | null>(null)
  const enabledModules = ref<MediaKind[]>(['book', 'comic', 'music', 'video'])
  const remoteSourceCount = ref(0)
  const remoteSources = ref<RemoteSourceSummaryDto[]>([])
  const loadingSources = ref(false)
  const savedHosts = ref<SavedHostGroup[]>(loadSavedHosts())
  const remoteOrderByProtocol = ref<RemoteOrderMap>(loadRemoteOrderMap())

  const opdsSources = computed(() =>
    applySourceOrder(
      remoteSources.value.filter((source) => source.protocol === 'opds'),
      remoteOrderByProtocol.value.opds,
    ),
  )
  const subsonicSources = computed(() =>
    applySourceOrder(
      remoteSources.value.filter((source) => source.protocol === 'subsonic'),
      remoteOrderByProtocol.value.subsonic,
    ),
  )
  const jellyfinSources = computed(() =>
    applySourceOrder(
      remoteSources.value.filter((source) => source.protocol === 'jellyfin'),
      remoteOrderByProtocol.value.jellyfin,
    ),
  )

  function reorderProtocolSources(
    protocol: 'opds' | 'subsonic' | 'jellyfin',
    orderedIds: string[],
  ): void {
    const next: RemoteOrderMap = {
      ...remoteOrderByProtocol.value,
      [protocol]: [...orderedIds],
    }
    remoteOrderByProtocol.value = next
    persistRemoteOrderMap(next)
  }

  let bootstrapPromise: Promise<void> | null = null
  let autoSessionPromise: Promise<AuthSessionDto> | null = null

  async function bootstrap(): Promise<void> {
    if (initialized.value) return
    if (bootstrapPromise) return bootstrapPromise

    bootstrapPromise = (async () => {
      try {
        const health = await appHostApi.probe()
        if (!health) {
          isStandaloneApp.value = false
          appVersion.value = null
          remoteSourceCount.value = 0
          remoteSources.value = []
          return
        }

        isStandaloneApp.value = true
        appVersion.value = health.version || null
        remoteSourceCount.value = health.remote_source_count
        enabledModules.value = health.enabled_modules
      } finally {
        initialized.value = true
        bootstrapPromise = null
      }
    })()

    return bootstrapPromise
  }

  async function fetchAutoSession(): Promise<AuthSessionDto> {
    if (autoSessionPromise) return autoSessionPromise
    autoSessionPromise = appHostApi.fetchAutoSession().finally(() => {
      autoSessionPromise = null
    })
    return autoSessionPromise
  }

  async function refreshSources(): Promise<RemoteSourceSummaryDto[]> {
    if (!isStandaloneApp.value) return []
    loadingSources.value = true
    try {
      const res = await appHostApi.listRemoteSources()
      remoteSources.value = res.sources
      remoteSourceCount.value = res.sources.length
      return res.sources
    } finally {
      loadingSources.value = false
    }
  }

  async function createSource(
    payload: CreateRemoteSourcePayload,
  ): Promise<RemoteSourceSummaryDto> {
    const res = await appHostApi.createRemoteSource(payload)
    remoteSources.value = res.sources
    remoteSourceCount.value = res.sources.length
    return res.source
  }

  async function updateSource(
    id: string,
    payload: UpdateRemoteSourcePayload,
  ): Promise<RemoteSourceSummaryDto> {
    const res = await appHostApi.updateRemoteSource(id, payload)
    remoteSources.value = res.sources
    remoteSourceCount.value = res.sources.length
    return res.source
  }

  async function deleteSource(id: string): Promise<void> {
    const res = await appHostApi.deleteRemoteSource(id)
    remoteSources.value = res.sources
    remoteSourceCount.value = res.sources.length
  }

  async function testSource(
    payload: TestRemoteSourcePayload,
  ): Promise<TestRemoteSourceResponse> {
    return appHostApi.testRemoteSource(payload)
  }

  function registerHostCandidates(
    hostId: string,
    rawUrls: string[],
    label?: string,
  ): SavedHostGroup | null {
    const cleanHostId = hostId.trim()
    if (!cleanHostId) return null
    const incoming = rawUrls.map((u) => normalizeServerBaseUrl(u)).filter(Boolean)
    if (incoming.length === 0) return null

    const existingIdx = savedHosts.value.findIndex((g) => g.hostId === cleanHostId)
    const nextList = [...savedHosts.value]
    if (existingIdx >= 0) {
      const prev = nextList[existingIdx]!
      const mergedUrls = Array.from(new Set([...incoming, ...prev.candidateUrls])).slice(0, 16)
      const updated: SavedHostGroup = {
        hostId: cleanHostId,
        label: label?.trim() || prev.label,
        candidateUrls: mergedUrls,
        preferredUrl: mergedUrls.includes(prev.preferredUrl) ? prev.preferredUrl : mergedUrls[0]!,
        updatedAt: Date.now(),
      }
      nextList[existingIdx] = updated
      savedHosts.value = nextList
      persistSavedHosts(nextList)
      return updated
    }

    const uniqueUrls = Array.from(new Set(incoming)).slice(0, 16)
    const created: SavedHostGroup = {
      hostId: cleanHostId,
      label: label?.trim() || cleanHostId.slice(0, 8),
      candidateUrls: uniqueUrls,
      preferredUrl: uniqueUrls[0]!,
      updatedAt: Date.now(),
    }
    nextList.unshift(created)
    savedHosts.value = nextList.slice(0, 16)
    persistSavedHosts(savedHosts.value)
    return created
  }

  async function selectFastestHostUrl(
    hostId: string,
    options?: { bypassCache?: boolean; applyContext?: boolean },
  ): Promise<ServerRaceResult | null> {
    const cleanHostId = hostId.trim()
    const group = savedHosts.value.find((g) => g.hostId === cleanHostId)
    if (!group || group.candidateUrls.length === 0) return null
    const winner = await raceServerCandidates(group.candidateUrls, cleanHostId, options)
    if (winner && winner.winnerUrl !== group.preferredUrl) {
      savedHosts.value = savedHosts.value.map((g) =>
        g.hostId === cleanHostId
          ? { ...g, preferredUrl: winner.winnerUrl, updatedAt: Date.now() }
          : g,
      )
      persistSavedHosts(savedHosts.value)
    }
    return winner
  }

  function removeHostGroup(hostId: string): void {
    const cleanHostId = hostId.trim()
    clearServerRaceCache(cleanHostId)
    savedHosts.value = savedHosts.value.filter((g) => g.hostId !== cleanHostId)
    persistSavedHosts(savedHosts.value)
  }

  return {
    initialized,
    isStandaloneApp,
    appVersion,
    enabledModules,
    remoteSourceCount,
    remoteSources,
    opdsSources,
    subsonicSources,
    jellyfinSources,
    loadingSources,
    savedHosts,
    bootstrap,
    fetchAutoSession,
    refreshSources,
    reorderProtocolSources,
    createSource,
    updateSource,
    deleteSource,
    testSource,
    registerHostCandidates,
    selectFastestHostUrl,
    removeHostGroup,
  }
})
