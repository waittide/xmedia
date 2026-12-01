import type { TtsPreferenceStoragePort } from '../domain/ports'
import type { TtsStoredPreferences } from '../domain/types'

const STORAGE_KEY = 'xmedia.book.tts.prefs.v1'

export class LocalStorageTtsPreferences implements TtsPreferenceStoragePort {
  load(): TtsStoredPreferences {
    if (typeof window === 'undefined') return {}
    try {
      const raw = window.localStorage.getItem(STORAGE_KEY)
      if (!raw) return {}
      const parsed = JSON.parse(raw) as unknown
      if (!parsed || typeof parsed !== 'object') return {}
      return parsed as TtsStoredPreferences
    } catch {
      return {}
    }
  }

  save(prefs: TtsStoredPreferences): void {
    if (typeof window === 'undefined') return
    try {
      window.localStorage.setItem(STORAGE_KEY, JSON.stringify(prefs))
    } catch {
      // Ignore quota / privacy mode failures
    }
  }
}
