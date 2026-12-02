import { onScopeDispose, ref } from 'vue'
import { defineStore } from 'pinia'
import { api, postKeepaliveJson } from '@/api/client'
import {
  applySchemeToPrefs,
  cloneToolbarConfig,
  createStarterReaderSchemes,
  DEFAULT_READER_TOOLBAR,
  extractSchemeStyleFromPrefs,
  generateSchemeId,
  normalizeReaderScheme,
  normalizeToolbarConfig,
  parseImportedReaderSchemes,
} from '@/domains/book/readerSchemes'
import { isMediaKind } from '@/sources/routes'
import { useAuthStore } from '@/stores/auth'
import { useSnackbarStore } from '@/stores/snackbar'
import { resolveStoredAppIcon } from '@/theme/appIcons'
import { normalizeStoredUiFont, onCustomFontDeleted } from '@/theme/customFonts'
import { normalizeThemeMode, resolveSeedColor } from '@/theme/shadcn'
import {
  PREFS_STORAGE_KEY,
  readStoredPreferencesRaw,
  type VisualPreferencesSnapshot,
} from '@/theme/preferencesStorage'
import type {
  ComicReaderPreferences,
  LocaleCode,
  PlaybackPreferences,
  ReaderPreferences,
  ReaderScheme,
  UserPreferences,
  VideoPlaybackPreferences,
} from '@/types/api'

export { PREFS_STORAGE_KEY, readStoredPreferencesRaw, type VisualPreferencesSnapshot }

const BASE_BOOK_STYLE_DEFAULTS = {
  font_family: 'system-ui',
  font_size: 17,
  font_weight: 400,
  line_height: 1.7,
  margin_px: 36,
  margin_top_px: 24,
  margin_bottom_px: 24,
  margin_left_px: 36,
  margin_right_px: 36,
  paragraph_indent_em: 2.0,
  letter_spacing_em: 0,
  paragraph_spacing_px: 16,
  chapter_spacing_px: 28,
  text_align: 'justify' as const,
  text_color: null,
  bg_color: null,
  flow: 'paginated' as const,
  chapter_align: 'left' as const,
  chapter_font_size: 22,
  chapter_show_volume: true,
  toolbar: cloneToolbarConfig(DEFAULT_READER_TOOLBAR),
}

export const DEFAULT_BOOK_PREFS: ReaderPreferences = {
  ...BASE_BOOK_STYLE_DEFAULTS,
  toolbar: cloneToolbarConfig(DEFAULT_READER_TOOLBAR),
  active_scheme_id: 'scheme-default',
  schemes: createStarterReaderSchemes(BASE_BOOK_STYLE_DEFAULTS),
  cache_concurrency: 4,
  cache_interval_ms: 40,
  pdf_scale: 1.25,
}

function mergeReaderPrefs(raw?: Partial<ReaderPreferences> | null): ReaderPreferences {
  if (!raw) {
    return {
      ...DEFAULT_BOOK_PREFS,
      toolbar: cloneToolbarConfig(DEFAULT_READER_TOOLBAR),
      schemes: createStarterReaderSchemes(BASE_BOOK_STYLE_DEFAULTS),
    }
  }
  const fallbackSideMargin =
    typeof raw.margin_px === 'number' && Number.isFinite(raw.margin_px)
      ? raw.margin_px
      : DEFAULT_BOOK_PREFS.margin_px
  const toolbar = normalizeToolbarConfig(raw.toolbar)
  const mergedBase: ReaderPreferences = {
    ...DEFAULT_BOOK_PREFS,
    ...raw,
    font_weight:
      typeof raw.font_weight === 'number' && Number.isFinite(raw.font_weight)
        ? Math.min(700, Math.max(300, Math.round(raw.font_weight)))
        : DEFAULT_BOOK_PREFS.font_weight,
    margin_left_px:
      typeof raw.margin_left_px === 'number' && Number.isFinite(raw.margin_left_px)
        ? raw.margin_left_px
        : fallbackSideMargin,
    margin_right_px:
      typeof raw.margin_right_px === 'number' && Number.isFinite(raw.margin_right_px)
        ? raw.margin_right_px
        : fallbackSideMargin,
    chapter_spacing_px:
      typeof raw.chapter_spacing_px === 'number' && Number.isFinite(raw.chapter_spacing_px)
        ? Math.min(120, Math.max(0, Math.round(raw.chapter_spacing_px)))
        : DEFAULT_BOOK_PREFS.chapter_spacing_px,
    text_align: raw.text_align === 'left' ? 'left' : 'justify',
    chapter_align:
      raw.chapter_align === 'center' || raw.chapter_align === 'right'
        ? raw.chapter_align
        : 'left',
    chapter_font_size:
      typeof raw.chapter_font_size === 'number' && Number.isFinite(raw.chapter_font_size)
        ? Math.min(56, Math.max(12, Math.round(raw.chapter_font_size)))
        : DEFAULT_BOOK_PREFS.chapter_font_size,
    chapter_show_volume: raw.chapter_show_volume !== false,
    toolbar,
    cache_concurrency:
      typeof raw.cache_concurrency === 'number' && Number.isFinite(raw.cache_concurrency)
        ? Math.min(16, Math.max(1, Math.round(raw.cache_concurrency)))
        : DEFAULT_BOOK_PREFS.cache_concurrency,
    cache_interval_ms:
      typeof raw.cache_interval_ms === 'number' && Number.isFinite(raw.cache_interval_ms)
        ? Math.min(10_000, Math.max(0, Math.round(raw.cache_interval_ms)))
        : DEFAULT_BOOK_PREFS.cache_interval_ms,
  }

  const currentStyle = extractSchemeStyleFromPrefs(mergedBase)
  let schemes: ReaderScheme[] = []
  if (Array.isArray(raw.schemes) && raw.schemes.length > 0) {
    const seen = new Set<string>()
    for (const item of raw.schemes) {
      if (!item || typeof item !== 'object') continue
      const norm = normalizeReaderScheme(item, currentStyle)
      if (norm && !seen.has(norm.id)) {
        seen.add(norm.id)
        schemes.push(norm)
        if (schemes.length >= 32) break
      }
    }
  }
  if (schemes.length === 0) {
    schemes = createStarterReaderSchemes(currentStyle)
  }

  const activeId =
    typeof raw.active_scheme_id === 'string' &&
    schemes.some((s) => s.id === raw.active_scheme_id)
      ? raw.active_scheme_id
      : schemes[0]!.id

  return {
    ...mergedBase,
    active_scheme_id: activeId,
    schemes,
  }
}

export const DEFAULT_COMIC_PREFS: ComicReaderPreferences = {
  default_reader_mode: 'rtl_double',
  default_fit_mode: 'fit_height',
  offset_cover_page: true,
  dim_images_in_dark: false,
  preload_pages: 3,
  webtoon_width: 920,
  tap_zone_preset: 'standard',
  canvas_theme: 'theme',
  show_page_badge: true,
}

export const DEFAULT_MUSIC_PREFS: PlaybackPreferences = {
  transcode_profile: 'raw',
  volume: 0.85,
  muted: false,
  play_mode: 'sequence',
}

export const DEFAULT_VIDEO_PREFS: VideoPlaybackPreferences = {
  default_quality: 'auto',
  preferred_audio_lang: null,
  preferred_subtitle_lang: null,
  autoplay_next: true,
  playback_rate: 1.0,
}

function fallbackVisualSnapshot(): VisualPreferencesSnapshot {
  const parsed = readStoredPreferencesRaw()
  return {
    theme_mode: normalizeThemeMode(parsed.theme_mode),
    seed_color: resolveSeedColor(parsed.seed_color),
    app_icon: resolveStoredAppIcon(parsed.app_icon),
    ui_font: normalizeStoredUiFont(parsed.ui_font),
    locale: (parsed.locale ?? (localStorage.getItem('xmedia.locale') as LocaleCode | null)) || 'zh-CN',
    active_domain: isMediaKind(parsed.active_domain) ? parsed.active_domain : null,
    show_sidebar_labels: parsed.show_sidebar_labels !== false,
    show_nav_labels: parsed.show_nav_labels !== false,
  }
}

export const usePreferencesStore = defineStore('preferences', () => {
  const stored = readStoredPreferencesRaw()

  const reader = ref<ReaderPreferences>(mergeReaderPrefs(stored.book))
  const comic = ref<ComicReaderPreferences>({ ...DEFAULT_COMIC_PREFS, ...(stored.comic ?? {}) })
  const playback = ref<PlaybackPreferences>({ ...DEFAULT_MUSIC_PREFS, ...(stored.music ?? {}) })
  const video = ref<VideoPlaybackPreferences>({ ...DEFAULT_VIDEO_PREFS, ...(stored.video ?? {}) })

  let visualProvider: (() => VisualPreferencesSnapshot) | null = null
  let syncTimer: ReturnType<typeof setTimeout> | null = null
  let inflightSync: Promise<void> | null = null
  let sessionEpoch = 0
  let dirtyPendingSync = false
  let syncSeq = 0

  function registerVisualProvider(fn: () => VisualPreferencesSnapshot): void {
    visualProvider = fn
  }

  function toUserPreferences(): UserPreferences {
    const visual = visualProvider ? visualProvider() : fallbackVisualSnapshot()
    return {
      ...visual,
      book: { ...reader.value },
      comic: { ...comic.value },
      music: { ...playback.value },
      video: { ...video.value },
    }
  }

  function persistLocal(): void {
    try {
      localStorage.setItem(PREFS_STORAGE_KEY, JSON.stringify(toUserPreferences()))
    } catch {
      // ignore storage quota/privacy errors
    }
  }

  function clearPendingSync(): void {
    if (syncTimer) {
      clearTimeout(syncTimer)
      syncTimer = null
    }
    dirtyPendingSync = false
  }

  async function syncToServerNow(notifyOnError = false): Promise<void> {
    const authStore = useAuthStore()
    if (!authStore.isAuthenticated) return
    clearPendingSync()
    const epoch = sessionEpoch
    const seq = ++syncSeq
    const snapshot = toUserPreferences()
    const req = api
      .updatePreferences(snapshot)
      .then((updatedUser) => {
        if (epoch !== sessionEpoch || seq !== syncSeq) return
        if (authStore.user && authStore.user.id === updatedUser.id) {
          authStore.user = updatedUser
        }
      })
      .catch((err: unknown) => {
        if (epoch !== sessionEpoch) return
        if (notifyOnError) {
          const msg = err instanceof Error ? err.message : String(err)
          useSnackbarStore().show({ message: msg, tone: 'error' })
        }
      })
      .finally(() => {
        if (inflightSync === req) {
          inflightSync = null
        }
      })
    inflightSync = req
    await req
  }

  function scheduleServerSync(options?: { immediate?: boolean; notifyOnError?: boolean }): void {
    if (!useAuthStore().isAuthenticated) return
    if (options?.immediate) {
      void syncToServerNow(options.notifyOnError ?? false)
      return
    }
    if (syncTimer) clearTimeout(syncTimer)
    dirtyPendingSync = true
    const epoch = sessionEpoch
    const notify = options?.notifyOnError ?? false
    syncTimer = setTimeout(() => {
      syncTimer = null
      if (epoch !== sessionEpoch || !useAuthStore().isAuthenticated) {
        dirtyPendingSync = false
        return
      }
      void syncToServerNow(notify)
    }, 450)
  }

  async function flushPendingSync(): Promise<void> {
    if (dirtyPendingSync || syncTimer) {
      await syncToServerNow(false)
      return
    }
    if (inflightSync) {
      await inflightSync
    }
  }

  function flushSyncOnPageHide(): void {
    if (!dirtyPendingSync || !useAuthStore().isAuthenticated) return
    clearPendingSync()
    postKeepaliveJson('/auth/preferences', toUserPreferences(), 'PUT')
  }

  if (typeof window !== 'undefined') {
    window.addEventListener('pagehide', flushSyncOnPageHide)
    onScopeDispose(() => {
      window.removeEventListener('pagehide', flushSyncOnPageHide)
    })
  }

  function persistAndSync(options?: { immediate?: boolean; notifyOnError?: boolean }): void {
    persistLocal()
    scheduleServerSync(options)
  }

  function hydrateDomainPreferences(prefs: UserPreferences): void {
    clearPendingSync()
    if (prefs.book) reader.value = mergeReaderPrefs(prefs.book)
    if (prefs.comic) comic.value = { ...DEFAULT_COMIC_PREFS, ...prefs.comic }
    if (prefs.music) playback.value = { ...DEFAULT_MUSIC_PREFS, ...prefs.music }
    if (prefs.video) video.value = { ...DEFAULT_VIDEO_PREFS, ...prefs.video }
  }

  function resetState(): void {
    sessionEpoch += 1
    clearPendingSync()
    reader.value = mergeReaderPrefs(null)
    comic.value = { ...DEFAULT_COMIC_PREFS }
    playback.value = { ...DEFAULT_MUSIC_PREFS }
    video.value = { ...DEFAULT_VIDEO_PREFS }
  }

  function updateReaderPreferences(
    patch: Partial<ReaderPreferences>,
    options?: { immediate?: boolean; notifyOnError?: boolean },
  ): void {
    const nextToolbar = patch.toolbar
      ? normalizeToolbarConfig({ ...reader.value.toolbar, ...patch.toolbar })
      : reader.value.toolbar
    const next: ReaderPreferences = {
      ...reader.value,
      ...patch,
      toolbar: nextToolbar,
    }
    if (!patch.schemes && Array.isArray(next.schemes) && next.schemes.length > 0) {
      const activeId = next.active_scheme_id ?? next.schemes[0]!.id
      const updatedStyle = extractSchemeStyleFromPrefs(next)
      next.schemes = next.schemes.map((s) =>
        s.id === activeId
          ? {
              ...s,
              ...updatedStyle,
              toolbar: cloneToolbarConfig(updatedStyle.toolbar),
            }
          : s,
      )
      next.active_scheme_id = activeId
    }
    reader.value = next
    persistAndSync(options)
  }

  function selectReaderScheme(schemeId: string): void {
    const schemes = reader.value.schemes ?? []
    const target = schemes.find((s) => s.id === schemeId)
    if (!target) return
    reader.value = applySchemeToPrefs(reader.value, target)
    persistAndSync({ immediate: true, notifyOnError: true })
  }

  function createReaderScheme(name: string): ReaderScheme | null {
    const cleanName = name.trim().slice(0, 64)
    if (!cleanName) return null
    const schemes = [...(reader.value.schemes ?? [])]
    if (schemes.length >= 32) return null
    const created: ReaderScheme = {
      id: generateSchemeId(),
      name: cleanName,
      builtin: false,
      ...extractSchemeStyleFromPrefs(reader.value),
    }
    schemes.push(created)
    reader.value = {
      ...applySchemeToPrefs(reader.value, created),
      schemes,
    }
    persistAndSync({ immediate: true, notifyOnError: true })
    return created
  }

  function duplicateReaderScheme(schemeId: string, copyName: string): ReaderScheme | null {
    const cleanName = copyName.trim().slice(0, 64)
    if (!cleanName) return null
    const schemes = [...(reader.value.schemes ?? [])]
    if (schemes.length >= 32) return null
    const src = schemes.find((s) => s.id === schemeId)
    if (!src) return null
    const cloned: ReaderScheme = {
      ...src,
      id: generateSchemeId(),
      name: cleanName,
      builtin: false,
      toolbar: cloneToolbarConfig(src.toolbar),
    }
    schemes.push(cloned)
    reader.value = {
      ...applySchemeToPrefs(reader.value, cloned),
      schemes,
    }
    persistAndSync({ immediate: true, notifyOnError: true })
    return cloned
  }

  function renameReaderScheme(schemeId: string, nextName: string): boolean {
    const cleanName = nextName.trim().slice(0, 64)
    if (!cleanName) return false
    const schemes = reader.value.schemes ?? []
    if (!schemes.some((s) => s.id === schemeId)) return false
    reader.value = {
      ...reader.value,
      schemes: schemes.map((s) => (s.id === schemeId ? { ...s, name: cleanName } : s)),
    }
    persistAndSync({ immediate: true, notifyOnError: true })
    return true
  }

  function deleteReaderScheme(schemeId: string): boolean {
    const schemes = reader.value.schemes ?? []
    if (schemes.length <= 1) return false
    const remaining = schemes.filter((s) => s.id !== schemeId)
    if (remaining.length === schemes.length) return false
    let next: ReaderPreferences = {
      ...reader.value,
      schemes: remaining,
    }
    if (reader.value.active_scheme_id === schemeId) {
      next = applySchemeToPrefs(next, remaining[0]!)
    }
    reader.value = next
    persistAndSync({ immediate: true, notifyOnError: true })
    return true
  }

  function importReaderSchemes(rawJson: string): number {
    const existing = [...(reader.value.schemes ?? [])]
    const imported = parseImportedReaderSchemes(
      rawJson,
      extractSchemeStyleFromPrefs(reader.value),
    )
    if (imported.length === 0) return 0
    const combined = [...existing, ...imported].slice(0, 32)
    const addedCount = combined.length - existing.length
    if (addedCount <= 0) return 0
    const latestImported = combined[combined.length - 1]!
    reader.value = {
      ...applySchemeToPrefs(reader.value, latestImported),
      schemes: combined,
    }
    persistAndSync({ immediate: true, notifyOnError: true })
    return addedCount
  }

  const disposeFontDeleted = onCustomFontDeleted((deletedId) => {
    const targetSpec = `font:${deletedId}`
    const activeMatched = reader.value.font_family === targetSpec
    const schemes = reader.value.schemes ?? []
    const schemeMatched = schemes.some((s) => s.font_family === targetSpec)
    if (activeMatched || schemeMatched) {
      updateReaderPreferences(
        {
          ...(activeMatched ? { font_family: 'system-ui' } : {}),
          ...(schemeMatched
            ? {
                schemes: schemes.map((s) =>
                  s.font_family === targetSpec ? { ...s, font_family: 'system-ui' } : s,
                ),
              }
            : {}),
        },
        { immediate: true },
      )
    }
  })
  onScopeDispose(disposeFontDeleted)

  function updateComicPreferences(
    patch: Partial<ComicReaderPreferences>,
    options?: { immediate?: boolean; notifyOnError?: boolean },
  ): void {
    comic.value = { ...comic.value, ...patch }
    persistAndSync(options)
  }

  function updatePlaybackPreferences(
    patch: Partial<PlaybackPreferences>,
    options?: { immediate?: boolean; notifyOnError?: boolean },
  ): void {
    playback.value = { ...playback.value, ...patch }
    persistAndSync(options)
  }

  function updateVideoPreferences(
    patch: Partial<VideoPlaybackPreferences>,
    options?: { immediate?: boolean; notifyOnError?: boolean },
  ): void {
    video.value = { ...video.value, ...patch }
    persistAndSync(options)
  }

  return {
    reader,
    comic,
    playback,
    video,
    registerVisualProvider,
    toUserPreferences,
    persistLocal,
    scheduleServerSync,
    flushPendingSync,
    persistAndSync,
    hydrateDomainPreferences,
    updateReaderPreferences,
    selectReaderScheme,
    createReaderScheme,
    duplicateReaderScheme,
    renameReaderScheme,
    deleteReaderScheme,
    importReaderSchemes,
    updateComicPreferences,
    updatePlaybackPreferences,
    updateVideoPreferences,
    resetState,
  }
})
