export type ThemeMode = 'light' | 'dark' | 'system'

export interface AccentPreset {
  id: string
  hex: string
}

/** Curated shadcn accent presets; first entry is classic shadcn Zinc/Neutral default. */
export const SHADCN_ACCENT_PRESETS: readonly AccentPreset[] = [
  { id: 'zinc', hex: '#18181b' },
  { id: 'blue', hex: '#2563eb' },
  { id: 'violet', hex: '#7c3aed' },
  { id: 'emerald', hex: '#059669' },
  { id: 'amber', hex: '#d97706' },
  { id: 'rose', hex: '#e11d48' },
  { id: 'orange', hex: '#ea580c' },
] as const

export const SEED_PRESETS = SHADCN_ACCENT_PRESETS
export const DEFAULT_ACCENT_COLOR = SHADCN_ACCENT_PRESETS[0]!.hex
export const DEFAULT_SEED_COLOR = DEFAULT_ACCENT_COLOR

export function normalizeThemeMode(input: unknown): ThemeMode {
  if (input === 'light' || input === 'dark' || input === 'system') return input
  return 'system'
}

export function normalizeHex(input: string, fallback: string): string {
  const trimmed = input.trim().replace(/^#/, '')
  if (/^[0-9a-fA-F]{6}$/.test(trimmed)) return `#${trimmed.toLowerCase()}`
  if (/^[0-9a-fA-F]{3}$/.test(trimmed)) {
    const expanded = trimmed
      .toLowerCase()
      .split('')
      .map((c) => c + c)
      .join('')
    return `#${expanded}`
  }
  return fallback
}

export function resolveAccentColor(input: unknown): string | null {
  if (typeof input !== 'string' || !input.trim()) return null
  const normalized = normalizeHex(input, '')
  if (!normalized || normalized === DEFAULT_ACCENT_COLOR) return null
  return normalized
}

export const resolveSeedColor = resolveAccentColor

export function parseHexRgb(hex: string): [number, number, number] {
  const clean = hex.trim().replace(/^#/, '')
  if (/^[0-9a-fA-F]{3}$/.test(clean)) {
    return [
      Number.parseInt(clean[0]! + clean[0]!, 16),
      Number.parseInt(clean[1]! + clean[1]!, 16),
      Number.parseInt(clean[2]! + clean[2]!, 16),
    ]
  }
  if (/^[0-9a-fA-F]{6}$/.test(clean)) {
    const n = Number.parseInt(clean, 16)
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255]
  }
  return [24, 24, 27]
}

export function rgbToHex(r: number, g: number, b: number): string {
  const c = (v: number) => Math.max(0, Math.min(255, Math.round(v)))
  return '#' + [c(r), c(g), c(b)].map((x) => x.toString(16).padStart(2, '0')).join('')
}

function srgbToLinear(ch: number): number {
  const s = ch / 255
  return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4
}

export function relativeLuminance(hex: string): number {
  const [r, g, b] = parseHexRgb(hex)
  return 0.2126 * srgbToLinear(r) + 0.7152 * srgbToLinear(g) + 0.0722 * srgbToLinear(b)
}

export function contrastRatio(hexA: string, hexB: string): number {
  const l1 = relativeLuminance(hexA)
  const l2 = relativeLuminance(hexB)
  return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05)
}

export function chooseContrastText(
  bgHex: string,
  darkText = '#18181b',
  lightText = '#fafafa',
): string {
  return contrastRatio(bgHex, darkText) >= contrastRatio(bgHex, lightText) ? darkText : lightText
}

function mixHex(hexA: string, hexB: string, weightB: number): string {
  const [r1, g1, b1] = parseHexRgb(hexA)
  const [r2, g2, b2] = parseHexRgb(hexB)
  const w = Math.max(0, Math.min(1, weightB))
  return rgbToHex(r1 + (r2 - r1) * w, g1 + (g2 - g1) * w, b1 + (b2 - b1) * w)
}

export interface ShadcnResolvedColors {
  surface: string
  'on-surface': string
  primary: string
  'primary-foreground': string
}

export function resolveShadcnColors(accentHex: string | null, isDark: boolean): ShadcnResolvedColors {
  const effective = resolveAccentColor(accentHex)
  if (!effective) {
    return isDark
      ? { surface: '#09090b', 'on-surface': '#fafafa', primary: '#fafafa', 'primary-foreground': '#18181b' }
      : { surface: '#ffffff', 'on-surface': '#09090b', primary: '#18181b', 'primary-foreground': '#fafafa' }
  }
  const lum = relativeLuminance(effective)
  const primary = isDark && lum < 0.16 ? mixHex(effective, '#ffffff', 0.32) : effective
  return {
    surface: isDark ? '#09090b' : '#ffffff',
    'on-surface': isDark ? '#fafafa' : '#09090b',
    primary,
    'primary-foreground': chooseContrastText(primary),
  }
}

/**
 * Applies shadcn light/dark mode and optional custom accent color to <html>.
 */
export function applyShadcnTheme(accentHex: string | null, isDark: boolean): void {
  if (typeof document === 'undefined') return
  const root = document.documentElement
  root.classList.toggle('dark', isDark)
  root.dataset.theme = isDark ? 'dark' : 'light'

  const effective = resolveAccentColor(accentHex)
  const vars = [
    '--primary',
    '--primary-foreground',
    '--ring',
    '--sidebar-primary',
    '--sidebar-primary-foreground',
    '--sidebar-ring',
  ]

  if (!effective) {
    for (const v of vars) root.style.removeProperty(v)
  } else {
    const resolved = resolveShadcnColors(effective, isDark)
    root.style.setProperty('--primary', resolved.primary)
    root.style.setProperty('--primary-foreground', resolved['primary-foreground'])
    root.style.setProperty('--ring', resolved.primary)
    root.style.setProperty('--sidebar-primary', resolved.primary)
    root.style.setProperty('--sidebar-primary-foreground', resolved['primary-foreground'])
    root.style.setProperty('--sidebar-ring', resolved.primary)
  }

  const meta = document.querySelector<HTMLMetaElement>('meta[name="theme-color"]')
  if (meta) {
    meta.content = isDark ? '#09090b' : '#ffffff'
  }
}
