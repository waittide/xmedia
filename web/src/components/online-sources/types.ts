import { ref, shallowRef } from 'vue'
import type { MediaKind } from '@/types/api'

export type OnlineDomain = MediaKind

export interface PluginAuthCapsDto {
  qr_code: boolean
  otp: boolean
  password: boolean
  password_captcha?: boolean
  oauth?: boolean
  cookie: boolean
  has_profile: boolean
  has_logout: boolean
  description?: string | null
  cookie_hint?: string | null
  refreshes?: string[]
}

export interface PluginSettingOptionDto {
  label: string
  value: string
}

export interface PluginSettingFieldDto {
  key: string
  label: string
  type: 'select' | 'switch' | 'text' | 'password' | 'group' | string
  default_value?: unknown
  options?: PluginSettingOptionDto[]
  description?: string | null
  placeholder?: string | null
  footer?: string | null
  hide_when_logged_in?: boolean
  items?: PluginSettingFieldDto[]
}

export function flattenPluginSettingLeafFields(
  schema?: readonly PluginSettingFieldDto[] | null,
): PluginSettingFieldDto[] {
  if (!schema || schema.length === 0) return []
  const out: PluginSettingFieldDto[] = []
  const visit = (fields: readonly PluginSettingFieldDto[]): void => {
    for (const f of fields) {
      if (f.type === 'group') {
        if (f.items && f.items.length > 0) visit(f.items)
      } else if (f.key && f.key.trim()) {
        out.push(f)
      }
    }
  }
  visit(schema)
  return out
}

export interface PluginFilterFieldDto {
  key: string
  label: string
  type: 'select' | 'sort' | 'check' | string
  options?: PluginSettingOptionDto[]
  can_ascend?: boolean
  can_exclude?: boolean
  default_value?: unknown
}

export interface PluginExploreCategoryDto {
  id: string
  title: string
}

export interface PluginHomeSectionDto<T = unknown> {
  id?: string | null
  title: string
  subtitle?: string | null
  style: 'banner' | 'scroller' | 'list' | 'grid' | string
  cover_aspect?: string | null
  more_category_id?: string | null
  items: T[]
}

export interface PluginResolvedUrlDto {
  source_id: string
  source_name: string
  domain: OnlineDomain
  kind: 'item' | 'chapter' | 'track' | 'episode' | string
  item_url?: string | null
  item_id?: string | null
  toc_url?: string | null
  chapter_url?: string | null
  play_url?: string | null
  title?: string | null
  subtitle?: string | null
  cover_url?: string | null
}

export interface PluginProfileDto {
  logged_in: boolean
  user_id?: string | null
  nickname?: string | null
  avatar_url?: string | null
  vip_label?: string | null
  message?: string | null
}

export type PluginAuthActionPayload =
  | { action: 'status' }
  | { action: 'qr_create' }
  | { action: 'qr_poll'; key: string }
  | { action: 'otp_send'; country_code?: string; phone: string }
  | { action: 'otp_verify'; country_code?: string; phone: string; code: string }
  | { action: 'password_captcha' }
  | {
      action: 'password_login'
      username: string
      password: string
      captcha_id?: string | null
      captcha_code?: string | null
    }
  | { action: 'oauth_start'; redirect_uri?: string | null }
  | {
      action: 'oauth_exchange'
      code: string
      state?: string | null
      redirect_uri?: string | null
    }
  | { action: 'cookie_login'; cookie: string }
  | { action: 'logout' }

export interface PluginAuthActionResponseDto<S = OnlineSourceSummaryDto> {
  ok: boolean
  status?: string | null
  message?: string | null
  qr_key?: string | null
  qr_url?: string | null
  qr_image?: string | null
  captcha_id?: string | null
  captcha_image?: string | null
  oauth_url?: string | null
  oauth_state?: string | null
  cooldown_secs?: number | null
  profile?: PluginProfileDto | null
  refreshed_scopes?: string[]
  diagnostics: ExecutionDiagnostics
  source: S
}

export interface ExecutionDiagnostics {
  toasts: string[]
  logs: string[]
}

export interface OnlineSourceSummaryDto {
  id: string
  domain?: OnlineDomain
  plugin_id?: string | null
  version?: string | null
  name: string
  source_url: string
  group_name: string
  comment: string | null
  check_keyword: string | null
  enabled: boolean
  weight: number
  auth?: PluginAuthCapsDto | null
  settings_schema?: PluginSettingFieldDto[]
  filters_schema?: PluginFilterFieldDto[]
  explore_categories?: PluginExploreCategoryDto[]
  has_explore?: boolean
  has_home?: boolean
  has_url_resolver?: boolean
  has_media_modifier?: boolean
  has_comments?: boolean
  has_danmaku?: boolean
  has_danmaku_search?: boolean
  cover_aspect?: string | null
  settings_values?: Record<string, unknown>
  cookie_hosts: string[]
  last_test_ok: boolean | null
  last_test_msg: string | null
  updated_at: string
}

export interface RepoCatalogSummaryDto {
  repo_url: string
  name?: string | null
  plugin_count: number
}

export interface RepoFetchErrorDto {
  repo_url: string
  error: string
}

export interface RepoPluginEntryDto {
  id: string
  name: string
  version: string
  domain: OnlineDomain
  base_url: string
  group: string
  description?: string | null
  path: string
  download_url: string
  sha256?: string | null
  repo_url: string
  repo_name?: string | null
  installed_source_id?: string | null
  installed_version?: string | null
  has_update: boolean
}

export interface RepoCatalogResponseDto {
  repos: RepoCatalogSummaryDto[]
  plugins: RepoPluginEntryDto[]
  errors: RepoFetchErrorDto[]
}

export interface InstallRepoPluginItemPayload {
  download_url: string
  expected_sha256?: string | null
  domain?: OnlineDomain | null
}

export interface OnlineAuthRefreshEvent {
  sourceId: string
  scopes: string[]
  at: number
}

export const onlineAuthRefreshTick = ref(0)
export const lastOnlineAuthRefresh = shallowRef<OnlineAuthRefreshEvent | null>(null)

export function notifyOnlineSourceAuthChanged(
  sourceId: string,
  scopes?: readonly string[] | null,
): void {
  lastOnlineAuthRefresh.value = {
    sourceId,
    scopes: scopes && scopes.length > 0 ? [...scopes] : ['all'],
    at: Date.now(),
  }
  onlineAuthRefreshTick.value += 1
}

export function isContractAuthSupported(auth?: PluginAuthCapsDto | null): boolean {
  if (!auth) return false
  return Boolean(
    auth.qr_code ||
      auth.otp ||
      auth.password ||
      auth.password_captcha ||
      auth.oauth ||
      auth.cookie ||
      auth.has_profile ||
      auth.has_logout,
  )
}

export function hasSourceAuthOrSettings(src: OnlineSourceSummaryDto): boolean {
  return Boolean(
    isContractAuthSupported(src.auth) ||
      flattenPluginSettingLeafFields(src.settings_schema).length > 0,
  )
}

export interface ImportSourcesReportDto<S = OnlineSourceSummaryDto> {
  imported_count: number
  updated_count: number
  sources: S[]
}

export interface UpdateSourcePatch {
  enabled?: boolean
  weight?: number
  group_name?: string
  content?: string
}

export type BatchSourcesPayload =
  | { ids: string[]; action: 'enable' | 'disable' | 'delete' }
  | { ids: string[]; action: 'set_group'; group_name: string }

export interface BatchSourcesReportDto {
  affected_count: number
}

export interface SourceDebugStepDto {
  stage: string
  label: string
  ok: boolean
  elapsed_ms: number
  summary: string
  error: string | null
  diagnostics: ExecutionDiagnostics
}

export interface BaseSourceTestReportDto<M extends string = string> {
  ok: boolean
  mode: M
  keyword: string
  total_elapsed_ms: number
  result_count: number
  sample_titles: string[]
  error: string | null
  diagnostics: ExecutionDiagnostics
  steps: SourceDebugStepDto[]
}

export interface OnlineSourceManagerAdapter<
  S extends OnlineSourceSummaryDto = OnlineSourceSummaryDto,
> {
  domain: OnlineDomain
  exportFilePrefix: string
  searchRoutePath: string
  listSources: () => Promise<S[]>
  importSources: (rawSource: string | string[]) => Promise<ImportSourcesReportDto<S>>
  reorderSources: (orderedIds: string[]) => Promise<S[]>
  batchSources: (payload: BatchSourcesPayload) => Promise<BatchSourcesReportDto>
  updateSource: (id: string, patch: UpdateSourcePatch) => Promise<S>
  deleteSource: (id: string) => Promise<void>
  exportSourceUrl: (id: string) => string
  fetchSourceRaw: (id: string) => Promise<string>
  runPluginAuth: (
    id: string,
    payload: PluginAuthActionPayload,
  ) => Promise<PluginAuthActionResponseDto<S>>
  updatePluginSettings: (id: string, values: Record<string, unknown>) => Promise<S>
  listRepos?: () => Promise<{ repos: string[] }>
  updateRepos?: (repos: string[]) => Promise<{ repos: string[] }>
  fetchRepoCatalog?: (params?: {
    repo_url?: string | null
    domain?: OnlineDomain | null
  }) => Promise<RepoCatalogResponseDto>
  installRepoPlugins?: (
    items: InstallRepoPluginItemPayload[],
  ) => Promise<ImportSourcesReportDto<S>>
  resolvePluginUrl?: (
    url: string,
    sourceId?: string | null,
  ) => Promise<PluginResolvedUrlDto | null>
  buildProxyImageUrl: (
    rawUrl: string | null | undefined,
    sourceId?: string | null,
    cacheBust?: string | number | null,
  ) => string
}

export const SAFE_DATA_IMAGE_RE = /^data:image\/(png|jpeg|jpg|webp|gif|avif);base64,/i

export function isSafeHttpUrl(rawUrl: string | null | undefined): boolean {
  if (!rawUrl || !rawUrl.trim()) return false
  try {
    const parsed = new URL(rawUrl.trim())
    return parsed.protocol === 'http:' || parsed.protocol === 'https:'
  } catch {
    return false
  }
}

export function isSafeDataImageUrl(rawUrl: string | null | undefined): boolean {
  if (!rawUrl || !rawUrl.trim()) return false
  return SAFE_DATA_IMAGE_RE.test(rawUrl.trim())
}

export function extractApiError(err: unknown): string {
  return err instanceof Error ? err.message : String(err)
}
