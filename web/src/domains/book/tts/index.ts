import { TtsSessionService } from './application/TtsSessionService'
import type { TtsEnginePort } from './domain/ports'
import { LocalStorageTtsPreferences } from './infra/LocalStorageTtsPreferences'
import { WebSpeechTtsEngine } from './infra/WebSpeechTtsEngine'

export * from './domain/types'
export * from './domain/ports'
export { buildTtsSegmentsFromParagraphs, buildTtsSegmentsFromText } from './domain/segmenter'
export { TtsSessionService, type TtsStartRequest, type TtsStatusListener } from './application/TtsSessionService'
export { WebSpeechTtsEngine } from './infra/WebSpeechTtsEngine'

export const bookTtsService = new TtsSessionService(new LocalStorageTtsPreferences())
bookTtsService.registerEngine(new WebSpeechTtsEngine())

/**
 * Extension point for registering additional local/native/server TTS engines
 * (for example, a Tauri native speech plugin or local ONNX/Piper synthesizer).
 */
export function registerTtsEngine(engine: TtsEnginePort): void {
  bookTtsService.registerEngine(engine)
}
