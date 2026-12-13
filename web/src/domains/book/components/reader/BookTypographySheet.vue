<script setup lang="ts">
import { computed } from 'vue'
import { AccordionRoot } from 'reka-ui'
import { LuCheck, LuHeading, LuPanelTop, LuPalette, LuScaling, LuType } from 'vue-icons-plus/lu'
import FontPickerField from '@/components/FontPickerField.vue'
import { AppColorPicker, Button, SegmentedControl, Switch, type SegmentedOption } from '@/components/ui'
import SettingsSection from '@/components/ui/SettingsSection.vue'
import {
  READER_PAPER_PRESETS,
  useReaderAppearance,
  type ReaderPaperPreset,
} from '@/domains/book/composables/useReaderAppearance'
import { useBookI18n as useI18n } from '@/domains/book/i18n'
import { DEFAULT_READER_TOOLBAR, cloneToolbarConfig, type ReaderLiveStatus } from '@/domains/book/readerSchemes'
import { DEFAULT_BOOK_PREFS, usePreferencesStore } from '@/stores/preferences'
import type { ReaderHorizontalAlign, ReaderPreferences, ReaderTextAlign } from '@/types/api'
import ReaderSchemePicker from './ReaderSchemePicker.vue'
import ReaderSlider from './ReaderSlider.vue'
import ReaderStylePreview from './ReaderStylePreview.vue'
import ReaderToolbarSettings from './ReaderToolbarSettings.vue'

const props = withDefaults(
  defineProps<{
    showFlowMode?: boolean
    showMetrics?: boolean
    compact?: boolean
  }>(),
  {
    showFlowMode: true,
    showMetrics: true,
    compact: true,
  },
)

const { t } = useI18n()
const preferencesStore = usePreferencesStore()
const appearance = useReaderAppearance()
const reader = computed(() => preferencesStore.reader)
const margins = [
  { key: 'margin_top_px', label: 'marginTop', value: appearance.marginTopPx },
  { key: 'margin_bottom_px', label: 'marginBottom', value: appearance.marginBottomPx },
  { key: 'margin_left_px', label: 'marginLeft', value: appearance.marginLeftPx },
  { key: 'margin_right_px', label: 'marginRight', value: appearance.marginRightPx },
] as const

const flowOptions = computed<SegmentedOption<'paginated' | 'scrolled'>[]>(() => [
  { value: 'paginated', label: t('reader.paginated') },
  { value: 'scrolled', label: t('reader.scrolled') },
])

const textAlignOptions = computed<SegmentedOption<ReaderTextAlign>[]>(() => [
  { value: 'justify', label: t('reader.alignJustify') },
  { value: 'left', label: t('reader.alignLeft') },
])

const chapterAlignOptions = computed<SegmentedOption<ReaderHorizontalAlign>[]>(() => [
  { value: 'left', label: t('reader.alignLeft') },
  { value: 'center', label: t('reader.alignCenter') },
  { value: 'right', label: t('reader.alignRight') },
])

const previewStatus = computed<ReaderLiveStatus>(() => ({
  bookTitle: t('reader.previewBookTitle'),
  volumeTitle: t('reader.previewVolumeTitle'),
  chapterTitle: t('reader.previewChapterTitle'),
  chapterIndex: 0,
  totalChapters: 24,
  chapterPage: 2,
  chapterTotalPages: 8,
  chapterPercent: 25,
  bookPage: 14,
  bookTotalPages: 192,
  bookPercent: 7.3,
}))

function updatePref(patch: Partial<ReaderPreferences>, immediate = false): void {
  preferencesStore.updateReaderPreferences(
    patch,
    immediate ? { immediate: true, notifyOnError: true } : undefined,
  )
}

function isPresetActive(preset: ReaderPaperPreset): boolean {
  return (
    (appearance.customBgColor.value ?? null) === preset.bgColor &&
    (appearance.customTextColor.value ?? null) === preset.textColor
  )
}

function applyPaperPreset(preset: ReaderPaperPreset): void {
  updatePref(
    {
      bg_color: preset.bgColor,
      text_color: preset.textColor,
    },
    true,
  )
}

const hasCustomColors = computed(
  () => appearance.customBgColor.value !== null || appearance.customTextColor.value !== null,
)

const activePaper = computed(() => READER_PAPER_PRESETS.find(isPresetActive))

const isModifiedFromDefaults = computed(() => {
  const r = preferencesStore.reader
  const d = DEFAULT_BOOK_PREFS
  return (
    r.font_family !== d.font_family ||
    r.font_size !== d.font_size ||
    r.font_weight !== d.font_weight ||
    r.line_height !== d.line_height ||
    r.paragraph_indent_em !== d.paragraph_indent_em ||
    r.letter_spacing_em !== d.letter_spacing_em ||
    r.paragraph_spacing_px !== d.paragraph_spacing_px ||
    r.chapter_spacing_px !== d.chapter_spacing_px ||
    r.text_align !== d.text_align ||
    r.margin_top_px !== d.margin_top_px ||
    r.margin_bottom_px !== d.margin_bottom_px ||
    r.margin_left_px !== d.margin_left_px ||
    r.margin_right_px !== d.margin_right_px ||
    r.chapter_align !== d.chapter_align ||
    r.chapter_font_size !== d.chapter_font_size ||
    r.chapter_show_volume !== d.chapter_show_volume ||
    JSON.stringify(cloneToolbarConfig(r.toolbar)) !== JSON.stringify(DEFAULT_READER_TOOLBAR) ||
    Boolean(r.text_color) ||
    Boolean(r.bg_color) ||
    (props.showFlowMode && r.flow !== d.flow)
  )
})

function resetTypographyDefaults(): void {
  updatePref(
    {
      font_family: DEFAULT_BOOK_PREFS.font_family,
      font_size: DEFAULT_BOOK_PREFS.font_size,
      font_weight: DEFAULT_BOOK_PREFS.font_weight,
      line_height: DEFAULT_BOOK_PREFS.line_height,
      paragraph_indent_em: DEFAULT_BOOK_PREFS.paragraph_indent_em,
      letter_spacing_em: DEFAULT_BOOK_PREFS.letter_spacing_em,
      paragraph_spacing_px: DEFAULT_BOOK_PREFS.paragraph_spacing_px,
      chapter_spacing_px: DEFAULT_BOOK_PREFS.chapter_spacing_px,
      text_align: DEFAULT_BOOK_PREFS.text_align,
      margin_px: DEFAULT_BOOK_PREFS.margin_px,
      margin_top_px: DEFAULT_BOOK_PREFS.margin_top_px,
      margin_bottom_px: DEFAULT_BOOK_PREFS.margin_bottom_px,
      margin_left_px: DEFAULT_BOOK_PREFS.margin_left_px,
      margin_right_px: DEFAULT_BOOK_PREFS.margin_right_px,
      chapter_align: DEFAULT_BOOK_PREFS.chapter_align,
      chapter_font_size: DEFAULT_BOOK_PREFS.chapter_font_size,
      chapter_show_volume: DEFAULT_BOOK_PREFS.chapter_show_volume,
      toolbar: cloneToolbarConfig(DEFAULT_READER_TOOLBAR),
      text_color: null,
      bg_color: null,
      ...(props.showFlowMode ? { flow: DEFAULT_BOOK_PREFS.flow } : {}),
    },
    true,
  )
}
</script>

<template>
  <div class="@container/typography min-w-0 space-y-4 wrap-anywhere">
    <ReaderSchemePicker :can-reset="isModifiedFromDefaults" @reset="resetTypographyDefaults" />
    <div class="grid min-w-0 grid-cols-1 gap-4" :class="{ '@min-[42rem]/typography:grid-cols-2': !compact }">
      <div v-if="!compact" class="min-w-0 @min-[42rem]/typography:sticky @min-[42rem]/typography:top-3 @min-[42rem]/typography:self-start">
        <ReaderStylePreview :status="previewStatus" />
      </div>
      <div class="@container/controls min-w-0 space-y-4">
        <section v-if="showMetrics || showFlowMode" class="space-y-3 rounded-xl border bg-card p-3.5">
          <template v-if="showMetrics">
            <ReaderSlider
              :label="t('reader.fontSize')" :model-value="appearance.fontSizePx.value"
              :min="12" :max="40" @update:model-value="updatePref({ font_size: $event })"
            />
            <ReaderSlider
              :label="t('reader.lineHeight')" :model-value="appearance.lineHeight.value"
              :min="1.2" :max="2.6" :step="0.05" :decimals="2" unit=""
              @update:model-value="updatePref({ line_height: $event })"
            />
          </template>
          <div v-if="showFlowMode" class="space-y-2">
            <p class="text-sm">{{ t('reader.flowMode') }}</p>
            <SegmentedControl
              :aria-label="t('reader.flowMode')" :model-value="reader.flow" :options="flowOptions" full-width
              @update:model-value="updatePref({ flow: $event }, true)"
            />
          </div>
        </section>
        <AccordionRoot type="single" collapsible class="divide-y rounded-xl border bg-card">
          <SettingsSection value="text" :icon="LuType" :title="t('reader.tabTypography')">
            <div class="space-y-2">
              <p class="text-sm">{{ t('reader.fontFamily') }}</p>
              <FontPickerField
                :model-value="reader.font_family" allow-inherit :compact="compact"
                :aria-label="t('reader.fontFamily')"
                @update:model-value="updatePref({ font_family: $event }, true)"
              />
            </div>
            <SegmentedControl
              :aria-label="t('reader.textAlign')" :model-value="appearance.textAlign.value"
              :options="textAlignOptions" full-width @update:model-value="updatePref({ text_align: $event }, true)"
            />
            <template v-if="showMetrics">
              <ReaderSlider
                :label="t('reader.fontWeight')" :model-value="appearance.fontWeight.value"
                :min="300" :max="700" :step="100" unit="" @update:model-value="updatePref({ font_weight: $event })"
              />
              <ReaderSlider
                :label="t('reader.letterSpacing')" :model-value="appearance.letterSpacingEm.value"
                :min="-0.05" :max="0.3" :step="0.01" :decimals="2" unit="em"
                @update:model-value="updatePref({ letter_spacing_em: $event })"
              />
              <ReaderSlider
                :label="t('reader.paragraphIndent')" :model-value="appearance.paragraphIndentEm.value"
                :min="0" :max="4" :step="0.5" :decimals="1" unit="em"
                @update:model-value="updatePref({ paragraph_indent_em: $event })"
              />
              <ReaderSlider
                :label="t('reader.paragraphSpacing')" :model-value="appearance.paragraphSpacingPx.value"
                :min="0" :max="48" :step="2" @update:model-value="updatePref({ paragraph_spacing_px: $event })"
              />
            </template>
          </SettingsSection>
          <SettingsSection
            value="colors" :icon="LuPalette" :title="t('reader.colorSchemeLabel')"
            :summary="activePaper ? t(`reader.presets.${activePaper.id}`) : t('reader.customColors')"
          >
            <div class="grid grid-cols-[repeat(auto-fit,minmax(min(100%,6.5rem),1fr))] gap-2">
              <button
                v-for="preset in READER_PAPER_PRESETS" :key="preset.id" type="button"
                :aria-pressed="isPresetActive(preset)"
                class="flex min-h-10 cursor-pointer items-center justify-center gap-1 rounded-lg border px-2 text-xs font-medium aria-pressed:ring-1 aria-pressed:ring-primary"
                :style="{ backgroundColor: preset.previewBg, color: preset.previewFg }"
                @click="applyPaperPreset(preset)"
              >
                <LuCheck v-if="isPresetActive(preset)" class="size-3.5 shrink-0" aria-hidden="true" />
                {{ t(`reader.presets.${preset.id}`) }}
              </button>
            </div>
            <div class="flex items-center justify-between gap-2 text-sm">
              <span>{{ t('reader.textColor') }}</span>
              <AppColorPicker :model-value="appearance.resolvedTextColor.value" @update:model-value="updatePref({ text_color: $event })" />
            </div>
            <div class="flex items-center justify-between gap-2 text-sm">
              <span>{{ t('reader.bgColor') }}</span>
              <AppColorPicker :model-value="appearance.resolvedBgColor.value" @update:model-value="updatePref({ bg_color: $event })" />
            </div>
            <Button v-if="hasCustomColors" size="sm" variant="ghost" @click="updatePref({ text_color: null, bg_color: null }, true)">
              {{ t('reader.resetColors') }}
            </Button>
          </SettingsSection>
          <SettingsSection v-if="showMetrics" value="margins" :icon="LuScaling" :title="t('reader.marginsHeading')">
            <div class="grid grid-cols-1 gap-3 @min-[22rem]/controls:grid-cols-2">
              <ReaderSlider
                v-for="margin in margins" :key="margin.key" :label="t(`reader.${margin.label}`)"
                :model-value="margin.value.value" :min="0" :max="120" :step="4"
                @update:model-value="updatePref(margin.key === 'margin_left_px'
                  ? { margin_left_px: $event, margin_px: $event } : { [margin.key]: $event })"
              />
            </div>
          </SettingsSection>
          <SettingsSection
            value="heading" :icon="LuHeading" :title="t('reader.chapterHeadingSection')"
            :summary="`${appearance.chapterFontSizePx.value} px`"
          >
            <SegmentedControl
              :aria-label="t('reader.chapterAlign')" :model-value="appearance.chapterAlign.value"
              :options="chapterAlignOptions" full-width @update:model-value="updatePref({ chapter_align: $event }, true)"
            />
            <ReaderSlider
              :label="t('reader.chapterFontSize')" :model-value="appearance.chapterFontSizePx.value"
              :min="14" :max="44" @update:model-value="updatePref({ chapter_font_size: $event })"
            />
            <ReaderSlider
              v-if="showMetrics" :label="t('reader.chapterSpacing')" :model-value="appearance.chapterSpacingPx.value"
              :min="0" :max="96" :step="4" @update:model-value="updatePref({ chapter_spacing_px: $event })"
            />
            <label class="flex min-h-10 cursor-pointer items-center justify-between gap-2 text-sm">
              {{ t('reader.chapterShowVolume') }}
              <Switch :model-value="appearance.chapterShowVolume.value" @update:model-value="updatePref({ chapter_show_volume: $event }, true)" />
            </label>
          </SettingsSection>
          <SettingsSection
            value="toolbar" :icon="LuPanelTop" :title="t('reader.toolbarSection')"
            :summary="reader.toolbar.enabled ? t('reader.toolbarOn') : t('reader.toolbarOff')"
          >
            <ReaderToolbarSettings :status="previewStatus" />
          </SettingsSection>
        </AccordionRoot>
      </div>
    </div>
  </div>
</template>
