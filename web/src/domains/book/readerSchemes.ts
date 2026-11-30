import type {
  BookProgressDisplayMode,
  ChapterProgressDisplayMode,
  ReaderHorizontalAlign,
  ReaderPreferences,
  ReaderScheme,
  ReaderTextAlign,
  ReaderToolbarConfig,
  ReaderToolbarSlotKey,
  ReaderToolbarWidget,
  ReadingFlow,
} from '@/types/api'

export interface ReaderLiveStatus {
  bookTitle: string
  volumeTitle?: string | null
  chapterTitle?: string | null
  chapterIndex?: number | null
  totalChapters?: number | null
  chapterPage?: number | null
  chapterTotalPages?: number | null
  chapterPercent?: number | null
  bookPage?: number | null
  bookTotalPages?: number | null
  bookPercent?: number | null
}

export const ALL_READER_TOOLBAR_WIDGETS: readonly ReaderToolbarWidget[] = [
  'time',
  'battery',
  'chapter_progress',
  'book_progress',
  'chapter_title',
  'volume_title',
  'book_title',
]

export const ALL_READER_TOOLBAR_SLOTS: readonly ReaderToolbarSlotKey[] = [
  'top_left',
  'top_center',
  'top_right',
  'bottom_left',
  'bottom_center',
  'bottom_right',
]

const VALID_WIDGET_SET = new Set<string>(ALL_READER_TOOLBAR_WIDGETS)

export const DEFAULT_READER_TOOLBAR: ReaderToolbarConfig = {
  enabled: true,
  font_size: 12,
  color: null,
  chapter_progress_mode: 'pages',
  book_progress_mode: 'percent',
  top_left: ['chapter_title'],
  top_center: [],
  top_right: [],
  bottom_left: ['time', 'battery'],
  bottom_center: ['book_progress'],
  bottom_right: ['chapter_progress'],
}

function sanitizeWidgetList(
  raw: unknown,
  fallback: readonly ReaderToolbarWidget[],
): ReaderToolbarWidget[] {
  if (!Array.isArray(raw)) return [...fallback]
  const out: ReaderToolbarWidget[] = []
  for (const item of raw) {
    if (typeof item === 'string' && VALID_WIDGET_SET.has(item)) {
      const w = item as ReaderToolbarWidget
      if (!out.includes(w)) {
        out.push(w)
        if (out.length >= 7) break
      }
    }
  }
  return out
}

export function cloneToolbarConfig(cfg: ReaderToolbarConfig): ReaderToolbarConfig {
  return {
    enabled: cfg.enabled !== false,
    font_size: typeof cfg.font_size === 'number' && Number.isFinite(cfg.font_size) ? cfg.font_size : 12,
    color: cfg.color ?? null,
    chapter_progress_mode: cfg.chapter_progress_mode === 'percent' ? 'percent' : 'pages',
    book_progress_mode:
      cfg.book_progress_mode === 'chapters' || cfg.book_progress_mode === 'pages'
        ? cfg.book_progress_mode
        : 'percent',
    top_left: [...cfg.top_left],
    top_center: [...cfg.top_center],
    top_right: [...cfg.top_right],
    bottom_left: [...cfg.bottom_left],
    bottom_center: [...cfg.bottom_center],
    bottom_right: [...cfg.bottom_right],
  }
}

export function normalizeToolbarConfig(
  raw?: Partial<ReaderToolbarConfig> | null,
): ReaderToolbarConfig {
  if (!raw || typeof raw !== 'object') {
    return cloneToolbarConfig(DEFAULT_READER_TOOLBAR)
  }
  const fontSize =
    typeof raw.font_size === 'number' && Number.isFinite(raw.font_size)
      ? Math.min(24, Math.max(9, Math.round(raw.font_size)))
      : DEFAULT_READER_TOOLBAR.font_size
  const chapterMode: ChapterProgressDisplayMode =
    raw.chapter_progress_mode === 'percent' ? 'percent' : 'pages'
  const bookMode: BookProgressDisplayMode =
    raw.book_progress_mode === 'chapters' || raw.book_progress_mode === 'pages'
      ? raw.book_progress_mode
      : 'percent'
  return {
    enabled: raw.enabled !== false,
    font_size: fontSize,
    color: typeof raw.color === 'string' && raw.color.trim() ? raw.color.trim() : null,
    chapter_progress_mode: chapterMode,
    book_progress_mode: bookMode,
    top_left: sanitizeWidgetList(raw.top_left, DEFAULT_READER_TOOLBAR.top_left),
    top_center: sanitizeWidgetList(raw.top_center, DEFAULT_READER_TOOLBAR.top_center),
    top_right: sanitizeWidgetList(raw.top_right, DEFAULT_READER_TOOLBAR.top_right),
    bottom_left: sanitizeWidgetList(raw.bottom_left, DEFAULT_READER_TOOLBAR.bottom_left),
    bottom_center: sanitizeWidgetList(raw.bottom_center, DEFAULT_READER_TOOLBAR.bottom_center),
    bottom_right: sanitizeWidgetList(raw.bottom_right, DEFAULT_READER_TOOLBAR.bottom_right),
  }
}

export type ReaderSchemeStyleFields = Omit<ReaderScheme, 'id' | 'name' | 'builtin'>

export function extractSchemeStyleFromPrefs(
  prefs: Pick<
    ReaderPreferences,
    | 'font_family'
    | 'font_size'
    | 'font_weight'
    | 'line_height'
    | 'margin_px'
    | 'margin_top_px'
    | 'margin_bottom_px'
    | 'margin_left_px'
    | 'margin_right_px'
    | 'paragraph_indent_em'
    | 'letter_spacing_em'
    | 'paragraph_spacing_px'
    | 'chapter_spacing_px'
    | 'text_align'
    | 'text_color'
    | 'bg_color'
    | 'flow'
    | 'chapter_align'
    | 'chapter_font_size'
    | 'chapter_show_volume'
    | 'toolbar'
  >,
): ReaderSchemeStyleFields {
  return {
    font_family: prefs.font_family || 'system-ui',
    font_size: prefs.font_size || 17,
    font_weight: prefs.font_weight || 400,
    line_height: prefs.line_height || 1.7,
    margin_px: prefs.margin_px ?? 36,
    margin_top_px: prefs.margin_top_px ?? 24,
    margin_bottom_px: prefs.margin_bottom_px ?? 24,
    margin_left_px: prefs.margin_left_px ?? 36,
    margin_right_px: prefs.margin_right_px ?? 36,
    paragraph_indent_em: prefs.paragraph_indent_em ?? 2.0,
    letter_spacing_em: prefs.letter_spacing_em ?? 0,
    paragraph_spacing_px: prefs.paragraph_spacing_px ?? 16,
    chapter_spacing_px: prefs.chapter_spacing_px ?? 28,
    text_align: prefs.text_align === 'left' ? 'left' : 'justify',
    text_color: prefs.text_color ?? null,
    bg_color: prefs.bg_color ?? null,
    flow: prefs.flow === 'scrolled' ? 'scrolled' : 'paginated',
    chapter_align:
      prefs.chapter_align === 'center' || prefs.chapter_align === 'right'
        ? prefs.chapter_align
        : 'left',
    chapter_font_size: prefs.chapter_font_size || 22,
    chapter_show_volume: prefs.chapter_show_volume !== false,
    toolbar: cloneToolbarConfig(normalizeToolbarConfig(prefs.toolbar)),
  }
}

export function normalizeReaderScheme(
  raw: Partial<ReaderScheme>,
  fallback: ReaderSchemeStyleFields,
): ReaderScheme | null {
  const id = typeof raw.id === 'string' ? raw.id.trim().slice(0, 64) : ''
  const name = typeof raw.name === 'string' ? raw.name.trim().slice(0, 64) : ''
  if (!id || !name) return null
  const textAlign: ReaderTextAlign = raw.text_align === 'left' ? 'left' : (fallback.text_align ?? 'justify')
  const flow: ReadingFlow = raw.flow === 'scrolled' ? 'scrolled' : (raw.flow === 'paginated' ? 'paginated' : fallback.flow)
  const chapterAlign: ReaderHorizontalAlign =
    raw.chapter_align === 'center' || raw.chapter_align === 'right' || raw.chapter_align === 'left'
      ? raw.chapter_align
      : fallback.chapter_align
  const sideMargin =
    typeof raw.margin_px === 'number' && Number.isFinite(raw.margin_px)
      ? raw.margin_px
      : fallback.margin_px
  return {
    id,
    name,
    builtin: Boolean(raw.builtin),
    font_family:
      typeof raw.font_family === 'string' && raw.font_family.trim()
        ? raw.font_family.trim()
        : fallback.font_family,
    font_size:
      typeof raw.font_size === 'number' && Number.isFinite(raw.font_size)
        ? Math.min(48, Math.max(10, Math.round(raw.font_size)))
        : fallback.font_size,
    font_weight:
      typeof raw.font_weight === 'number' && Number.isFinite(raw.font_weight)
        ? Math.min(700, Math.max(300, Math.round(raw.font_weight / 100) * 100))
        : fallback.font_weight,
    line_height:
      typeof raw.line_height === 'number' && Number.isFinite(raw.line_height)
        ? Math.min(3, Math.max(1, Number(raw.line_height.toFixed(2))))
        : fallback.line_height,
    margin_px: sideMargin,
    margin_top_px:
      typeof raw.margin_top_px === 'number' && Number.isFinite(raw.margin_top_px)
        ? Math.min(240, Math.max(0, Math.round(raw.margin_top_px)))
        : fallback.margin_top_px,
    margin_bottom_px:
      typeof raw.margin_bottom_px === 'number' && Number.isFinite(raw.margin_bottom_px)
        ? Math.min(240, Math.max(0, Math.round(raw.margin_bottom_px)))
        : fallback.margin_bottom_px,
    margin_left_px:
      typeof raw.margin_left_px === 'number' && Number.isFinite(raw.margin_left_px)
        ? Math.min(240, Math.max(0, Math.round(raw.margin_left_px)))
        : sideMargin,
    margin_right_px:
      typeof raw.margin_right_px === 'number' && Number.isFinite(raw.margin_right_px)
        ? Math.min(240, Math.max(0, Math.round(raw.margin_right_px)))
        : sideMargin,
    paragraph_indent_em:
      typeof raw.paragraph_indent_em === 'number' && Number.isFinite(raw.paragraph_indent_em)
        ? Math.min(6, Math.max(0, Number(raw.paragraph_indent_em.toFixed(2))))
        : fallback.paragraph_indent_em,
    letter_spacing_em:
      typeof raw.letter_spacing_em === 'number' && Number.isFinite(raw.letter_spacing_em)
        ? Math.min(0.5, Math.max(-0.1, Number(raw.letter_spacing_em.toFixed(2))))
        : fallback.letter_spacing_em,
    paragraph_spacing_px:
      typeof raw.paragraph_spacing_px === 'number' && Number.isFinite(raw.paragraph_spacing_px)
        ? Math.min(80, Math.max(0, Math.round(raw.paragraph_spacing_px)))
        : fallback.paragraph_spacing_px,
    chapter_spacing_px:
      typeof raw.chapter_spacing_px === 'number' && Number.isFinite(raw.chapter_spacing_px)
        ? Math.min(120, Math.max(0, Math.round(raw.chapter_spacing_px)))
        : fallback.chapter_spacing_px,
    text_align: textAlign,
    text_color:
      typeof raw.text_color === 'string' && raw.text_color.trim()
        ? raw.text_color.trim()
        : raw.text_color === null
          ? null
          : (fallback.text_color ?? null),
    bg_color:
      typeof raw.bg_color === 'string' && raw.bg_color.trim()
        ? raw.bg_color.trim()
        : raw.bg_color === null
          ? null
          : (fallback.bg_color ?? null),
    flow,
    chapter_align: chapterAlign,
    chapter_font_size:
      typeof raw.chapter_font_size === 'number' && Number.isFinite(raw.chapter_font_size)
        ? Math.min(56, Math.max(12, Math.round(raw.chapter_font_size)))
        : fallback.chapter_font_size,
    chapter_show_volume:
      raw.chapter_show_volume !== undefined
        ? Boolean(raw.chapter_show_volume)
        : fallback.chapter_show_volume,
    toolbar: normalizeToolbarConfig(raw.toolbar ?? fallback.toolbar),
  }
}

export function createStarterReaderSchemes(
  initialStyle: ReaderSchemeStyleFields,
): ReaderScheme[] {
  const baseDefault: ReaderScheme = {
    id: 'scheme-default',
    name: '默认方案',
    builtin: true,
    ...initialStyle,
    toolbar: cloneToolbarConfig(initialStyle.toolbar),
  }
  const parchment: ReaderScheme = {
    id: 'scheme-parchment',
    name: '羊皮纸经典',
    builtin: true,
    ...initialStyle,
    font_family: initialStyle.font_family === 'system-ui' ? 'serif' : initialStyle.font_family,
    font_size: 18,
    line_height: 1.8,
    bg_color: '#f6efe2',
    text_color: '#2c2218',
    chapter_align: 'center',
    chapter_font_size: 24,
    toolbar: cloneToolbarConfig(DEFAULT_READER_TOOLBAR),
  }
  const eyecare: ReaderScheme = {
    id: 'scheme-eyecare',
    name: '护眼青绿',
    builtin: true,
    ...initialStyle,
    bg_color: '#dcecd6',
    text_color: '#1b2b1e',
    toolbar: cloneToolbarConfig(DEFAULT_READER_TOOLBAR),
  }
  const night: ReaderScheme = {
    id: 'scheme-night',
    name: '暗夜沉浸',
    builtin: true,
    ...initialStyle,
    bg_color: '#141619',
    text_color: '#c9d1d9',
    toolbar: cloneToolbarConfig(DEFAULT_READER_TOOLBAR),
  }
  return [baseDefault, parchment, eyecare, night]
}

export function applySchemeToPrefs(
  prefs: ReaderPreferences,
  scheme: ReaderScheme,
): ReaderPreferences {
  const style = extractSchemeStyleFromPrefs(scheme)
  return {
    ...prefs,
    ...style,
    active_scheme_id: scheme.id,
  }
}

export function generateSchemeId(): string {
  const rand = Math.random().toString(36).slice(2, 8)
  return `scheme-${Date.now().toString(36)}-${rand}`
}

export function parseImportedReaderSchemes(
  rawJson: string,
  fallbackStyle: ReaderSchemeStyleFields,
): ReaderScheme[] {
  const parsed = JSON.parse(rawJson) as unknown
  const list: unknown[] = Array.isArray(parsed)
    ? parsed
    : parsed && typeof parsed === 'object' && Array.isArray((parsed as { schemes?: unknown[] }).schemes)
      ? ((parsed as { schemes: unknown[] }).schemes)
      : [parsed]
  const out: ReaderScheme[] = []
  for (const item of list) {
    if (!item || typeof item !== 'object') continue
    const rec = item as Partial<ReaderScheme>
    const normalized = normalizeReaderScheme(
      {
        ...rec,
        id: generateSchemeId(),
        name: typeof rec.name === 'string' && rec.name.trim() ? rec.name.trim() : '导入方案',
        builtin: false,
      },
      fallbackStyle,
    )
    if (normalized) {
      out.push(normalized)
    }
  }
  return out
}
