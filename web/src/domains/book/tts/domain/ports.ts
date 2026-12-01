import type {
  TtsEngineCapabilities,
  TtsEngineId,
  TtsSegment,
  TtsSpeakOptions,
  TtsStoredPreferences,
  TtsVoice,
} from './types'

export interface TtsSpeakCallbacks {
  onStart?: () => void
  onEnd?: () => void
  onError?: (error: Error) => void
}

/**
 * Outbound DDD port for pluggable TTS engines.
 *
 * Current adapter: WebSpeechTtsEngine (browser / WebView SpeechSynthesis).
 * Future local adapters (e.g. Tauri native OS TTS, Sherpa-ONNX / Piper local
 * synthesis, or server-side audio streaming) only need to implement this port
 * and register via `registerTtsEngine`.
 */
export interface TtsEnginePort {
  readonly id: TtsEngineId
  readonly label: string
  readonly capabilities: TtsEngineCapabilities

  isAvailable(): boolean
  listVoices(): Promise<TtsVoice[]>
  speak(
    segment: TtsSegment,
    options: TtsSpeakOptions,
    callbacks: TtsSpeakCallbacks,
  ): Promise<void>
  pause(): void
  resume(): void
  stop(): void
  dispose?(): void
}

/**
 * Outbound DDD port for persisting lightweight user TTS preferences.
 */
export interface TtsPreferenceStoragePort {
  load(): TtsStoredPreferences
  save(prefs: TtsStoredPreferences): void
}
