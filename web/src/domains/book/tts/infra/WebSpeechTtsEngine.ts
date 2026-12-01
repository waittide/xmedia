import type { TtsEnginePort, TtsSpeakCallbacks } from '../domain/ports'
import type { TtsEngineCapabilities, TtsSegment, TtsSpeakOptions, TtsVoice } from '../domain/types'

/**
 * Infrastructure adapter backed by the standard Web Speech Synthesis API.
 * Zero backend dependency; works in desktop browsers and mobile WebViews.
 */
export class WebSpeechTtsEngine implements TtsEnginePort {
  readonly id = 'web-speech'
  readonly label = 'Browser Speech'
  readonly capabilities: TtsEngineCapabilities = {
    supportsPause: true,
    supportsVoiceSelection: true,
    supportsRate: true,
    supportsPitch: true,
    offline: true,
  }

  private readonly retainedUtterances = new Set<SpeechSynthesisUtterance>()
  private activeSeq = 0

  isAvailable(): boolean {
    return (
      typeof window !== 'undefined' &&
      'speechSynthesis' in window &&
      typeof SpeechSynthesisUtterance !== 'undefined'
    )
  }

  async listVoices(): Promise<TtsVoice[]> {
    if (!this.isAvailable()) return []
    const synth = window.speechSynthesis
    let raw = synth.getVoices()

    if (raw.length === 0) {
      raw = await new Promise<SpeechSynthesisVoice[]>((resolve) => {
        let settled = false
        const finish = () => {
          if (settled) return
          settled = true
          synth.removeEventListener?.('voiceschanged', onVoicesChanged)
          resolve(synth.getVoices())
        }
        const onVoicesChanged = () => finish()
        synth.addEventListener?.('voiceschanged', onVoicesChanged)
        setTimeout(finish, 450)
      })
    }

    return raw.map((voice) => ({
      id: voice.voiceURI || voice.name,
      name: voice.name,
      lang: voice.lang,
      localService: voice.localService,
    }))
  }

  async speak(
    segment: TtsSegment,
    options: TtsSpeakOptions,
    callbacks: TtsSpeakCallbacks,
  ): Promise<void> {
    if (!this.isAvailable()) {
      throw new Error('SpeechSynthesis is not available in this environment')
    }

    const synth = window.speechSynthesis
    const seq = ++this.activeSeq
    synth.cancel()

    const utter = new SpeechSynthesisUtterance(segment.text)
    utter.rate = options.rate
    utter.pitch = options.pitch
    utter.volume = options.volume
    utter.lang = options.lang

    if (options.voiceId) {
      const matched = synth
        .getVoices()
        .find((v) => v.voiceURI === options.voiceId || v.name === options.voiceId)
      if (matched) {
        utter.voice = matched
        utter.lang = matched.lang || options.lang
      }
    }

    utter.onstart = () => {
      if (seq !== this.activeSeq) return
      callbacks.onStart?.()
    }

    utter.onend = () => {
      if (seq !== this.activeSeq) return
      this.retainedUtterances.delete(utter)
      callbacks.onEnd?.()
    }

    utter.onerror = (ev) => {
      if (seq !== this.activeSeq) return
      this.retainedUtterances.delete(utter)
      const code = (ev as SpeechSynthesisErrorEvent).error
      if (code === 'canceled' || code === 'interrupted') {
        return
      }
      callbacks.onError?.(new Error(code ? `TTS error: ${code}` : 'TTS playback error'))
    }

    // Retain reference on the instance to prevent premature GC in Chromium.
    this.retainedUtterances.clear()
    this.retainedUtterances.add(utter)
    synth.speak(utter)
  }

  pause(): void {
    if (!this.isAvailable()) return
    window.speechSynthesis.pause()
  }

  resume(): void {
    if (!this.isAvailable()) return
    window.speechSynthesis.resume()
  }

  stop(): void {
    this.activeSeq += 1
    this.retainedUtterances.clear()
    if (this.isAvailable()) {
      window.speechSynthesis.cancel()
    }
  }
}
