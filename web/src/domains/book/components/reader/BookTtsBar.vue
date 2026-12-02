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
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui'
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

<template><div
    role="region"
    :aria-label="t('reader.ttsTitle')"
    class="pointer-events-auto mx-auto flex w-full max-w-2xl items-center gap-1.5 rounded-lg border border-border/40 bg-muted/96 px-3 py-2 text-foreground shadow-lg backdrop-blur-md"
    @click.stop
  >
    <div class="flex shrink-0 items-center gap-0.5">
      <Button variant="ghost" size="icon-sm" :title="t('reader.ttsPrevSentence')" :disabled="snapshot.segmentIndex <= 0" :aria-label="t('reader.ttsPrevSentence')" @click="emit('prev')"><component :is="LuSkipBack" class="size-4" aria-hidden="true" /></Button><Button variant="secondary" size="icon-sm" :title="isPlaying ? t('reader.ttsPause') : t('reader.ttsResume')" :aria-label="isPlaying ? t('reader.ttsPause') : t('reader.ttsResume')" @click="emit('toggle-play')"><component :is="isPlaying ? LuPause : LuPlay" class="size-4" aria-hidden="true" /></Button><Button variant="ghost" size="icon-sm" :title="t('reader.ttsNextSentence')" :aria-label="t('reader.ttsNextSentence')" @click="emit('next')"><component :is="LuSkipForward" class="size-4" aria-hidden="true" /></Button>
    </div><div class="min-w-0 flex-1 px-1">
      <div v-if="isError" role="alert" class="flex items-center gap-1.5 text-destructive">
        <LuAlertCircle class="h-3.5 w-3.5 shrink-0" aria-hidden="true" /><p class="text-xs truncate">
          {{ snapshot.errorMessage || t('reader.ttsSpeaking') }}
        </p>
      </div><div v-else class="flex items-center gap-1.5">
        <LuVolume2 class="h-3.5 w-3.5 shrink-0 text-primary" aria-hidden="true" /><p class="text-xs truncate text-foreground">
          {{ excerpt || t('reader.ttsSpeaking') }}
        </p>
      </div><div
        v-if="progressText"
        class="text-[11px] font-medium mt-0.5 tabular-nums text-muted-foreground"
      >
        {{ progressText }}
      </div>
    </div><div class="flex shrink-0 items-center gap-0.5">
      <button
        type="button"
        class="text-xs font-medium inline-flex h-8 cursor-pointer items-center justify-center rounded-full bg-muted px-2.5 tabular-nums text-foreground transition-colors hover:bg-secondary hover:text-secondary-foreground"
        :title="t('reader.ttsSpeed')"
        :aria-label="t('reader.ttsSpeed')"
        @click="emit('cycle-rate')"
      >
        {{ rateLabel }}
      </button><DropdownMenu v-if="voices.length > 0 || availableEngines.length > 1"><DropdownMenuTrigger as-child><Button variant="ghost" size="icon-sm" :title="t('reader.ttsVoiceSettings')" :aria-label="t('reader.ttsVoiceSettings')"><component :is="LuSlidersHorizontal" class="size-4" aria-hidden="true" /></Button></DropdownMenuTrigger><DropdownMenuContent align="end" side="top"><template v-if="availableEngines.length > 1">
          <div class="text-[11px] font-medium px-3 py-1 text-muted-foreground">
            {{ t('reader.ttsEngine') }}
          </div><DropdownMenuItem v-for="eng in availableEngines" :key="eng.id" @select="emit('select-engine', eng.id)" :class="(snapshot.engineId === eng.id) ? 'bg-accent font-medium' : ''"><span class="flex-1 truncate">{{ eng.label }}</span></DropdownMenuItem><div class="my-1 border-t border-border/25" />
        </template><div class="text-[11px] font-medium px-3 py-1 text-muted-foreground">
          {{ t('reader.ttsVoice') }}
        </div><div class="max-h-56 overflow-y-auto">
          <DropdownMenuItem @select="emit('select-voice', null)" :class="(!snapshot.voiceId) ? 'bg-accent font-medium' : ''"><span class="flex-1 truncate">{{ t('reader.ttsVoiceDefault') }}</span></DropdownMenuItem><DropdownMenuItem v-for="voice in voices" :key="voice.id" @select="emit('select-voice', voice.id)" :class="(snapshot.voiceId === voice.id) ? 'bg-accent font-medium' : ''"><span class="flex-1 truncate">{{ voice.name }}</span><span class="ml-auto text-xs text-muted-foreground tabular-nums">{{ voice.lang }}</span></DropdownMenuItem>
        </div></DropdownMenuContent></DropdownMenu><Button variant="ghost" size="icon-sm" :title="t('reader.ttsStop')" :aria-label="t('reader.ttsStop')" @click="emit('stop')"><component :is="LuX" class="size-4" aria-hidden="true" /></Button>
    </div>
  </div></template>
