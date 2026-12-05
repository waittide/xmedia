import type { SelectOption } from '@/components/ui'
import type { PluginSettingFieldDto } from './types'

export function sameCookieHosts(a: readonly string[], b: readonly string[]): boolean {
  if (a.length !== b.length) return false
  for (let i = 0; i < a.length; i++) {
    if (a[i] !== b[i]) return false
  }
  return true
}

export function defaultOauthRedirectUri(): string {
  if (typeof window === 'undefined') return 'https://localhost/oauth/callback'
  return `${window.location.origin}/oauth/callback`
}

export function parseOauthCallbackCodeAndState(
  raw: string,
  fallbackState: string,
): { code: string; state: string | null } {
  const trimmed = raw.trim()
  if (!trimmed) return { code: '', state: null }
  if (trimmed.includes('code=')) {
    try {
      const parsed =
        trimmed.startsWith('http://') || trimmed.startsWith('https://')
          ? new URL(trimmed)
          : new URL(trimmed.startsWith('?') ? trimmed : `?${trimmed}`, 'http://localhost')
      const code = parsed.searchParams.get('code')?.trim() ?? ''
      const state = parsed.searchParams.get('state')?.trim() || fallbackState || null
      if (code) return { code, state }
    } catch {
      // fall back to raw code
    }
  }
  return { code: trimmed, state: fallbackState || null }
}

export function selectOptionsFor(field: PluginSettingFieldDto): SelectOption[] {
  return (field.options ?? []).map((opt) => ({
    label: opt.label,
    value: opt.value,
  }))
}
