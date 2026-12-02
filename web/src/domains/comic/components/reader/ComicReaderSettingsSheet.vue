<script setup lang="ts">
import { computed } from 'vue'
import {
  LuColumns2,
  LuEye,
  LuFileText,
  LuScrollText,
  LuZoomIn,
  LuZoomOut,
} from 'vue-icons-plus/lu'
import {
  AppSlider,
  Button,
  Checkbox,
  SegmentedControl,
  type SegmentedOption,
  Switch,
} from '@/components/ui'
import { useComicI18n } from '@/domains/comic/i18n'
import type {
  ComicCanvasTheme,
  ComicTapZonePreset,
  ReaderFitMode,
  ReaderMode,
} from '@/domains/comic/types'

defineProps<{
  readerMode: ReaderMode
  fitMode: ReaderFitMode
  zoomPercent: number
  offsetCoverPage: boolean
  webtoonWidth: number
  dimImages: boolean
  tapZonePreset: ComicTapZonePreset
  canvasTheme: ComicCanvasTheme
  showPageBadge: boolean
}>()

const emit = defineEmits<{
  'update:readerMode': [mode: ReaderMode]
  'update:fitMode': [fit: ReaderFitMode]
  'adjust-zoom': [delta: number]
  'reset-zoom': []
  'update:offsetCoverPage': [val: boolean]
  'update:webtoonWidth': [val: number]
  'commit-webtoon-width': [val: number]
  'update:dimImages': [val: boolean]
  'update:tapZonePreset': [preset: ComicTapZonePreset]
  'update:canvasTheme': [theme: ComicCanvasTheme]
  'update:showPageBadge': [show: boolean]
}>()

const { t } = useComicI18n()

const modeOptions = computed<SegmentedOption<ReaderMode>[]>(() => [
  { value: 'rtl_double', label: t('reader.modeRtlDouble'), icon: LuColumns2 },
  { value: 'ltr_single', label: t('reader.modeLtrSingle'), icon: LuFileText },
  { value: 'ltr_double', label: t('reader.modeLtrDouble'), icon: LuColumns2 },
  { value: 'webtoon', label: t('reader.modeWebtoon'), icon: LuScrollText },
])

const fitOptions = computed<SegmentedOption<ReaderFitMode>[]>(() => [
  { value: 'fit_height', label: t('reader.fitHeight') },
  { value: 'fit_width', label: t('reader.fitWidth') },
  { value: 'original', label: t('reader.fitOriginal') },
])

const tapZoneOptions = computed<SegmentedOption<ComicTapZonePreset>[]>(() => [
  { value: 'standard', label: t('reader.tapZoneStandard') },
  { value: 'l_shape', label: t('reader.tapZoneLShape') },
  { value: 'kindle', label: t('reader.tapZoneKindle') },
  { value: 'vertical', label: t('reader.tapZoneVertical') },
])

const canvasThemeOptions = computed<SegmentedOption<ComicCanvasTheme>[]>(() => [
  { value: 'theme', label: t('reader.canvasThemeDefault') },
  { value: 'black', label: t('reader.canvasThemeBlack') },
  { value: 'dark', label: t('reader.canvasThemeDark') },
  { value: 'paper', label: t('reader.canvasThemePaper') },
])
</script>

<template><div class="space-y-5">
    <div class="space-y-2">
      <span class="text-xs font-medium block text-muted-foreground">
        {{ t('settings.defaultReaderMode') }}
      </span><div class="grid grid-cols-2 gap-2">
        <Button :variant="((v) => v === 'tonal' ? 'secondary' : v === 'outlined' ? 'outline' : v === 'text' ? 'ghost' : 'default')(readerMode === opt.value ? 'tonal' : 'outlined')" v-for="opt in modeOptions" :key="opt.value" @click="emit('update:readerMode', opt.value)"><component :is="opt.icon" class="size-4 shrink-0" aria-hidden="true" />{{ opt.label }}</Button>
      </div>
    </div><div v-if="readerMode !== 'webtoon'" class="space-y-2">
      <span class="text-xs font-medium block text-muted-foreground">
        {{ t('settings.defaultFitMode') }}
      </span><SegmentedControl size="sm" :model-value="fitMode" :options="fitOptions" full-width @update:model-value="emit('update:fitMode', $event)" />
    </div><div class="space-y-2">
      <div class="flex items-center justify-between gap-2">
        <span class="text-xs font-medium text-muted-foreground">
          {{ t('reader.zoomLabel') }}
        </span><Button variant="ghost" :disabled="zoomPercent === 100" @click="emit('reset-zoom')">{{ t('reader.zoomResetBtn') }}</Button>
      </div><div class="flex items-center justify-between gap-2 rounded-md bg-card px-3 py-1.5">
        <Button variant="ghost" size="icon-sm" :disabled="zoomPercent <= 50" :aria-label="t('reader.zoomOut')" @click="emit('adjust-zoom', -10)"><component :is="LuZoomOut" class="size-4" aria-hidden="true" /></Button><button
          type="button"
          class="text-xs font-medium cursor-pointer rounded-full px-3 py-1 font-mono tabular-nums text-foreground hover:bg-muted"
          :title="t('reader.zoomReset')"
          @click="emit('reset-zoom')"
        >
          {{ zoomPercent }}%
        </button><Button variant="ghost" size="icon-sm" :disabled="zoomPercent >= 200" :aria-label="t('reader.zoomIn')" @click="emit('adjust-zoom', 10)"><component :is="LuZoomIn" class="size-4" aria-hidden="true" /></Button>
      </div>
    </div><div v-if="readerMode === 'rtl_double' || readerMode === 'ltr_double'">
      <label class="inline-flex cursor-pointer items-start gap-2.5 text-sm"><Checkbox :model-value="offsetCoverPage" @update:model-value="emit('update:offsetCoverPage', $event)" /><span class="min-w-0 leading-snug"><span class="block font-medium text-foreground">{{ t('reader.offsetCover') }}</span></span></label>
    </div><div v-if="readerMode === 'webtoon'" class="space-y-2">
      <div class="flex items-center justify-between gap-2">
        <span class="text-xs font-medium text-muted-foreground">
          {{ t('reader.webtoonWidth') }}
        </span><span class="text-xs font-medium font-mono tabular-nums text-foreground">
          {{ webtoonWidth }} px
        </span>
      </div><AppSlider
        :model-value="webtoonWidth"
        :min="520"
        :max="1400"
        :step="20"
        :aria-label="t('reader.webtoonWidth')"
        @update:model-value="emit('update:webtoonWidth', $event)"
        @change="emit('commit-webtoon-width', $event)"
      />
    </div><div class="space-y-2">
      <span class="text-xs font-medium block text-muted-foreground">
        {{ t('reader.tapZoneLabel') }}
      </span><div class="grid grid-cols-2 gap-2">
        <Button :variant="((v) => v === 'tonal' ? 'secondary' : v === 'outlined' ? 'outline' : v === 'text' ? 'ghost' : 'default')(tapZonePreset === opt.value ? 'tonal' : 'outlined')" v-for="opt in tapZoneOptions" :key="opt.value" @click="emit('update:tapZonePreset', opt.value)">{{ opt.label }}</Button>
      </div>
    </div><div class="space-y-2">
      <span class="text-xs font-medium block text-muted-foreground">
        {{ t('reader.canvasThemeLabel') }}
      </span><SegmentedControl size="sm" :model-value="canvasTheme" :options="canvasThemeOptions" full-width @update:model-value="emit('update:canvasTheme', $event)" />
    </div><div class="flex items-center justify-between gap-3 rounded-md bg-card px-3.5 py-2.5">
      <div class="text-sm flex items-center gap-2 text-foreground">
        <LuEye class="h-4 w-4 text-primary" aria-hidden="true" /><span>{{ t('reader.eyeCareDim') }}</span>
      </div><Switch :model-value="dimImages" :aria-label="t('reader.dimToggleAria')" @update:model-value="emit('update:dimImages', $event)" />
    </div><div class="flex items-center justify-between gap-3 rounded-md bg-card px-3.5 py-2.5">
      <span class="text-sm text-foreground">
        {{ t('reader.showPageBadge') }}
      </span><Switch :model-value="showPageBadge" :aria-label="t('reader.showPageBadge')" @update:model-value="emit('update:showPageBadge', $event)" />
    </div><p class="text-xs rounded-md bg-card px-3.5 py-2.5 text-muted-foreground">
      {{ t('reader.shortcutsHint') }}
    </p>
  </div></template>
