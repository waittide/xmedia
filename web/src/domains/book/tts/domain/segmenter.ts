import type { TtsSegment } from './types'

const SENTENCE_SPLIT_RE = /(?<=[。！？!?；;…]+)\s*/u
const CLAUSE_SPLIT_RE = /(?<=[，,、：:]|\s+)\s*/u

function splitLongSentence(sentence: string, maxChars: number): string[] {
  if (sentence.length <= maxChars) return [sentence]

  const clauses = sentence
    .split(CLAUSE_SPLIT_RE)
    .map((part) => part.trim())
    .filter(Boolean)

  const chunks: string[] = []
  let buffer = ''

  for (const clause of clauses) {
    if (!buffer) {
      if (clause.length <= maxChars) {
        buffer = clause
      } else {
        for (let i = 0; i < clause.length; i += maxChars) {
          chunks.push(clause.slice(i, i + maxChars))
        }
      }
      continue
    }

    if (buffer.length + clause.length <= maxChars) {
      buffer += clause
    } else {
      chunks.push(buffer)
      if (clause.length <= maxChars) {
        buffer = clause
      } else {
        buffer = ''
        for (let i = 0; i < clause.length; i += maxChars) {
          chunks.push(clause.slice(i, i + maxChars))
        }
      }
    }
  }

  if (buffer) {
    chunks.push(buffer)
  }

  return chunks
}

/**
 * Pure domain service that splits chapter paragraphs into bounded, speakable
 * sentence segments suitable for both Web Speech API and future local streaming
 * neural TTS engines.
 */
export function buildTtsSegmentsFromParagraphs(
  paragraphs: readonly string[],
  maxChars = 160,
): TtsSegment[] {
  const segments: TtsSegment[] = []
  let idx = 0

  for (let pIdx = 0; pIdx < paragraphs.length; pIdx += 1) {
    const raw = (paragraphs[pIdx] ?? '').replace(/\s+/g, ' ').trim()
    if (!raw) continue

    const sentences = raw
      .split(SENTENCE_SPLIT_RE)
      .map((s) => s.trim())
      .filter(Boolean)

    for (const sentence of sentences) {
      const pieces = splitLongSentence(sentence, maxChars)
      for (const piece of pieces) {
        const clean = piece.trim()
        if (!clean) continue
        segments.push({
          id: `seg-${pIdx}-${idx}`,
          index: idx,
          text: clean,
          paragraphIndex: pIdx,
        })
        idx += 1
      }
    }
  }

  return segments
}

export function buildTtsSegmentsFromText(text: string, maxChars = 160): TtsSegment[] {
  const paragraphs = text
    .split(/\r?\n+/)
    .map((line) => line.trim())
    .filter(Boolean)
  return buildTtsSegmentsFromParagraphs(paragraphs, maxChars)
}
