<script setup lang="ts">
import { computed } from 'vue'
import {
  LuAlertCircle,
  LuPause,
  LuPlay,
  LuSkipBack,
  LuSkipForward,
  LuSlidersHorizontal,
  LuVolume2,
  LuX,
} from 'vue-icons-plus/lu'
import { MdIconButton, MdMenu, MdMenuItem } from '@/components/ui'
import { useBookI18n as useI18n } from '@/domains/book/i18n'
import type { TtsEngineSummary, TtsStatusSnapshot, TtsVoice } from '@/domains/book/tts'

const props = defineProps<{
  snapshot: TtsStatusSnapshot
  voices: TtsVoice[]
  engines: TtsEngineSummary[]
}>()

const emit = defineEmits<{
  'toggle-play': []
  prev: []
  next: []
  'cycle-rate': []
  'select-voice': [voiceId: string | null]
  'select-engine': [engineId: string]
  stop: []
}>()

const { t } = useI18n()

const isPlaying = computed(
  () => props.snapshot.state === 'speaking' || props.snapshot.state === 'loading',
)
const isError = computed(() => props.snapshot.state === 'error')

const rateLabel = computed(() => `${props.snapshot.rate.toFixed(props.snapshot.rate % 1 === 0 ? 1 : 2)}x`)

const progressText = computed(() => {
  if (props.snapshot.totalSegments <= 0) return ''
  return `${props.snapshot.segmentIndex + 1} / ${props.snapshot.totalSegments}`
})

const excerpt = computed(() => props.snapshot.currentSegment?.text || '')

const availableEngines = computed(() => props.engines.filter((e) => e.available))
</script>

<template>
  <div
    role="region"
    :aria-label="t('reader.ttsTitle')"
    class="pointer-events-auto mx-auto flex w-full max-w-2xl items-center gap-1.5 rounded-corner-xl border border-outline-variant/40 bg-surface-container-high/96 px-3 py-2 text-on-surface shadow-elevation-3 backdrop-blur-md"
    @click.stop
  >
    <div class="flex shrink-0 items-center gap-0.5">
      <MdIconButton
        size="sm"
        variant="standard"
        :icon="LuSkipBack"
        :disabled="snapshot.segmentIndex <= 0"
        :aria-label="t('reader.ttsPrevSentence')"
        :tooltip="t('reader.ttsPrevSentence')"
        @click="emit('prev')"
      />

      <MdIconButton
        size="sm"
        variant="tonal"
        :icon="isPlaying ? LuPause : LuPlay"
        :aria-label="isPlaying ? t('reader.ttsPause') : t('reader.ttsResume')"
        :tooltip="isPlaying ? t('reader.ttsPause') : t('reader.ttsResume')"
        @click="emit('toggle-play')"
      />

      <MdIconButton
        size="sm"
        variant="standard"
        :icon="LuSkipForward"
        :aria-label="t('reader.ttsNextSentence')"
        :tooltip="t('reader.ttsNextSentence')"
        @click="emit('next')"
      />
    </div>

    <div class="min-w-0 flex-1 px-1">
      <div v-if="isError" role="alert" class="flex items-center gap-1.5 text-error">
        <LuAlertCircle class="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
        <p class="text-body-small truncate">
          {{ snapshot.errorMessage || t('reader.ttsSpeaking') }}
        </p>
      </div>
      <div v-else class="flex items-center gap-1.5">
        <LuVolume2 class="h-3.5 w-3.5 shrink-0 text-primary" aria-hidden="true" />
        <p class="text-body-small truncate text-on-surface">
          {{ excerpt || t('reader.ttsSpeaking') }}
        </p>
      </div>
      <div
        v-if="progressText"
        class="text-label-small mt-0.5 tabular-nums text-on-surface-variant"
      >
        {{ progressText }}
      </div>
    </div>

    <div class="flex shrink-0 items-center gap-0.5">
      <button
        type="button"
        class="md-state text-label-medium inline-flex h-8 cursor-pointer items-center justify-center rounded-corner-full bg-surface-container px-2.5 tabular-nums text-on-surface transition-colors hover:bg-secondary-container hover:text-on-secondary-container"
        :title="t('reader.ttsSpeed')"
        :aria-label="t('reader.ttsSpeed')"
        @click="emit('cycle-rate')"
      >
        {{ rateLabel }}
      </button>

      <MdMenu
        v-if="voices.length > 0 || availableEngines.length > 1"
        placement="top-end"
        :min-width="220"
        :aria-label="t('reader.ttsVoiceSettings')"
      >
        <template #trigger="{ toggle, triggerAttrs }">
          <MdIconButton
            v-bind="triggerAttrs"
            size="sm"
            variant="standard"
            :icon="LuSlidersHorizontal"
            :aria-label="t('reader.ttsVoiceSettings')"
            :tooltip="t('reader.ttsVoiceSettings')"
            @click="toggle"
          />
        </template>

        <template v-if="availableEngines.length > 1">
          <div class="text-label-small px-3 py-1 text-on-surface-variant">
            {{ t('reader.ttsEngine') }}
          </div>
          <MdMenuItem
            v-for="eng in availableEngines"
            :key="eng.id"
            :label="eng.label"
            :selected="snapshot.engineId === eng.id"
            @select="emit('select-engine', eng.id)"
          />
          <div class="my-1 border-t border-outline-variant/25" />
        </template>

        <div class="text-label-small px-3 py-1 text-on-surface-variant">
          {{ t('reader.ttsVoice') }}
        </div>
        <div class="max-h-56 overflow-y-auto">
          <MdMenuItem
            :label="t('reader.ttsVoiceDefault')"
            :selected="!snapshot.voiceId"
            @select="emit('select-voice', null)"
          />
          <MdMenuItem
            v-for="voice in voices"
            :key="voice.id"
            :label="voice.name"
            :trailing-text="voice.lang"
            :selected="snapshot.voiceId === voice.id"
            @select="emit('select-voice', voice.id)"
          />
        </div>
      </MdMenu>

      <MdIconButton
        size="sm"
        variant="standard"
        :icon="LuX"
        :aria-label="t('reader.ttsStop')"
        :tooltip="t('reader.ttsStop')"
        @click="emit('stop')"
      />
    </div>
  </div>
</template>
