import { computed, onBeforeUnmount, ref } from 'vue'
import {
  bookTtsService,
  type TtsEngineId,
  type TtsEngineSummary,
  type TtsStartRequest,
  type TtsStatusSnapshot,
  type TtsVoice,
} from '../tts'

const RATE_STEPS = [0.8, 1.0, 1.25, 1.5, 1.75, 2.0]

export function useBookTts() {
  const snapshot = ref<TtsStatusSnapshot>(bookTtsService.getSnapshot())
  const voices = ref<TtsVoice[]>([])
  const engines = ref<TtsEngineSummary[]>(bookTtsService.listEngines())

  const unsubscribe = bookTtsService.subscribe((next) => {
    snapshot.value = next
    engines.value = bookTtsService.listEngines()
  })

  const isAvailable = computed(() => bookTtsService.isAnyEngineAvailable())
  const isActive = computed(
    () =>
      snapshot.value.state === 'loading' ||
      snapshot.value.state === 'speaking' ||
      snapshot.value.state === 'paused' ||
      snapshot.value.state === 'error',
  )
  const isSpeaking = computed(
    () => snapshot.value.state === 'speaking' || snapshot.value.state === 'loading',
  )

  async function refreshVoices(): Promise<void> {
    voices.value = await bookTtsService.listVoices()
  }

  function start(req: TtsStartRequest): boolean {
    void refreshVoices()
    return bookTtsService.start(req)
  }

  function togglePlayPause(): void {
    bookTtsService.togglePlayPause()
  }

  function stop(): void {
    bookTtsService.stop()
  }

  function nextSegment(): void {
    bookTtsService.nextSegment()
  }

  function prevSegment(): void {
    bookTtsService.prevSegment()
  }

  function setRate(rate: number): void {
    bookTtsService.setRate(rate)
  }

  function cycleRate(): void {
    const current = snapshot.value.rate
    const idx = RATE_STEPS.findIndex((step) => step > current + 0.01)
    const next = idx >= 0 ? RATE_STEPS[idx]! : RATE_STEPS[0]!
    bookTtsService.setRate(next)
  }

  function setVoice(voiceId: string | null): void {
    bookTtsService.setVoice(voiceId)
  }

  function selectEngine(engineId: TtsEngineId): void {
    if (bookTtsService.selectEngine(engineId)) {
      void refreshVoices()
    }
  }

  onBeforeUnmount(() => {
    unsubscribe()
    bookTtsService.stop()
  })

  return {
    snapshot,
    voices,
    engines,
    isAvailable,
    isActive,
    isSpeaking,
    refreshVoices,
    start,
    togglePlayPause,
    stop,
    nextSegment,
    prevSegment,
    setRate,
    cycleRate,
    setVoice,
    selectEngine,
  }
}
