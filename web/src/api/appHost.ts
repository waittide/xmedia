import { localizeApiErrorMessage } from '@/i18n/apiErrors'
import { setHostSystemFonts, type HostSystemFontFaceDto } from '@/theme/customFonts'
import type { AuthSessionDto, MediaKind, PingResponseDto } from '@/types/api'

export type RepositoryProtocol = 'opds' | 'subsonic' | 'jellyfin'
export type SubsonicAlbumListType = 'newest' | 'random' | 'alphabeticalByName'

export interface SafeAreaInsetsDto {
  top: number
  right: number
  bottom: number
  left: number
}

export interface StandaloneHealthResponse {
  mode: 'standalone'
  version: string
  platform: string
  onboarding_completed: boolean
  storage_dir: string | null
  default_storage_dir: string
  repository_count: number
  enabled_modules: MediaKind[]
  safe_area?: SafeAreaInsetsDto | null
  system_fonts?: HostSystemFontFaceDto[]
}

export interface AppOnboardingResponse {
  platform: string
  onboarding_completed: boolean
  storage_dir: string | null
  active_storage_dir: string
  default_storage_dir: string
}

export interface AppPermissionsStatusDto {
  platform: string
  sdk_int: number
  storage_granted: boolean
  storage_manage_all: boolean
  notifications_granted: boolean
  notifications_required: boolean
  default_storage_dir: string
}

export interface RequestPermissionResponse {
  requested: boolean
  permission: string
  status: AppPermissionsStatusDto
}

export interface AppStorageSubfoldersDto {
  book: string
  comic: string
  music: string
  video: string
}

export interface AppStorageConfigResponse {
  platform: string
  storage_dir: string | null
  active_root: string
  default_storage_dir: string
  fallback_data_dir: string
  subfolders: AppStorageSubfoldersDto
}

export interface DirectoryPickerResultDto {
  status: 'selected' | 'cancelled' | 'pending' | 'idle' | 'unsupported' | 'error'
  path?: string | null
  error?: string | null
}

export interface IncomingFileDto {
  id: string
  filename: string
  mime_type: string
  size_bytes: number
  action: string
  detected_kind?: MediaKind | null
}

export interface IncomingFilesListResponse {
  files: IncomingFileDto[]
}

export interface ImportIncomingFileResponse {
  id: string
  kind: MediaKind
  item_id: string
  title: string
  filename: string
}

export interface DismissIncomingFileResponse {
  dismissed: boolean
  id: string
}

export interface StandaloneAppearanceResponse {
  dark: boolean
  safe_area?: SafeAreaInsetsDto | null
  system_fonts?: HostSystemFontFaceDto[]
}

export interface StandaloneFullscreenResponse {
  fullscreen: boolean
  orientation: 'landscape' | 'portrait' | 'auto'
  safe_area?: SafeAreaInsetsDto | null
}

const HOST_SAFE_AREA_STORAGE_KEY = 'xmedia.host_safe_area'

function sanitizeInsetPx(value: unknown): number {
  return typeof value === 'number' && Number.isFinite(value) && value > 0
    ? Math.round(value * 100) / 100
    : 0
}

export function applyHostSafeAreaInsets(raw?: Partial<SafeAreaInsetsDto> | null): void {
  if (!raw || typeof raw !== 'object' || typeof document === 'undefined') return
  const normalized: SafeAreaInsetsDto = {
    top: sanitizeInsetPx(raw.top),
    right: sanitizeInsetPx(raw.right),
    bottom: sanitizeInsetPx(raw.bottom),
    left: sanitizeInsetPx(raw.left),
  }
  const style = document.documentElement.style
  style.setProperty('--host-safe-area-top', `${normalized.top}px`)
  style.setProperty('--host-safe-area-right', `${normalized.right}px`)
  style.setProperty('--host-safe-area-bottom', `${normalized.bottom}px`)
  style.setProperty('--host-safe-area-left', `${normalized.left}px`)
  try {
    sessionStorage.setItem(HOST_SAFE_AREA_STORAGE_KEY, JSON.stringify(normalized))
  } catch {
    // ignore storage errors
  }
}

export interface RepositorySummaryDto {
  id: string
  name: string
  localized_names?: Record<string, string>
  protocol: RepositoryProtocol
  url: string
  username: string
  has_password: boolean
  allow_insecure_tls: boolean
  last_ok_at?: number | null
}

export interface RepositoriesListResponse {
  repositories: RepositorySummaryDto[]
}

export interface RepositoryMutationResponse {
  repository: RepositorySummaryDto
  repositories: RepositorySummaryDto[]
}

export interface CreateRepositoryPayload {
  name: string
  localized_names?: Record<string, string>
  protocol: RepositoryProtocol
  url: string
  username?: string
  password?: string
  allow_insecure_tls: boolean
}

export interface UpdateRepositoryPayload {
  name?: string
  localized_names?: Record<string, string>
  protocol?: RepositoryProtocol
  url?: string
  username?: string
  password?: string
  clear_password?: boolean
  allow_insecure_tls?: boolean
}

export interface TestRepositoryPayload {
  repository_id?: string
  protocol: RepositoryProtocol
  url: string
  username?: string
  password?: string
  allow_insecure_tls: boolean
}

export interface TestRepositoryResponse {
  ok: boolean
  latency_ms: number
  protocol: string
  detail?: string
  error?: string
}

export interface OpdsNavLinkDto {
  title: string
  href: string
  count?: number | null
}

export interface OpdsDownloadLinkDto {
  href: string
  title?: string | null
  format: string
  media_type: string
}

export interface OpdsEntryDto {
  id: string
  title: string
  authors: string[]
  summary?: string | null
  cover_url?: string | null
  updated?: string | null
  downloads: OpdsDownloadLinkDto[]
  pse_stream_url?: string | null
  page_count?: number | null
}

export interface OpdsFeedDto {
  title: string
  url: string
  opds_version: string
  search_url?: string | null
  prev_url?: string | null
  next_url?: string | null
  nav_links: OpdsNavLinkDto[]
  entries: OpdsEntryDto[]
}

export interface OpdsImportPayload {
  url: string
  filename?: string
}

export interface OpdsImportResponse {
  media_kind: 'book' | 'comic'
  imported_id: string
  title: string
}

export interface SubsonicAlbumDto {
  id: string
  name: string
  artist: string
  year?: number | null
  song_count?: number | null
  duration?: number | null
  cover_url?: string | null
}

export interface SubsonicSongDto {
  id: string
  title: string
  artist: string
  album: string
  track?: number | null
  duration?: number | null
  suffix?: string | null
  bit_rate?: number | null
  size?: number | null
  cover_url?: string | null
  stream_url: string
}

export interface SubsonicAlbumsResponse {
  albums: SubsonicAlbumDto[]
}

export interface SubsonicAlbumDetailResponse {
  album: SubsonicAlbumDto
  songs: SubsonicSongDto[]
}

export interface SubsonicSearchResponse {
  albums: SubsonicAlbumDto[]
  songs: SubsonicSongDto[]
}

export interface SubsonicImportResponse {
  media_kind: 'music'
  imported_id: string
  title: string
}

export interface JellyfinItemDto {
  id: string
  name: string
  kind: 'movie' | 'series'
  year?: number | null
  overview?: string | null
  duration_secs?: number | null
  child_count?: number | null
  poster_url?: string | null
  stream_url?: string | null
}

export interface JellyfinItemsResponseDto {
  total: number
  items: JellyfinItemDto[]
}

export interface JellyfinEpisodeDto {
  id: string
  name: string
  season_number?: number | null
  episode_number?: number | null
  overview?: string | null
  duration_secs?: number | null
  stream_url: string
}

export interface JellyfinShowDetailDto {
  show: JellyfinItemDto
  episodes: JellyfinEpisodeDto[]
}

export interface AppSyncStatusDto {
  configured: boolean
  enabled: boolean
  server_url: string
  username: string
  allow_insecure_tls: boolean
  interval_secs: number
  device_id: string
  remote_host_id?: string | null
  can_upload_media: boolean
  syncing: boolean
  last_sync_at?: number | null
  last_pushed: number
  last_pulled: number
  last_deferred: number
  last_error?: string | null
}

export interface UpdateAppSyncConfigPayload {
  server_url?: string
  username?: string
  password?: string
  api_key?: string
  allow_insecure_tls?: boolean
  enabled?: boolean
  interval_secs?: number
}

export interface TestAppSyncConfigPayload {
  server_url?: string
  username?: string
  password?: string
  api_key?: string
  allow_insecure_tls?: boolean
}

export interface TestAppSyncResultDto {
  ok: boolean
  host_id?: string | null
  username?: string | null
  protocol_version?: number | null
  can_upload_media?: boolean | null
  error?: string | null
}

export interface AppSyncRunResultDto {
  ok: boolean
  pushed: number
  pulled: number
  deferred: number
  skipped_stale: number
  status: AppSyncStatusDto
}

export type PushMediaTargetInput =
  | { kind: 'book'; id: string }
  | { kind: 'comic_series'; id: string }
  | { kind: 'comic_chapter'; id: string }
  | { kind: 'music_track'; id: string }
  | { kind: 'music_album'; id: string }
  | { kind: 'video'; id: string }
  | { kind: 'video_show'; id: string }

export type PushMediaItemOutcome = 'uploaded' | 'already_exists' | 'skipped' | 'failed'

export interface PushMediaItemResultDto {
  item_id: string
  title: string
  outcome: PushMediaItemOutcome
  message?: string | null
}

export interface PushMediaResultDto {
  ok: boolean
  uploaded: number
  already_exists: number
  skipped: number
  failed: number
  bytes_uploaded: number
  synced_after_push: boolean
  items: PushMediaItemResultDto[]
}

export class AppHostApiError extends Error {
  readonly status: number
  readonly code?: string

  constructor(message: string, status: number, code?: string) {
    super(message)
    this.name = 'AppHostApiError'
    this.status = status
    this.code = code
  }
}
function isJsonResponse(res: Response): boolean {
  const contentType = res.headers.get('content-type') ?? ''
  return contentType.toLowerCase().includes('application/json')
}

const APP_HOST_TIMEOUT_MS = 15_000
const APP_MEDIA_PUSH_TIMEOUT_MS = 3_600_000
const STANDALONE_BOOT_TOKEN_KEY = 'xmedia.standalone_boot_token'
const RACE_WINNER_TTL_MS = 30_000
const LAN_PREFERENCE_WINDOW_MS = 250
const PING_PROBE_TIMEOUT_MS = 3_000

let activeAppServerBaseUrl = ''
let activeBearerToken: string | null = null
let standaloneLaunchToken: string | null = null

function captureStandaloneBootToken(): void {
  if (typeof window === 'undefined') return
  try {
    const rawHash = window.location.hash || ''
    if (rawHash.startsWith('#')) {
      const hashBody = rawHash.slice(1)
      const params = new URLSearchParams(hashBody)
      const boot = params.get('_app_boot')?.trim()
      if (boot) {
        standaloneLaunchToken = boot
        try {
          sessionStorage.setItem(STANDALONE_BOOT_TOKEN_KEY, boot)
        } catch {
          // ignore storage quota errors
        }
        params.delete('_app_boot')
        const remaining = params.toString()
        const cleanUrl = `${window.location.pathname}${window.location.search}${remaining ? `#${remaining}` : ''}`
        window.history.replaceState(window.history.state, '', cleanUrl)
        return
      }
    }
    const saved = sessionStorage.getItem(STANDALONE_BOOT_TOKEN_KEY)?.trim()
    if (saved) {
      standaloneLaunchToken = saved
    }
  } catch {
    // ignore URL/sessionStorage errors
  }
}

captureStandaloneBootToken()

export function normalizeServerBaseUrl(rawUrl: string): string {
  const trimmed = rawUrl.trim().replace(/\/+$/, '')
  if (!trimmed) return ''
  try {
    const parsed = new URL(trimmed)
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') return ''
    if (parsed.username || parsed.password) return ''
    return `${parsed.origin}${parsed.pathname.replace(/\/+$/, '')}`
  } catch {
    return ''
  }
}

export function isPrivateOrTailscaleCandidate(rawUrl: string): boolean {
  try {
    const parsed = new URL(rawUrl)
    const host = parsed.hostname.replace(/^\[|\]$/g, '').toLowerCase()
    if (host.endsWith('.local') || host.endsWith('.lan') || host.endsWith('.ts.net')) {
      return true
    }
    if (/^192\.168\.\d{1,3}\.\d{1,3}$/.test(host) || /^10\.\d{1,3}\.\d{1,3}\.\d{1,3}$/.test(host)) {
      return true
    }
    const m172 = /^172\.(\d{1,3})\.\d{1,3}\.\d{1,3}$/.exec(host)
    if (m172) {
      const second = Number(m172[1])
      if (second >= 16 && second <= 31) return true
    }
    const m100 = /^100\.(\d{1,3})\.\d{1,3}\.\d{1,3}$/.exec(host)
    if (m100) {
      const second = Number(m100[1])
      if (second >= 64 && second <= 127) return true
    }
    if (host.startsWith('fc') || host.startsWith('fd')) {
      return true
    }
    return false
  } catch {
    return false
  }
}

export interface ServerRaceResult {
  winnerUrl: string
  hostId: string
  latencyMs: number
  isLan: boolean
}

interface CachedRaceWinner extends ServerRaceResult {
  expiresAt: number
}

const raceWinnerCache = new Map<string, CachedRaceWinner>()

export function clearServerRaceCache(hostId?: string): void {
  if (!hostId) {
    raceWinnerCache.clear()
    return
  }
  for (const key of raceWinnerCache.keys()) {
    if (key.startsWith(`${hostId}::`)) {
      raceWinnerCache.delete(key)
    }
  }
}

/**
 * Probes `<baseUrl>/api/v1/ping` WITHOUT attaching any credentials and verifies `expectedHostId`
 * before a client ever trusts or sends a Bearer token to that candidate endpoint.
 */
export async function probeServerPing(
  rawBaseUrl: string,
  expectedHostId?: string,
  timeoutMs = PING_PROBE_TIMEOUT_MS,
  signal?: AbortSignal,
): Promise<ServerRaceResult | null> {
  const baseUrl = normalizeServerBaseUrl(rawBaseUrl)
  if (!baseUrl) return null
  const startedAt = typeof performance !== 'undefined' ? performance.now() : Date.now()
  try {
    const res = await fetchWithTimeout(
      `${baseUrl}/api/v1/ping`,
      {
        method: 'GET',
        headers: { Accept: 'application/json' },
        credentials: 'omit',
        cache: 'no-store',
        signal,
      },
      timeoutMs,
    )
    if (!res.ok || !isJsonResponse(res)) return null
    const data = (await res.json()) as Partial<PingResponseDto> | null
    if (!data || data.ok !== true || typeof data.host_id !== 'string' || !data.host_id.trim()) {
      return null
    }
    const hostId = data.host_id.trim()
    if (expectedHostId && hostId !== expectedHostId.trim()) {
      return null
    }
    const endedAt = typeof performance !== 'undefined' ? performance.now() : Date.now()
    return {
      winnerUrl: baseUrl,
      hostId,
      latencyMs: Math.max(1, Math.round(endedAt - startedAt)),
      isLan: isPrivateOrTailscaleCandidate(baseUrl),
    }
  } catch {
    return null
  }
}

/**
 * Concurrently races multiple candidate URLs for the same `hostId`, giving LAN/Tailscale
 * endpoints a `250ms` preference window over public/WAN endpoints and caching the winner for `30s`.
 */
export async function raceServerCandidates(
  rawCandidates: string[],
  expectedHostId?: string,
  options?: { bypassCache?: boolean; applyContext?: boolean },
): Promise<ServerRaceResult | null> {
  const seen = new Set<string>()
  const candidates: string[] = []
  for (const raw of rawCandidates) {
    const norm = normalizeServerBaseUrl(raw)
    if (norm && !seen.has(norm)) {
      seen.add(norm)
      candidates.push(norm)
    }
  }
  if (candidates.length === 0) return null

  const cacheKey = `${expectedHostId?.trim() || '*'}::${candidates.join('|')}`
  const now = Date.now()
  if (!options?.bypassCache) {
    const cached = raceWinnerCache.get(cacheKey)
    if (cached && cached.expiresAt > now) {
      if (options?.applyContext) {
        setActiveAppServerContext({ baseUrl: cached.winnerUrl })
      }
      return {
        winnerUrl: cached.winnerUrl,
        hostId: cached.hostId,
        latencyMs: cached.latencyMs,
        isLan: cached.isLan,
      }
    }
  }

  const controller = new AbortController()
  const winner = await new Promise<ServerRaceResult | null>((resolve) => {
    let remaining = candidates.length
    let pendingLan = candidates.filter((u) => isPrivateOrTailscaleCandidate(u)).length
    let fallbackWanWinner: ServerRaceResult | null = null
    let graceTimer: ReturnType<typeof setTimeout> | null = null
    let settled = false

    const finish = (result: ServerRaceResult | null) => {
      if (settled) return
      settled = true
      if (graceTimer !== null) clearTimeout(graceTimer)
      controller.abort()
      resolve(result)
    }

    for (const candidate of candidates) {
      const candidateIsLan = isPrivateOrTailscaleCandidate(candidate)
      void probeServerPing(candidate, expectedHostId, PING_PROBE_TIMEOUT_MS, controller.signal).then(
        (res) => {
          if (settled) return
          remaining -= 1
          if (candidateIsLan) pendingLan -= 1

          if (res) {
            if (res.isLan || pendingLan <= 0) {
              finish(res)
              return
            }
            if (!fallbackWanWinner) {
              fallbackWanWinner = res
              graceTimer = setTimeout(() => {
                finish(fallbackWanWinner)
              }, LAN_PREFERENCE_WINDOW_MS)
            }
          } else if (fallbackWanWinner && pendingLan <= 0) {
            finish(fallbackWanWinner)
            return
          }

          if (remaining <= 0) {
            finish(fallbackWanWinner)
          }
        },
      )
    }
  })

  if (winner) {
    raceWinnerCache.set(cacheKey, {
      ...winner,
      expiresAt: Date.now() + RACE_WINNER_TTL_MS,
    })
    if (options?.applyContext) {
      setActiveAppServerContext({ baseUrl: winner.winnerUrl })
    }
  }

  return winner
}

export function setActiveAppServerContext(options: {
  baseUrl?: string | null
  token?: string | null
}): void {
  if (options.baseUrl !== undefined) {
    activeAppServerBaseUrl = (options.baseUrl ?? '').trim().replace(/\/+$/, '')
  }
  if (options.token !== undefined) {
    const trimmed = options.token?.trim() ?? ''
    activeBearerToken = trimmed.length > 0 ? trimmed : null
  }
}

export function getActiveAppServerBaseUrl(): string {
  return activeAppServerBaseUrl
}

export function getActiveAuthToken(): string | null {
  return activeBearerToken
}

export function getActiveAuthHeader(): Record<string, string> {
  return activeBearerToken ? { Authorization: `Bearer ${activeBearerToken}` } : {}
}

export function resolveAppApiUrl(path: string): string {
  if (!path) return activeAppServerBaseUrl || ''
  if (path.startsWith('//')) return ''
  if (/^https?:\/\//i.test(path) || path.startsWith('data:') || path.startsWith('blob:')) {
    return path
  }
  const normalizedPath = path.startsWith('/') ? path : `/${path}`
  return activeAppServerBaseUrl ? `${activeAppServerBaseUrl}${normalizedPath}` : normalizedPath
}

async function fetchWithTimeout(
  input: string,
  init: RequestInit = {},
  timeoutMs = APP_HOST_TIMEOUT_MS,
): Promise<Response> {
  const controller = new AbortController()
  const timer = setTimeout(() => controller.abort(), timeoutMs)
  const upstreamSignal = init.signal
  const onUpstreamAbort = () => controller.abort()
  if (upstreamSignal) {
    if (upstreamSignal.aborted) {
      controller.abort()
    } else {
      upstreamSignal.addEventListener('abort', onUpstreamAbort, { once: true })
    }
  }
  try {
    return await fetch(input, {
      ...init,
      signal: controller.signal,
    })
  } finally {
    clearTimeout(timer)
    upstreamSignal?.removeEventListener('abort', onUpstreamAbort)
  }
}

async function requestAppJson<T>(
  path: string,
  init: RequestInit = {},
  timeoutMs = APP_HOST_TIMEOUT_MS,
): Promise<T> {
  const headers = new Headers(init.headers)
  headers.set('Accept', 'application/json')
  headers.set('X-XMedia-App', 'standalone')
  if (standaloneLaunchToken && !headers.has('X-XMedia-Launch-Token')) {
    headers.set('X-XMedia-Launch-Token', standaloneLaunchToken)
  }
  if (init.body && !headers.has('Content-Type')) {
    headers.set('Content-Type', 'application/json')
  }

  const res = await fetchWithTimeout(
    `/_app${path}`,
    {
      ...init,
      headers,
      cache: 'no-store',
    },
    timeoutMs,
  )

  if (!res.ok) {
    let message = res.statusText || `HTTP ${res.status}`
    let code: string | undefined
    if (isJsonResponse(res)) {
      try {
        const data = (await res.json()) as {
          error?: { code?: string; message?: string } | string
          message?: string
        }
        if (typeof data.error === 'string' && data.error) {
          message = data.error
        } else if (data.error && typeof data.error === 'object') {
          if (data.error.code) code = data.error.code
          if (data.error.message) message = data.error.message
        } else if (typeof data.message === 'string' && data.message) {
          message = data.message
        }
      } catch {
        // ignore invalid error body
      }
    }
    throw new AppHostApiError(localizeApiErrorMessage(message), res.status, code)
  }
  if (res.status === 204) {
    return undefined as T
  }

  if (!isJsonResponse(res)) {
    throw new Error('Unexpected non-JSON response from standalone host')
  }

  return (await res.json()) as T
}

export async function probeAppHost(): Promise<StandaloneHealthResponse | null> {
  try {
    const probeHeaders: Record<string, string> = {
      Accept: 'application/json',
      'X-XMedia-App': 'standalone',
    }
    if (standaloneLaunchToken) {
      probeHeaders['X-XMedia-Launch-Token'] = standaloneLaunchToken
    }
    const res = await fetchWithTimeout(
      '/_app/health',
      {
        method: 'GET',
        headers: probeHeaders,
        cache: 'no-store',
      },
      5_000,
    )
    if (!res.ok || !isJsonResponse(res)) {
      return null
    }
    const data = (await res.json()) as Partial<StandaloneHealthResponse> | null
    if (!data || typeof data !== 'object' || data.mode !== 'standalone') {
      return null
    }
    if (data.safe_area) {
      applyHostSafeAreaInsets(data.safe_area)
    }
    if (Array.isArray(data.system_fonts) && data.system_fonts.length > 0) {
      setHostSystemFonts(data.system_fonts)
    }
    return {
      mode: 'standalone',
      version: typeof data.version === 'string' ? data.version : '',
      platform: typeof data.platform === 'string' ? data.platform : '',
      onboarding_completed:
        typeof data.onboarding_completed === 'boolean' ? data.onboarding_completed : true,
      storage_dir: typeof data.storage_dir === 'string' && data.storage_dir.trim() ? data.storage_dir : null,
      default_storage_dir:
        typeof data.default_storage_dir === 'string' ? data.default_storage_dir : '',
      repository_count:
        typeof data.repository_count === 'number' ? data.repository_count : 0,
      enabled_modules: Array.isArray(data.enabled_modules)
        ? data.enabled_modules
        : ['book', 'comic', 'music', 'video'],
      safe_area: data.safe_area ?? null,
      system_fonts: Array.isArray(data.system_fonts) ? data.system_fonts : [],
    }
  } catch {
    return null
  }
}

export const appHostApi = {
  probe: probeAppHost,

  syncAppearance: async (dark: boolean): Promise<StandaloneAppearanceResponse> => {
    const res = await requestAppJson<StandaloneAppearanceResponse>('/appearance', {
      method: 'PUT',
      body: JSON.stringify({ dark }),
    })
    if (res?.safe_area) {
      applyHostSafeAreaInsets(res.safe_area)
    }
    if (Array.isArray(res?.system_fonts) && res.system_fonts.length > 0) {
      setHostSystemFonts(res.system_fonts)
    }
    return res
  },

  setFullscreen: async (
    fullscreen: boolean,
    orientation: 'landscape' | 'portrait' | 'auto' = fullscreen ? 'landscape' : 'auto',
  ): Promise<StandaloneFullscreenResponse | null> => {
    try {
      const res = await requestAppJson<StandaloneFullscreenResponse>('/fullscreen', {
        method: 'PUT',
        body: JSON.stringify({ fullscreen, orientation }),
      })
      if (res?.safe_area) {
        applyHostSafeAreaInsets(res.safe_area)
      }
      return res
    } catch {
      return null
    }
  },

  syncMediaSession: async (payload: {
    active?: boolean
    playing: boolean
    title?: string
    artist?: string
    album?: string
    duration_ms?: number
    position_ms?: number
    playback_rate?: number
    artwork_url?: string
  }): Promise<void> => {
    try {
      await requestAppJson<{ ok: boolean }>('/media-session', {
        method: 'PUT',
        body: JSON.stringify({
          active: payload.active ?? payload.playing,
          playing: payload.playing,
          title: payload.title ?? '',
          artist: payload.artist ?? '',
          album: payload.album ?? '',
          duration_ms: Math.max(0, Math.round(payload.duration_ms ?? 0)),
          position_ms: Math.max(0, Math.round(payload.position_ms ?? 0)),
          playback_rate:
            typeof payload.playback_rate === 'number' &&
            Number.isFinite(payload.playback_rate) &&
            payload.playback_rate > 0
              ? payload.playback_rate
              : 1,
          artwork_url: payload.artwork_url ?? '',
        }),
      })
    } catch {
      // Best-effort standalone host notification
    }
  },

  setAppIcon: (icon: string) =>
    requestAppJson<{ icon: string }>('/icon', {
      method: 'PUT',
      body: JSON.stringify({ icon }),
    }),

  fetchAutoSession: () => requestAppJson<AuthSessionDto>('/auto-session', { method: 'POST' }),

  listRepositories: () =>
    requestAppJson<RepositoriesListResponse>('/repositories', { method: 'GET' }),

  createRepository: (payload: CreateRepositoryPayload) =>
    requestAppJson<RepositoryMutationResponse>('/repositories', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  updateRepository: (id: string, payload: UpdateRepositoryPayload) =>
    requestAppJson<RepositoryMutationResponse>(
      `/repositories/${encodeURIComponent(id)}`,
      {
        method: 'PUT',
        body: JSON.stringify(payload),
      },
    ),

  deleteRepository: (id: string) =>
    requestAppJson<RepositoriesListResponse>(
      `/repositories/${encodeURIComponent(id)}`,
      { method: 'DELETE' },
    ),

  testRepository: (payload: TestRepositoryPayload) =>
    requestAppJson<TestRepositoryResponse>('/repositories/test', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  browseOpds: (id: string, params?: { url?: string; q?: string }) => {
    const query = new URLSearchParams()
    if (params?.url) query.set('url', params.url)
    if (params?.q) query.set('q', params.q)
    const qs = query.toString()
    return requestAppJson<OpdsFeedDto>(
      `/opds/${encodeURIComponent(id)}/browse${qs ? `?${qs}` : ''}`,
      { method: 'GET' },
    )
  },

  importOpdsEntry: (id: string, payload: OpdsImportPayload) =>
    requestAppJson<OpdsImportResponse>(`/opds/${encodeURIComponent(id)}/import`, {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  listSubsonicAlbums: (
    id: string,
    params?: { type?: SubsonicAlbumListType; size?: number; offset?: number },
  ) => {
    const query = new URLSearchParams()
    query.set('type', params?.type ?? 'newest')
    query.set('size', String(params?.size ?? 30))
    query.set('offset', String(params?.offset ?? 0))
    return requestAppJson<SubsonicAlbumsResponse>(
      `/subsonic/${encodeURIComponent(id)}/albums?${query.toString()}`,
      { method: 'GET' },
    )
  },

  getSubsonicAlbum: (id: string, albumId: string) =>
    requestAppJson<SubsonicAlbumDetailResponse>(
      `/subsonic/${encodeURIComponent(id)}/albums/${encodeURIComponent(albumId)}`,
      { method: 'GET' },
    ),

  searchSubsonic: (id: string, q: string) => {
    const query = new URLSearchParams({ q })
    return requestAppJson<SubsonicSearchResponse>(
      `/subsonic/${encodeURIComponent(id)}/search?${query.toString()}`,
      { method: 'GET' },
    )
  },

  importSubsonicSong: (id: string, songId: string, filename?: string) =>
    requestAppJson<SubsonicImportResponse>(
      `/subsonic/${encodeURIComponent(id)}/import/${encodeURIComponent(songId)}`,
      {
        method: 'POST',
        body: JSON.stringify(filename ? { filename } : {}),
      },
    ),

  listJellyfinItems: (
    id: string,
    params?: { kind?: 'all' | 'movie' | 'series'; q?: string; limit?: number; offset?: number },
  ) => {
    const query = new URLSearchParams()
    if (params?.kind && params.kind !== 'all') query.set('kind', params.kind)
    if (params?.q) query.set('q', params.q)
    query.set('limit', String(params?.limit ?? 48))
    query.set('offset', String(params?.offset ?? 0))
    return requestAppJson<JellyfinItemsResponseDto>(
      `/jellyfin/${encodeURIComponent(id)}/items?${query.toString()}`,
      { method: 'GET' },
    )
  },

  getJellyfinShow: (id: string, showId: string) =>
    requestAppJson<JellyfinShowDetailDto>(
      `/jellyfin/${encodeURIComponent(id)}/shows/${encodeURIComponent(showId)}`,
      { method: 'GET' },
    ),

  getSyncStatus: () => requestAppJson<AppSyncStatusDto>('/sync/status', { method: 'GET' }),

  updateSyncConfig: (payload: UpdateAppSyncConfigPayload) =>
    requestAppJson<AppSyncStatusDto>('/sync/config', {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),

  clearSyncConfig: () => requestAppJson<AppSyncStatusDto>('/sync/config', { method: 'DELETE' }),

  testSyncConfig: (payload: TestAppSyncConfigPayload) =>
    requestAppJson<TestAppSyncResultDto>('/sync/test', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  triggerSyncNow: () => requestAppJson<AppSyncRunResultDto>('/sync/now', { method: 'POST' }),

  pushMediaToSync: (targets: PushMediaTargetInput[]) =>
    requestAppJson<PushMediaResultDto>(
      '/sync/push-media',
      {
        method: 'POST',
        body: JSON.stringify({ targets }),
      },
      APP_MEDIA_PUSH_TIMEOUT_MS,
    ),

  getOnboarding: () =>
    requestAppJson<AppOnboardingResponse>('/onboarding', { method: 'GET' }),

  completeOnboarding: (payload?: { storage_dir?: string | null }) =>
    requestAppJson<AppOnboardingResponse>('/onboarding/complete', {
      method: 'POST',
      body: JSON.stringify(payload ?? {}),
    }),

  getPermissions: () =>
    requestAppJson<AppPermissionsStatusDto>('/permissions', { method: 'GET' }),

  requestPermission: (permission: 'storage' | 'notifications') =>
    requestAppJson<RequestPermissionResponse>('/permissions/request', {
      method: 'POST',
      body: JSON.stringify({ permission }),
    }),

  getStorageConfig: () =>
    requestAppJson<AppStorageConfigResponse>('/storage', { method: 'GET' }),

  updateStorageConfig: (storageDir: string | null) =>
    requestAppJson<AppStorageConfigResponse>('/storage', {
      method: 'PUT',
      body: JSON.stringify({ storage_dir: storageDir }),
    }),

  pickStorageDirectory: () =>
    requestAppJson<DirectoryPickerResultDto>('/storage/pick', { method: 'POST' }),

  pollStorageDirectoryPick: () =>
    requestAppJson<DirectoryPickerResultDto>('/storage/pick/result', { method: 'GET' }),

  listIncomingFiles: () =>
    requestAppJson<IncomingFilesListResponse>('/incoming-files', { method: 'GET' }),

  importIncomingFile: (id: string, kind?: MediaKind) =>
    requestAppJson<ImportIncomingFileResponse>('/incoming-files/import', {
      method: 'POST',
      body: JSON.stringify(kind ? { id, kind } : { id }),
    }),

  dismissIncomingFile: (id: string) =>
    requestAppJson<DismissIncomingFileResponse>(
      `/incoming-files/${encodeURIComponent(id)}`,
      { method: 'DELETE' },
    ),
}
