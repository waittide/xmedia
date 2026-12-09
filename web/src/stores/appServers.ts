import { computed, ref } from 'vue'
import { defineStore } from 'pinia'
import {
  appHostApi,
  clearServerRaceCache,
  normalizeServerBaseUrl,
  raceServerCandidates,
  type AppSyncStatusDto,
  type CreateRepositoryPayload,
  type RepositorySummaryDto,
  type ServerRaceResult,
  type TestRepositoryPayload,
  type TestRepositoryResponse,
  type UpdateRepositoryPayload,
} from '@/api/appHost'
import type { AuthSessionDto, MediaKind } from '@/types/api'

const SAVED_HOSTS_STORAGE_KEY = 'xmedia.host_groups.v1'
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
  const platform = ref<string>('')
  const onboardingCompleted = ref(true)
  const storageDir = ref<string | null>(null)
  const defaultStorageDir = ref<string>('')
  const enabledModules = ref<MediaKind[]>(['book', 'comic', 'music', 'video'])
  const repositoryCount = ref(0)
  const repositories = ref<RepositorySummaryDto[]>([])
  const loadingRepositories = ref(false)
  const syncStatus = ref<AppSyncStatusDto | null>(null)
  const savedHosts = ref<SavedHostGroup[]>(loadSavedHosts())
  const isAndroid = computed(() => platform.value === 'android')
  const isMobileApp = computed(() => platform.value === 'android' || platform.value === 'ios')
  const syncConfigured = computed(() =>
    Boolean(isStandaloneApp.value && syncStatus.value?.configured),
  )
  const canPushMediaToSync = computed(() =>
    Boolean(isStandaloneApp.value && syncStatus.value?.configured && syncStatus.value?.can_upload_media),
  )
  const opdsRepositories = computed(() =>
    repositories.value.filter((repo) => repo.protocol === 'opds'),
  )
  const subsonicRepositories = computed(() =>
    repositories.value.filter((repo) => repo.protocol === 'subsonic'),
  )
  const jellyfinRepositories = computed(() =>
    repositories.value.filter((repo) => repo.protocol === 'jellyfin'),
  )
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
          platform.value = ''
          onboardingCompleted.value = true
          storageDir.value = null
          defaultStorageDir.value = ''
          repositoryCount.value = 0
          repositories.value = []
          syncStatus.value = null
          return
        }

        isStandaloneApp.value = true
        appVersion.value = health.version || null
        platform.value = health.platform || ''
        onboardingCompleted.value = health.onboarding_completed
        storageDir.value = health.storage_dir
        defaultStorageDir.value = health.default_storage_dir || ''
        repositoryCount.value = health.repository_count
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

  async function completeOnboarding(nextStorageDir?: string | null): Promise<void> {
    const payload = nextStorageDir !== undefined ? { storage_dir: nextStorageDir } : {}
    const res = await appHostApi.completeOnboarding(payload)
    onboardingCompleted.value = res.onboarding_completed
    storageDir.value = res.storage_dir
    if (res.default_storage_dir) {
      defaultStorageDir.value = res.default_storage_dir
    }
  }

  async function updateStorageDir(nextStorageDir: string | null): Promise<string> {
    const res = await appHostApi.updateStorageConfig(nextStorageDir)
    storageDir.value = res.storage_dir
    if (res.default_storage_dir) {
      defaultStorageDir.value = res.default_storage_dir
    }
    return res.active_root
  }

  async function refreshRepositories(): Promise<RepositorySummaryDto[]> {
    if (!isStandaloneApp.value) return []
    loadingRepositories.value = true
    try {
      const res = await appHostApi.listRepositories()
      repositories.value = res.repositories
      repositoryCount.value = res.repositories.length
      return res.repositories
    } finally {
      loadingRepositories.value = false
    }
  }

  async function createRepository(
    payload: CreateRepositoryPayload,
  ): Promise<RepositorySummaryDto> {
    const res = await appHostApi.createRepository(payload)
    repositories.value = res.repositories
    repositoryCount.value = res.repositories.length
    return res.repository
  }

  async function updateRepository(
    id: string,
    payload: UpdateRepositoryPayload,
  ): Promise<RepositorySummaryDto> {
    const res = await appHostApi.updateRepository(id, payload)
    repositories.value = res.repositories
    repositoryCount.value = res.repositories.length
    return res.repository
  }

  async function deleteRepository(id: string): Promise<void> {
    const res = await appHostApi.deleteRepository(id)
    repositories.value = res.repositories
    repositoryCount.value = res.repositories.length
  }

  async function testRepository(
    payload: TestRepositoryPayload,
  ): Promise<TestRepositoryResponse> {
    return appHostApi.testRepository(payload)
  }

  function setSyncStatus(next: AppSyncStatusDto | null): void {
    syncStatus.value = next
  }

  async function refreshSyncStatus(): Promise<AppSyncStatusDto | null> {
    if (!isStandaloneApp.value) {
      syncStatus.value = null
      return null
    }
    try {
      const res = await appHostApi.getSyncStatus()
      syncStatus.value = res
      return res
    } catch {
      return syncStatus.value
    }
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
    platform,
    isAndroid,
    isMobileApp,
    onboardingCompleted,
    storageDir,
    defaultStorageDir,
    enabledModules,
    repositoryCount,
    repositories,
    opdsRepositories,
    subsonicRepositories,
    jellyfinRepositories,
    loadingRepositories,
    syncStatus,
    syncConfigured,
    canPushMediaToSync,
    savedHosts,
    bootstrap,
    fetchAutoSession,
    completeOnboarding,
    updateStorageDir,
    refreshRepositories,
    createRepository,
    updateRepository,
    deleteRepository,
    testRepository,
    setSyncStatus,
    refreshSyncStatus,
    registerHostCandidates,
    selectFastestHostUrl,
    removeHostGroup,
  }
})
