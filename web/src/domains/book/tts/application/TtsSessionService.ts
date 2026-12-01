import type { TtsEnginePort, TtsPreferenceStoragePort } from '../domain/ports'
import { buildTtsSegmentsFromParagraphs } from '../domain/segmenter'
import {
  clampTtsRate,
  DEFAULT_TTS_RATE,
  type TtsEngineId,
  type TtsEngineSummary,
  type TtsPlaybackState,
  type TtsSegment,
  type TtsStatusSnapshot,
  type TtsVoice,
} from '../domain/types'

export type TtsStatusListener = (snapshot: TtsStatusSnapshot) => void

export type TtsQueueCompleteResult = readonly string[] | boolean | null | undefined

export interface TtsStartRequest {
  paragraphs: readonly string[]
  startIndex?: number
  lang?: string
  onQueueComplete?: () => Promise<TtsQueueCompleteResult> | TtsQueueCompleteResult
}

/**
 * Application-layer orchestrator for book reading TTS sessions.
 *
 * Depends strictly on `TtsEnginePort` and `TtsPreferenceStoragePort`, keeping
 * playback queue semantics, auto-chapter progression, rate/voice switching, and
 * engine hot-swapping independent of any concrete speech backend.
 */
export class TtsSessionService {
  private readonly engines = new Map<TtsEngineId, TtsEnginePort>()
  private readonly listeners = new Set<TtsStatusListener>()
  private readonly storage?: TtsPreferenceStoragePort

  private activeEngineId: TtsEngineId = ''
  private state: TtsPlaybackState = 'idle'
  private segments: TtsSegment[] = []
  private segmentIndex = 0
  private rate = DEFAULT_TTS_RATE
  private voiceId: string | null = null
  private lang = 'zh-CN'
  private errorMessage: string | null = null
  private sessionSeq = 0
  private onQueueComplete?: () => Promise<TtsQueueCompleteResult> | TtsQueueCompleteResult

  constructor(storage?: TtsPreferenceStoragePort) {
    this.storage = storage
    const stored = storage?.load()
    if (stored) {
      if (typeof stored.rate === 'number') {
        this.rate = clampTtsRate(stored.rate)
      }
      if (typeof stored.voiceId === 'string' || stored.voiceId === null) {
        this.voiceId = stored.voiceId
      }
      if (typeof stored.engineId === 'string' && stored.engineId.trim()) {
        this.activeEngineId = stored.engineId.trim()
      }
    }
  }

  registerEngine(engine: TtsEnginePort): void {
    this.engines.set(engine.id, engine)
    if (!this.activeEngineId || !this.engines.has(this.activeEngineId)) {
      this.activeEngineId = engine.id
    }
    this.emit()
  }

  listEngines(): TtsEngineSummary[] {
    return Array.from(this.engines.values()).map((engine) => ({
      id: engine.id,
      label: engine.label,
      available: engine.isAvailable(),
      capabilities: { ...engine.capabilities },
    }))
  }

  getActiveEngine(): TtsEnginePort | null {
    const selected = this.engines.get(this.activeEngineId)
    if (selected?.isAvailable()) return selected
    for (const engine of this.engines.values()) {
      if (engine.isAvailable()) {
        this.activeEngineId = engine.id
        return engine
      }
    }
    return selected ?? null
  }

  isAnyEngineAvailable(): boolean {
    for (const engine of this.engines.values()) {
      if (engine.isAvailable()) return true
    }
    return false
  }

  selectEngine(engineId: TtsEngineId): boolean {
    const next = this.engines.get(engineId)
    if (!next || !next.isAvailable()) return false
    const wasSpeaking = this.state === 'speaking' || this.state === 'loading'
    if (this.activeEngineId !== engineId) {
      this.getActiveEngine()?.stop()
      this.activeEngineId = engineId
      this.voiceId = null
      this.persistPreferences()
      this.emit()
      if (wasSpeaking && this.segments.length > 0) {
        this.playCurrentSegment()
      }
    }
    return true
  }

  async listVoices(): Promise<TtsVoice[]> {
    const engine = this.getActiveEngine()
    if (!engine) return []
    try {
      return await engine.listVoices()
    } catch {
      return []
    }
  }

  getSnapshot(): TtsStatusSnapshot {
    return {
      state: this.state,
      engineId: this.activeEngineId,
      segmentIndex: this.segmentIndex,
      totalSegments: this.segments.length,
      currentSegment: this.segments[this.segmentIndex] ?? null,
      rate: this.rate,
      voiceId: this.voiceId,
      errorMessage: this.errorMessage,
    }
  }

  subscribe(listener: TtsStatusListener): () => void {
    this.listeners.add(listener)
    listener(this.getSnapshot())
    return () => {
      this.listeners.delete(listener)
    }
  }

  start(req: TtsStartRequest): boolean {
    const engine = this.getActiveEngine()
    if (!engine || !engine.isAvailable()) {
      this.state = 'error'
      this.errorMessage = '当前环境不支持语音朗读'
      this.emit()
      return false
    }

    const built = buildTtsSegmentsFromParagraphs(req.paragraphs)
    if (built.length === 0) {
      this.stop()
      return false
    }

    this.sessionSeq += 1
    engine.stop()
    this.segments = built
    this.segmentIndex = Math.min(built.length - 1, Math.max(0, req.startIndex ?? 0))
    this.lang = req.lang || this.lang || 'zh-CN'
    this.onQueueComplete = req.onQueueComplete
    this.errorMessage = null
    this.playCurrentSegment()
    return true
  }

  pause(): void {
    if (this.state !== 'speaking' && this.state !== 'loading') return
    const engine = this.getActiveEngine()
    if (!engine) return
    if (engine.capabilities.supportsPause) {
      engine.pause()
    } else {
      this.sessionSeq += 1
      engine.stop()
    }
    this.state = 'paused'
    this.emit()
  }

  resume(): void {
    if (this.state !== 'paused') return
    const engine = this.getActiveEngine()
    if (!engine) return
    if (engine.capabilities.supportsPause) {
      engine.resume()
      this.state = 'speaking'
      this.emit()
    } else {
      this.playCurrentSegment()
    }
  }

  togglePlayPause(): void {
    if (this.state === 'speaking' || this.state === 'loading') {
      this.pause()
    } else if (this.state === 'paused') {
      this.resume()
    } else if (this.state === 'error' && this.segments.length > 0) {
      this.playCurrentSegment()
    }
  }

  stop(): void {
    this.sessionSeq += 1
    this.getActiveEngine()?.stop()
    this.state = 'idle'
    this.segments = []
    this.segmentIndex = 0
    this.errorMessage = null
    this.onQueueComplete = undefined
    this.emit()
  }

  nextSegment(): void {
    if (this.segments.length === 0) return
    if (this.segmentIndex + 1 < this.segments.length) {
      this.segmentIndex += 1
      this.playCurrentSegment()
    } else {
      void this.handleQueueEnd(this.sessionSeq)
    }
  }

  prevSegment(): void {
    if (this.segments.length === 0) return
    this.segmentIndex = Math.max(0, this.segmentIndex - 1)
    this.playCurrentSegment()
  }

  setRate(nextRate: number): void {
    const clamped = clampTtsRate(nextRate)
    if (clamped === this.rate) return
    this.rate = clamped
    this.persistPreferences()
    this.emit()
    if (this.state === 'speaking' || this.state === 'loading') {
      this.playCurrentSegment()
    }
  }

  setVoice(voiceId: string | null): void {
    if (this.voiceId === voiceId) return
    this.voiceId = voiceId
    this.persistPreferences()
    this.emit()
    if (this.state === 'speaking' || this.state === 'loading') {
      this.playCurrentSegment()
    }
  }

  private playCurrentSegment(): void {
    const engine = this.getActiveEngine()
    const segment = this.segments[this.segmentIndex]
    if (!engine || !segment) {
      this.stop()
      return
    }

    const seq = ++this.sessionSeq
    engine.stop()
    this.state = 'loading'
    this.errorMessage = null
    this.emit()

    void engine
      .speak(
        segment,
        {
          rate: this.rate,
          pitch: 1.0,
          volume: 1.0,
          lang: this.lang,
          voiceId: this.voiceId,
        },
        {
          onStart: () => {
            if (seq !== this.sessionSeq) return
            this.state = 'speaking'
            this.emit()
          },
          onEnd: () => {
            if (seq !== this.sessionSeq) return
            if (this.segmentIndex + 1 < this.segments.length) {
              this.segmentIndex += 1
              this.playCurrentSegment()
            } else {
              void this.handleQueueEnd(seq)
            }
          },
          onError: (err) => {
            if (seq !== this.sessionSeq) return
            this.state = 'error'
            this.errorMessage = err.message || '语音朗读失败'
            this.emit()
          },
        },
      )
      .catch((err) => {
        if (seq !== this.sessionSeq) return
        this.state = 'error'
        this.errorMessage = err instanceof Error ? err.message : String(err)
        this.emit()
      })
  }

  private async handleQueueEnd(seq: number): Promise<void> {
    if (seq !== this.sessionSeq) return
    const cb = this.onQueueComplete
    if (cb) {
      try {
        const result = await cb()
        if (seq !== this.sessionSeq) return
        if (Array.isArray(result) && result.length > 0) {
          const built = buildTtsSegmentsFromParagraphs(result)
          if (built.length > 0) {
            this.segments = built
            this.segmentIndex = 0
            this.errorMessage = null
            this.playCurrentSegment()
            return
          }
        } else if (result === true) {
          return
        }
      } catch (err) {
        if (seq !== this.sessionSeq) return
        this.state = 'error'
        this.errorMessage = err instanceof Error ? err.message : String(err)
        this.emit()
        return
      }
    }
    if (seq !== this.sessionSeq) return
    this.stop()
  }

  private persistPreferences(): void {
    this.storage?.save({
      engineId: this.activeEngineId,
      voiceId: this.voiceId,
      rate: this.rate,
    })
  }

  private emit(): void {
    const snap = this.getSnapshot()
    for (const listener of this.listeners) {
      listener(snap)
    }
  }
}
