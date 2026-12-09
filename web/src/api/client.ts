import {
  getActiveAppServerBaseUrl,
  getActiveAuthHeader,
  getActiveAuthToken,
  resolveAppApiUrl,
} from '@/api/appHost'
import { localizeApiErrorMessage } from '@/i18n/apiErrors'
import type {
  AuthSessionDto,
  BackupSnapshotDto,
  BackupStatusDto,
  CoreLibraryDto,
  CoreLibrarySettingsDto,
  HostAddressesResponseDto,
  MediaKind,
  PairTicketDto,
  PingResponseDto,
  SystemCapabilitiesDto,
  SystemOverviewDto,
  UserDto,
  UserPreferences,
  UserRole,
} from '@/types/api'

const LEGACY_TOKEN_STORAGE_KEY = 'xmedia.jwt'

function clearLegacyStoredToken(): void {
  try {
    localStorage.removeItem(LEGACY_TOKEN_STORAGE_KEY)
  } catch {
    // ignore storage errors
  }
}

clearLegacyStoredToken()

let unauthorizedHandler: (() => void) | null = null

export function setUnauthorizedHandler(handler: () => void): void {
  unauthorizedHandler = handler
}

export function notifyUnauthorized(): void {
  unauthorizedHandler?.()
}

function toApiV1Path(path: string): string {
  if (/^https?:\/\//i.test(path) || path.startsWith('/api/') || path.startsWith('/_app/')) {
    return path
  }
  return `/api/v1${path.startsWith('/') ? path : `/${path}`}`
}

export function withAuthToken(rawUrl: string | null | undefined): string {
  if (!rawUrl) return ''
  const trimmed = rawUrl.trim()
  if (!trimmed || trimmed.startsWith('//')) return ''
  if (/^(data|blob):/i.test(trimmed)) return trimmed

  const resolved = trimmed.startsWith('/') ? resolveAppApiUrl(trimmed) : trimmed
  const activeBase = getActiveAppServerBaseUrl()
  const token = getActiveAuthToken()
  if (!token || !activeBase || /[?&]token=/.test(resolved)) {
    return resolved
  }

  try {
    const baseParsed = new URL(activeBase)
    const targetParsed = new URL(resolved, baseParsed.origin)
    if (targetParsed.origin !== baseParsed.origin) {
      return resolved
    }
    if (!targetParsed.pathname.startsWith('/api/') && !targetParsed.pathname.startsWith('/_app/')) {
      return resolved
    }
    targetParsed.searchParams.set('token', token)
    return targetParsed.toString()
  } catch {
    return resolved
  }
}

export function postKeepaliveJson(
  path: string,
  body: unknown,
  method: 'POST' | 'PUT' | 'PATCH' = 'POST',
): void {
  try {
    const url = resolveAppApiUrl(toApiV1Path(path))
    void fetch(url, {
      method,
      credentials: 'include',
      headers: {
        'Content-Type': 'application/json',
        ...getActiveAuthHeader(),
      },
      body: JSON.stringify(body),
      keepalive: true,
    })
  } catch {
    // ignore unload errors
  }
}

export class ApiRequestError extends Error {
  status: number
  code: string

  constructor(status: number, code: string, message: string) {
    super(message)
    this.status = status
    this.code = code
  }
}

async function sendApiRequest(
  path: string,
  init: RequestInit = {},
  suppressAuthRedirect = false,
): Promise<Response> {
  const headers = new Headers(init.headers)
  const activeAuth = getActiveAuthHeader()
  if (activeAuth.Authorization && !headers.has('Authorization')) {
    headers.set('Authorization', activeAuth.Authorization)
  }
  if (init.body && !(init.body instanceof FormData) && !headers.has('Content-Type')) {
    headers.set('Content-Type', 'application/json')
  }

  const res = await fetch(resolveAppApiUrl(toApiV1Path(path)), {
    ...init,
    headers,
    credentials: 'include',
  })

  if (!res.ok) {
    let code = 'http_error'
    let message = res.statusText || `HTTP ${res.status}`
    try {
      const contentType = res.headers.get('content-type') ?? ''
      if (contentType.includes('application/json')) {
        const data = (await res.json()) as {
          error?: { code?: string; message?: string } | string
          code?: string
        }
        if (typeof data.error === 'string') {
          message = data.error
        } else if (data.error) {
          if (data.error.code) code = data.error.code
          if (data.error.message) message = data.error.message
        }
        if (data.code) code = data.code
      }
    } catch {
      // ignore non-json body
    }

    if (
      res.status === 401 &&
      !suppressAuthRedirect &&
      path !== '/auth/login' &&
      path !== '/auth/pair-redeem' &&
      path !== '/auth/setup' &&
      path !== '/auth/password'
    ) {
      unauthorizedHandler?.()
    }

    throw new ApiRequestError(res.status, code, localizeApiErrorMessage(message))
  }

  return res
}

export async function requestText(
  path: string,
  init: RequestInit = {},
  suppressAuthRedirect = false,
): Promise<string> {
  const res = await sendApiRequest(path, init, suppressAuthRedirect)
  if (res.status === 204) return ''
  return res.text()
}

export async function requestJson<T>(
  path: string,
  init: RequestInit = {},
  suppressAuthRedirect = false,
): Promise<T> {
  const res = await sendApiRequest(path, init, suppressAuthRedirect)

  if (res.status === 204) {
    return undefined as T
  }

  const text = await res.text()
  if (!text.trim()) {
    return undefined as T
  }
  const contentType = res.headers.get('content-type') ?? ''
  if (contentType && !contentType.includes('json')) {
    throw new ApiRequestError(
      res.status,
      'invalid_response',
      localizeApiErrorMessage('Expected JSON response from server'),
    )
  }
  try {
    return JSON.parse(text) as T
  } catch {
    throw new ApiRequestError(
      res.status,
      'invalid_json',
      localizeApiErrorMessage('Malformed JSON response from server'),
    )
  }
}

export const api = {
  ping: () => requestJson<PingResponseDto>('/ping', {}, true),
  hostAddresses: () => requestJson<HostAddressesResponseDto>('/host/addresses'),
  capabilities: () => requestJson<SystemCapabilitiesDto>('/system/capabilities', {}, true),
  systemOverview: () => requestJson<SystemOverviewDto>('/system/overview'),

  setupStatus: () => requestJson<{ needs_setup: boolean }>('/auth/setup-status', {}, true),
  setupAdmin: (payload: { username: string; display_name?: string; password: string }) =>
    requestJson<AuthSessionDto>(
      '/auth/setup',
      {
        method: 'POST',
        body: JSON.stringify(payload),
      },
      true,
    ),
  login: (payload: { username: string; password: string }) =>
    requestJson<AuthSessionDto>(
      '/auth/login',
      { method: 'POST', body: JSON.stringify(payload) },
      true,
    ),
  createPairTicket: () =>
    requestJson<PairTicketDto>('/auth/pair-ticket', {
      method: 'POST',
    }),
  redeemPairTicket: (ticket: string) =>
    requestJson<AuthSessionDto>(
      '/auth/pair-redeem',
      {
        method: 'POST',
        body: JSON.stringify({ ticket }),
      },
      true,
    ),
  logout: () => requestJson<{ ok: boolean }>('/auth/logout', { method: 'POST' }, true),
  me: () => requestJson<UserDto>('/auth/me', {}, true),
  updatePreferences: (prefs: UserPreferences) =>
    requestJson<UserDto>('/auth/preferences', {
      method: 'PUT',
      body: JSON.stringify(prefs),
    }),
  changePassword: (payload: { current_password: string; new_password: string }) =>
    requestJson<AuthSessionDto>(
      '/auth/password',
      { method: 'POST', body: JSON.stringify(payload) },
      true,
    ),
  rotateApiKey: () => requestJson<UserDto>('/auth/rotate-api-key', { method: 'POST' }),

  listUsers: () => requestJson<UserDto[]>('/users'),
  createUser: (payload: {
    username: string
    display_name?: string
    password: string
    role: UserRole
  }) => requestJson<UserDto>('/users', { method: 'POST', body: JSON.stringify(payload) }),
  updateUser: (
    id: string,
    payload: { display_name?: string; role?: UserRole; is_active?: boolean; password?: string },
  ) =>
    requestJson<UserDto>(`/users/${encodeURIComponent(id)}`, {
      method: 'PATCH',
      body: JSON.stringify(payload),
    }),
  deleteUser: (id: string) =>
    requestJson<{ ok: boolean }>(`/users/${encodeURIComponent(id)}`, { method: 'DELETE' }),

  listLibraries: (mediaKind?: MediaKind) =>
    requestJson<CoreLibraryDto[]>(
      mediaKind ? `/libraries?media_kind=${mediaKind}` : '/libraries',
    ),
  createLibrary: (payload: {
    name: string
    media_kind: MediaKind
    root_path: string
    localized_names?: Record<string, string>
  }) =>
    requestJson<CoreLibraryDto>('/libraries', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  renameLibrary: (id: string, name: string, localized_names?: Record<string, string>) =>
    requestJson<CoreLibraryDto>(`/libraries/${encodeURIComponent(id)}`, {
      method: 'PATCH',
      body: JSON.stringify(
        localized_names !== undefined ? { name, localized_names } : { name },
      ),
    }),
  updateLibrary: (
    id: string,
    payload: {
      name?: string
      localized_names?: Record<string, string>
      settings?: CoreLibrarySettingsDto
    },
  ) =>
    requestJson<CoreLibraryDto>(`/libraries/${encodeURIComponent(id)}`, {
      method: 'PATCH',
      body: JSON.stringify(payload),
    }),
  scanLibrary: (id: string) =>
    requestJson<CoreLibraryDto>(`/libraries/${encodeURIComponent(id)}/scan`, {
      method: 'POST',
    }),
  deleteLibrary: (id: string) =>
    requestJson<{ ok: boolean }>(`/libraries/${encodeURIComponent(id)}`, {
      method: 'DELETE',
    }),

  listSystemBackups: () => requestJson<BackupStatusDto>('/system/backups'),
  createSystemBackup: () =>
    requestJson<BackupSnapshotDto>('/system/backups', {
      method: 'POST',
    }),
  stageSystemBackupRestore: (filename: string) =>
    requestJson<BackupStatusDto>(`/system/backups/${encodeURIComponent(filename)}/restore`, {
      method: 'POST',
    }),
  cancelSystemBackupRestore: () =>
    requestJson<BackupStatusDto>('/system/backups-restore', {
      method: 'DELETE',
    }),
  deleteSystemBackup: (filename: string) =>
    requestJson<BackupStatusDto>(`/system/backups/${encodeURIComponent(filename)}`, {
      method: 'DELETE',
    }),
  systemBackupDownloadUrl: (filename: string) =>
    withAuthToken(`/api/v1/system/backups/${encodeURIComponent(filename)}/download`),
}
