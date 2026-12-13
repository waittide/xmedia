<script setup lang="ts">
import { computed } from 'vue'
import { AccordionRoot } from 'reka-ui'
import SettingsSection from '@/components/ui/SettingsSection.vue'
import {
  LuColumns2,
  LuEye,
  LuMousePointerClick,
  LuFileText,
  LuScrollText,
  LuZoomIn,
  LuZoomOut,
} from 'vue-icons-plus/lu'
import {
  AppSlider,
  Button,
  SimpleSelect,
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

<template>
  <div class="space-y-4">
    <section class="space-y-2">
      <p class="text-sm font-medium">{{ t('settings.defaultReaderMode') }}</p>
      <div class="grid grid-cols-2 gap-2">
        <Button
          v-for="opt in modeOptions" :key="opt.value"
          :variant="readerMode === opt.value ? 'default' : 'outline'"
          :aria-pressed="readerMode === opt.value"
          class="h-auto min-h-11 min-w-0 gap-1.5 whitespace-normal wrap-anywhere text-xs"
          @click="emit('update:readerMode', opt.value)"
        >
          <component :is="opt.icon" class="size-4" aria-hidden="true" />
          {{ opt.label }}
        </Button>
      </div>
    </section>
    <section v-if="readerMode !== 'webtoon'" class="space-y-2">
      <p class="text-sm font-medium">{{ t('settings.defaultFitMode') }}</p>
      <SegmentedControl
        :model-value="fitMode" :options="fitOptions" full-width
        :aria-label="t('settings.defaultFitMode')" @update:model-value="emit('update:fitMode', $event)"
      />
    </section>
    <label v-if="readerMode === 'rtl_double' || readerMode === 'ltr_double'" class="flex min-h-10 cursor-pointer items-center justify-between gap-3 text-sm">
      {{ t('reader.offsetCover') }}
      <Switch :model-value="offsetCoverPage" @update:model-value="emit('update:offsetCoverPage', $event)" />
    </label>
    <div v-if="readerMode === 'webtoon'">
      <div class="flex items-center justify-between gap-2 text-sm">
        {{ t('reader.webtoonWidth') }}
        <span class="text-xs tabular-nums text-muted-foreground">{{ webtoonWidth }} px</span>
      </div>
      <AppSlider
        :model-value="webtoonWidth" :min="520" :max="1400" :step="20"
        :aria-label="t('reader.webtoonWidth')"
        @update:model-value="emit('update:webtoonWidth', $event)"
        @change="emit('commit-webtoon-width', $event)"
      />
    </div>
    <div class="flex items-center justify-between gap-2 text-sm">
      <span>{{ t('reader.zoomLabel') }}</span>
      <div class="flex items-center rounded-lg border">
        <Button variant="ghost" size="icon" class="size-10" :disabled="zoomPercent <= 50" :aria-label="t('reader.zoomOut')" @click="emit('adjust-zoom', -10)">
          <LuZoomOut />
        </Button>
        <Button variant="ghost" class="h-10 w-16 tabular-nums" :aria-label="t('reader.zoomReset')" :title="t('reader.zoomReset')" @click="emit('reset-zoom')">
          {{ zoomPercent }}%
        </Button>
        <Button variant="ghost" size="icon" class="size-10" :disabled="zoomPercent >= 200" :aria-label="t('reader.zoomIn')" @click="emit('adjust-zoom', 10)">
          <LuZoomIn />
        </Button>
      </div>
    </div>
    <AccordionRoot type="single" collapsible class="divide-y rounded-xl border">
      <SettingsSection value="display" :icon="LuEye" :title="t('reader.displaySettings')" :summary="canvasThemeOptions.find(o => o.value === canvasTheme)?.label">
        <label class="block space-y-1.5 text-sm">
          <span>{{ t('reader.canvasThemeLabel') }}</span>
          <SimpleSelect :model-value="canvasTheme" :options="canvasThemeOptions" @change="emit('update:canvasTheme', $event as ComicCanvasTheme)" />
        </label>
        <label class="flex min-h-10 cursor-pointer items-center justify-between gap-3 text-sm">
          {{ t('reader.eyeCareDim') }}
          <Switch :model-value="dimImages" :aria-label="t('reader.dimToggleAria')" @update:model-value="emit('update:dimImages', $event)" />
        </label>
        <label class="flex min-h-10 cursor-pointer items-center justify-between gap-3 text-sm">
          {{ t('reader.showPageBadge') }}
          <Switch :model-value="showPageBadge" @update:model-value="emit('update:showPageBadge', $event)" />
        </label>
      </SettingsSection>
      <SettingsSection value="gestures" :icon="LuMousePointerClick" :title="t('reader.tapZoneLabel')" :summary="tapZoneOptions.find(o => o.value === tapZonePreset)?.label">
        <SimpleSelect
          :model-value="tapZonePreset" :options="tapZoneOptions" :aria-label="t('reader.tapZoneLabel')"
          @change="emit('update:tapZonePreset', $event as ComicTapZonePreset)"
        />
        <p class="text-xs leading-relaxed text-muted-foreground">{{ t('reader.shortcutsHint') }}</p>
      </SettingsSection>
    </AccordionRoot>
  </div>
</template>
