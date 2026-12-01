export type TtsEngineId = string

export type TtsPlaybackState = 'idle' | 'loading' | 'speaking' | 'paused' | 'error'

export interface TtsEngineCapabilities {
  supportsPause: boolean
  supportsVoiceSelection: boolean
  supportsRate: boolean
  supportsPitch: boolean
  offline: boolean
}

export interface TtsVoice {
  id: string
  name: string
  lang: string
  localService?: boolean
}

export interface TtsSegment {
  id: string
  index: number
  text: string
  paragraphIndex?: number
}

export interface TtsSpeakOptions {
  rate: number
  pitch: number
  volume: number
  lang: string
  voiceId: string | null
}

export interface TtsEngineSummary {
  id: TtsEngineId
  label: string
  available: boolean
  capabilities: TtsEngineCapabilities
}

export interface TtsStoredPreferences {
  engineId?: TtsEngineId
  voiceId?: string | null
  rate?: number
}

export interface TtsStatusSnapshot {
  state: TtsPlaybackState
  engineId: TtsEngineId
  segmentIndex: number
  totalSegments: number
  currentSegment: TtsSegment | null
  rate: number
  voiceId: string | null
  errorMessage: string | null
}

export const DEFAULT_TTS_RATE = 1.0
export const MIN_TTS_RATE = 0.6
export const MAX_TTS_RATE = 2.0

export function clampTtsRate(raw: number): number {
  if (!Number.isFinite(raw)) return DEFAULT_TTS_RATE
  return Math.round(Math.min(MAX_TTS_RATE, Math.max(MIN_TTS_RATE, raw)) * 100) / 100
}
