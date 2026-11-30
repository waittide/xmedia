<script setup lang="ts">
import { computed, ref } from 'vue'
import {
  LuCheck,
  LuChevronLeft,
  LuChevronRight,
  LuCopy,
  LuDownload,
  LuPencil,
  LuPlus,
  LuRotateCw,
  LuTrash2,
  LuUpload,
  LuX,
} from 'vue-icons-plus/lu'
import FontPickerField from '@/components/FontPickerField.vue'
import {
  AppCheckbox,
  AppColorPicker,
  AppSlider,
  MdButton,
  MdIconButton,
  MdSegmentedButton,
  MdSwitch,
  MdTextField,
  type SegmentedOption,
} from '@/components/ui'
import ReaderStatusToolbar from '@/domains/book/components/reader/ReaderStatusToolbar.vue'
import {
  READER_PAPER_PRESETS,
  useReaderAppearance,
  type ReaderPaperPreset,
} from '@/domains/book/composables/useReaderAppearance'
import { useBookI18n as useI18n } from '@/domains/book/i18n'
import {
  ALL_READER_TOOLBAR_SLOTS,
  ALL_READER_TOOLBAR_WIDGETS,
  DEFAULT_READER_TOOLBAR,
  cloneToolbarConfig,
  type ReaderLiveStatus,
} from '@/domains/book/readerSchemes'
import { DEFAULT_BOOK_PREFS, usePreferencesStore } from '@/stores/preferences'
import { useSnackbarStore } from '@/stores/snackbar'
import type {
  BookProgressDisplayMode,
  ChapterProgressDisplayMode,
  ReaderHorizontalAlign,
  ReaderPreferences,
  ReaderScheme,
  ReaderTextAlign,
  ReaderToolbarConfig,
  ReaderToolbarSlotKey,
  ReaderToolbarWidget,
} from '@/types/api'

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
const snackbarStore = useSnackbarStore()
const appearance = useReaderAppearance()

const activeCompactTab = ref<'typography' | 'toolbar'>('typography')
const schemeEditMode = ref<'none' | 'create' | 'rename'>('none')
const schemeDraftName = ref('')
const importInputRef = ref<HTMLInputElement | null>(null)
const openAddSlot = ref<ReaderToolbarSlotKey | null>(null)

const schemes = computed<ReaderScheme[]>(() => preferencesStore.reader.schemes ?? [])
const activeSchemeId = computed<string | null>(
  () => preferencesStore.reader.active_scheme_id ?? schemes.value[0]?.id ?? null,
)
const activeScheme = computed<ReaderScheme | null>(
  () => schemes.value.find((s) => s.id === activeSchemeId.value) ?? schemes.value[0] ?? null,
)

const compactTabOptions = computed<SegmentedOption<'typography' | 'toolbar'>[]>(() => [
  { value: 'typography', label: t('reader.tabTypography') },
  { value: 'toolbar', label: t('reader.tabToolbar') },
])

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

const chapterProgressOptions = computed<SegmentedOption<ChapterProgressDisplayMode>[]>(() => [
  { value: 'pages', label: t('reader.progressPages') },
  { value: 'percent', label: t('reader.progressPercent') },
])

const bookProgressOptions = computed<SegmentedOption<BookProgressDisplayMode>[]>(() => [
  { value: 'percent', label: t('reader.progressPercent') },
  { value: 'chapters', label: t('reader.progressChapters') },
  { value: 'pages', label: t('reader.progressPages') },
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

function updateToolbar(patch: Partial<ReaderToolbarConfig>, immediate = true): void {
  const nextToolbar: ReaderToolbarConfig = {
    ...cloneToolbarConfig(preferencesStore.reader.toolbar),
    ...patch,
  }
  updatePref({ toolbar: nextToolbar }, immediate)
}

function flushSync(): void {
  void preferencesStore.flushPendingSync()
}

function startCreateScheme(): void {
  schemeEditMode.value = 'create'
  schemeDraftName.value = ''
}

function startRenameScheme(): void {
  if (!activeScheme.value) return
  schemeEditMode.value = 'rename'
  schemeDraftName.value = activeScheme.value.name
}

function cancelSchemeInput(): void {
  schemeEditMode.value = 'none'
  schemeDraftName.value = ''
}

function submitSchemeInput(): void {
  const clean = schemeDraftName.value.trim()
  if (!clean) return
  if (schemeEditMode.value === 'create') {
    const created = preferencesStore.createReaderScheme(clean)
    if (created) {
      snackbarStore.show(t('reader.schemeCreatedToast', { name: created.name }))
    }
  } else if (schemeEditMode.value === 'rename' && activeScheme.value) {
    if (preferencesStore.renameReaderScheme(activeScheme.value.id, clean)) {
      snackbarStore.show(t('reader.schemeRenamedToast', { name: clean }))
    }
  }
  cancelSchemeInput()
}

function handleDuplicateScheme(): void {
  const cur = activeScheme.value
  if (!cur) return
  const copyName = `${cur.name} ${t('reader.schemeCopySuffix')}`
  const cloned = preferencesStore.duplicateReaderScheme(cur.id, copyName)
  if (cloned) {
    snackbarStore.show(t('reader.schemeCreatedToast', { name: cloned.name }))
  }
}

function handleDeleteScheme(): void {
  const cur = activeScheme.value
  if (!cur || schemes.value.length <= 1) return
  if (preferencesStore.deleteReaderScheme(cur.id)) {
    snackbarStore.show(t('reader.schemeDeletedToast'))
  }
}

function handleExportSchemes(): void {
  const payload = JSON.stringify({ schemes: schemes.value }, null, 2)
  const blob = new Blob([payload], { type: 'application/json;charset=utf-8' })
  const url = URL.createObjectURL(blob)
  const a = document.createElement('a')
  a.href = url
  a.download = 'xmedia-reader-schemes.json'
  document.body.appendChild(a)
  a.click()
  document.body.removeChild(a)
  URL.revokeObjectURL(url)
  snackbarStore.show(t('reader.schemeExportedToast'))
}

async function handleImportFileChange(ev: Event): Promise<void> {
  const input = ev.target as HTMLInputElement | null
  const file = input?.files?.[0]
  if (input) input.value = ''
  if (!file) return
  try {
    const text = await file.text()
    const count = preferencesStore.importReaderSchemes(text)
    if (count > 0) {
      snackbarStore.show(t('reader.schemeImportedToast', { count }))
    } else {
      snackbarStore.show({ message: t('reader.schemeImportError'), tone: 'error' })
    }
  } catch {
    snackbarStore.show({ message: t('reader.schemeImportError'), tone: 'error' })
  }
}

function getSlotWidgets(slot: ReaderToolbarSlotKey): ReaderToolbarWidget[] {
  return preferencesStore.reader.toolbar[slot] ?? []
}

function getAvailableWidgetsForSlot(slot: ReaderToolbarSlotKey): ReaderToolbarWidget[] {
  const current = new Set(getSlotWidgets(slot))
  return ALL_READER_TOOLBAR_WIDGETS.filter((w) => !current.has(w))
}

function addWidgetToSlot(slot: ReaderToolbarSlotKey, widget: ReaderToolbarWidget): void {
  const cur = [...getSlotWidgets(slot)]
  if (!cur.includes(widget)) {
    cur.push(widget)
    updateToolbar({ [slot]: cur }, true)
  }
  if (getAvailableWidgetsForSlot(slot).length === 0) {
    openAddSlot.value = null
  }
}

function removeWidgetFromSlot(slot: ReaderToolbarSlotKey, idx: number): void {
  const cur = [...getSlotWidgets(slot)]
  cur.splice(idx, 1)
  updateToolbar({ [slot]: cur }, true)
}

function moveWidgetInSlot(slot: ReaderToolbarSlotKey, idx: number, delta: -1 | 1): void {
  const cur = [...getSlotWidgets(slot)]
  const target = idx + delta
  if (target < 0 || target >= cur.length) return
  const [moved] = cur.splice(idx, 1)
  if (!moved) return
  cur.splice(target, 0, moved)
  updateToolbar({ [slot]: cur }, true)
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
  <div :class="compact ? 'space-y-4' : 'space-y-6'">
    <!-- 1. Reading Schemes Bar (Shared in both Settings and Reader Sheet) -->
    <section
      data-reader-schemes
      class="space-y-3 rounded-corner-lg bg-surface-container p-3.5 sm:p-4"
    >
      <div class="flex flex-wrap items-center justify-between gap-2">
        <span class="text-title-small text-on-surface">
          {{ t('reader.schemesSection') }}
        </span>

        <div class="flex flex-wrap items-center gap-1">
          <button
            type="button"
            class="md-state text-label-small inline-flex h-7 cursor-pointer items-center gap-1 rounded-corner-full bg-secondary-container px-2.5 text-on-secondary-container"
            @click="startCreateScheme"
          >
            <LuPlus class="h-3.5 w-3.5" aria-hidden="true" />
            <span>{{ t('reader.schemeNewBtn') }}</span>
          </button>
          <button
            type="button"
            class="md-state text-label-small inline-flex h-7 cursor-pointer items-center gap-1 rounded-corner-full px-2.5 text-on-surface-variant hover:bg-surface-container-high hover:text-on-surface"
            @click="handleDuplicateScheme"
          >
            <LuCopy class="h-3.5 w-3.5" aria-hidden="true" />
            <span>{{ t('reader.schemeCopyBtn') }}</span>
          </button>
          <button
            type="button"
            class="md-state text-label-small inline-flex h-7 cursor-pointer items-center gap-1 rounded-corner-full px-2.5 text-on-surface-variant hover:bg-surface-container-high hover:text-on-surface"
            @click="startRenameScheme"
          >
            <LuPencil class="h-3.5 w-3.5" aria-hidden="true" />
            <span>{{ t('reader.schemeRenameBtn') }}</span>
          </button>
          <button
            type="button"
            :disabled="schemes.length <= 1"
            class="md-state text-label-small inline-flex h-7 cursor-pointer items-center gap-1 rounded-corner-full px-2.5 text-on-surface-variant hover:bg-error-container hover:text-on-error-container disabled:pointer-events-none disabled:opacity-40"
            @click="handleDeleteScheme"
          >
            <LuTrash2 class="h-3.5 w-3.5" aria-hidden="true" />
            <span>{{ t('reader.schemeDeleteBtn') }}</span>
          </button>
          <button
            type="button"
            class="md-state text-label-small inline-flex h-7 cursor-pointer items-center gap-1 rounded-corner-full px-2.5 text-on-surface-variant hover:bg-surface-container-high hover:text-on-surface"
            @click="importInputRef?.click()"
          >
            <LuUpload class="h-3.5 w-3.5" aria-hidden="true" />
            <span>{{ t('reader.schemeImportBtn') }}</span>
          </button>
          <button
            type="button"
            class="md-state text-label-small inline-flex h-7 cursor-pointer items-center gap-1 rounded-corner-full px-2.5 text-on-surface-variant hover:bg-surface-container-high hover:text-on-surface"
            @click="handleExportSchemes"
          >
            <LuDownload class="h-3.5 w-3.5" aria-hidden="true" />
            <span>{{ t('reader.schemeExportBtn') }}</span>
          </button>
          <input
            ref="importInputRef"
            type="file"
            accept=".json,application/json"
            class="hidden"
            @change="handleImportFileChange"
          />
        </div>
      </div>

      <!-- Inline Create / Rename Form -->
      <form
        v-if="schemeEditMode !== 'none'"
        class="flex items-center gap-2 pt-0.5"
        @submit.prevent="submitSchemeInput"
      >
        <div class="min-w-0 flex-1">
          <MdTextField
            v-model="schemeDraftName"
            size="sm"
            maxlength="64"
            autofocus
            :placeholder="t('reader.schemeNamePlaceholder')"
            :aria-label="t('reader.schemeNamePlaceholder')"
          />
        </div>
        <MdButton type="submit" variant="filled" size="sm" :disabled="!schemeDraftName.trim()">
          {{ t('reader.schemeSaveBtn') }}
        </MdButton>
        <MdIconButton
          size="sm"
          variant="standard"
          :icon="LuX"
          :aria-label="t('detail.cancel')"
          @click="cancelSchemeInput"
        />
      </form>

      <!-- Scheme Pills -->
      <div class="flex flex-wrap items-center gap-2">
        <button
          v-for="scheme in schemes"
          :key="scheme.id"
          type="button"
          :data-scheme-id="scheme.id"
          :aria-pressed="scheme.id === activeSchemeId"
          class="md-state text-label-medium inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-corner-full border px-3.5 transition-colors"
          :class="
            scheme.id === activeSchemeId
              ? 'border-primary bg-primary-container font-medium text-on-primary-container'
              : 'border-outline-variant bg-surface-container-low text-on-surface-variant hover:border-outline hover:text-on-surface'
          "
          @click="preferencesStore.selectReaderScheme(scheme.id)"
        >
          <LuCheck
            v-if="scheme.id === activeSchemeId"
            class="h-3.5 w-3.5 shrink-0"
            aria-hidden="true"
          />
          <span class="max-w-44 truncate">{{ scheme.name }}</span>
        </button>
      </div>
    </section>

    <!-- Full Settings Live Preview Card (Desktop / Book Settings Page) -->
    <section
      v-if="!compact"
      class="overflow-hidden rounded-corner-lg border border-outline-variant/45 shadow-xs"
      :style="{
        backgroundColor: appearance.resolvedBgColor.value,
        color: appearance.resolvedTextColor.value,
      }"
    >
      <div class="px-4 py-2">
        <ReaderStatusToolbar position="top" :status="previewStatus" preview-mode />
      </div>

      <div
        class="border-y border-current/10 px-6 py-5"
        :style="{
          fontFamily: appearance.fontStack.value,
        }"
      >
        <div
          :style="{
            textAlign: appearance.chapterAlign.value,
            marginBottom: `${Math.min(40, appearance.chapterSpacingPx.value)}px`,
          }"
        >
          <span
            v-if="appearance.chapterShowVolume.value"
            class="text-label-small mb-1.5 inline-block rounded-corner-full bg-current/10 px-2.5 py-0.5 opacity-80"
          >
            {{ previewStatus.volumeTitle }}
          </span>
          <h4
            class="leading-snug font-semibold"
            :style="{ fontSize: `${appearance.chapterFontSizePx.value}px` }"
          >
            {{ previewStatus.chapterTitle }}
          </h4>
        </div>

        <div
          :style="{
            fontSize: `${appearance.fontSizePx.value}px`,
            fontWeight: appearance.fontWeight.value,
            lineHeight: String(appearance.lineHeight.value),
            letterSpacing: `${appearance.letterSpacingEm.value}em`,
            textAlign: appearance.textAlign.value,
          }"
        >
          <p
            :style="{
              textIndent: `${appearance.paragraphIndentEm.value}em`,
              marginBottom: `${appearance.paragraphSpacingPx.value}px`,
            }"
          >
            {{ t('reader.previewParagraph1') }}
          </p>
          <p :style="{ textIndent: `${appearance.paragraphIndentEm.value}em` }">
            {{ t('reader.previewParagraph2') }}
          </p>
        </div>
      </div>

      <div class="px-4 py-2">
        <ReaderStatusToolbar position="bottom" :status="previewStatus" preview-mode />
      </div>
    </section>

    <!-- Compact Mode Switcher (Reader Drawer Only) -->
    <MdSegmentedButton
      v-if="compact"
      v-model="activeCompactTab"
      :options="compactTabOptions"
      size="sm"
      full-width
    />

    <!-- 2. Typography, Theme & Chapter Heading Section -->
    <div
      v-if="!compact || activeCompactTab === 'typography'"
      :class="compact ? 'space-y-4' : 'space-y-6'"
    >
      <!-- Flow Mode, Text Align & Font Family -->
      <div :class="compact ? 'space-y-3.5' : 'grid grid-cols-1 gap-4 sm:grid-cols-2 lg:gap-x-8'">
        <div v-if="showFlowMode" class="space-y-1.5">
          <label class="text-label-medium block text-on-surface-variant">
            {{ t('reader.flowMode') }}
          </label>
          <MdSegmentedButton
            :model-value="preferencesStore.reader.flow"
            :options="flowOptions"
            :size="compact ? 'sm' : 'md'"
            full-width
            @update:model-value="(v) => updatePref({ flow: v }, true)"
          />
        </div>

        <div class="space-y-1.5">
          <label class="text-label-medium block text-on-surface-variant">
            {{ t('reader.textAlign') }}
          </label>
          <MdSegmentedButton
            :model-value="appearance.textAlign.value"
            :options="textAlignOptions"
            :size="compact ? 'sm' : 'md'"
            full-width
            @update:model-value="(v) => updatePref({ text_align: v }, true)"
          />
        </div>

        <div class="space-y-1.5 sm:col-span-2">
          <label class="text-label-medium block text-on-surface-variant">
            {{ t('reader.fontFamily') }}
          </label>
          <FontPickerField
            :model-value="preferencesStore.reader.font_family"
            allow-inherit
            :compact="compact"
            :aria-label="t('reader.fontFamily')"
            @update:model-value="(v) => updatePref({ font_family: v }, true)"
          />
        </div>
      </div>

      <!-- Colors: Paper Presets + Independent Text & Background Color Pickers -->
      <div class="space-y-2.5 rounded-corner-md bg-surface-container p-3.5">
        <div class="flex items-center justify-between gap-2">
          <span class="text-label-medium text-on-surface-variant">
            {{ t('reader.colorSchemeLabel') }}
          </span>
          <button
            v-if="hasCustomColors"
            type="button"
            class="md-state text-label-small inline-flex cursor-pointer items-center gap-1 rounded-corner-full px-2 py-0.5 text-primary"
            @click="updatePref({ text_color: null, bg_color: null }, true)"
          >
            <LuRotateCw class="h-3 w-3" aria-hidden="true" />
            <span>{{ t('reader.resetColors') }}</span>
          </button>
        </div>

        <div class="flex flex-wrap items-center gap-2">
          <button
            v-for="preset in READER_PAPER_PRESETS"
            :key="preset.id"
            type="button"
            :aria-pressed="isPresetActive(preset)"
            class="md-state text-label-small inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-corner-full border px-3 transition-colors"
            :class="
              isPresetActive(preset)
                ? 'border-primary ring-1 ring-primary'
                : 'border-outline-variant hover:border-outline'
            "
            :style="{
              backgroundColor: preset.previewBg,
              color: preset.previewFg,
            }"
            @click="applyPaperPreset(preset)"
          >
            <LuCheck v-if="isPresetActive(preset)" class="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
            <span>{{ t(`reader.presets.${preset.id}`) }}</span>
          </button>
        </div>

        <div class="grid grid-cols-2 gap-3 pt-1">
          <div class="flex items-center justify-between gap-2 rounded-corner-sm bg-surface-container-low px-3 py-2">
            <span class="text-label-medium truncate text-on-surface-variant">
              {{ t('reader.textColor') }}
            </span>
            <div class="flex shrink-0 items-center gap-1.5">
              <span class="text-label-small hidden font-mono uppercase text-on-surface-variant sm:inline">
                {{ appearance.resolvedTextColor.value }}
              </span>
              <AppColorPicker
                :model-value="appearance.resolvedTextColor.value"
                @update:model-value="(hex) => updatePref({ text_color: hex })"
              />
            </div>
          </div>

          <div class="flex items-center justify-between gap-2 rounded-corner-sm bg-surface-container-low px-3 py-2">
            <span class="text-label-medium truncate text-on-surface-variant">
              {{ t('reader.bgColor') }}
            </span>
            <div class="flex shrink-0 items-center gap-1.5">
              <span class="text-label-small hidden font-mono uppercase text-on-surface-variant sm:inline">
                {{ appearance.resolvedBgColor.value }}
              </span>
              <AppColorPicker
                :model-value="appearance.resolvedBgColor.value"
                @update:model-value="(hex) => updatePref({ bg_color: hex })"
              />
            </div>
          </div>
        </div>
      </div>

      <!-- Typography Spacing: Font Size, Weight, Indent, Letter Spacing, Line Height, Paragraph & Chapter Spacing -->
      <div
        v-if="showMetrics"
        :class="compact ? 'space-y-3.5' : 'grid grid-cols-1 gap-4 sm:grid-cols-2 lg:gap-x-8'"
      >
        <div class="space-y-1">
          <div class="flex items-center justify-between">
            <span class="text-label-medium text-on-surface-variant">{{ t('reader.fontSize') }}</span>
            <span class="text-label-medium font-mono tabular-nums text-on-surface">
              {{ appearance.fontSizePx.value }} px
            </span>
          </div>
          <AppSlider
            :model-value="appearance.fontSizePx.value"
            :min="12"
            :max="40"
            :step="1"
            :aria-label="t('reader.fontSize')"
            @update:model-value="(v) => updatePref({ font_size: v })"
            @commit="flushSync"
          />
        </div>

        <div class="space-y-1">
          <div class="flex items-center justify-between">
            <span class="text-label-medium text-on-surface-variant">{{ t('reader.fontWeight') }}</span>
            <span class="text-label-medium font-mono tabular-nums text-on-surface">
              {{ appearance.fontWeight.value }}
            </span>
          </div>
          <AppSlider
            :model-value="appearance.fontWeight.value"
            :min="300"
            :max="700"
            :step="100"
            :aria-label="t('reader.fontWeight')"
            @update:model-value="(v) => updatePref({ font_weight: v })"
            @commit="flushSync"
          />
        </div>

        <div class="space-y-1">
          <div class="flex items-center justify-between">
            <span class="text-label-medium text-on-surface-variant">{{ t('reader.paragraphIndent') }}</span>
            <span class="text-label-medium font-mono tabular-nums text-on-surface">
              {{ appearance.paragraphIndentEm.value.toFixed(1) }} em
            </span>
          </div>
          <AppSlider
            :model-value="appearance.paragraphIndentEm.value"
            :min="0"
            :max="4"
            :step="0.5"
            :aria-label="t('reader.paragraphIndent')"
            @update:model-value="(v) => updatePref({ paragraph_indent_em: Number(v.toFixed(1)) })"
            @commit="flushSync"
          />
        </div>

        <div class="space-y-1">
          <div class="flex items-center justify-between">
            <span class="text-label-medium text-on-surface-variant">{{ t('reader.letterSpacing') }}</span>
            <span class="text-label-medium font-mono tabular-nums text-on-surface">
              {{ appearance.letterSpacingEm.value.toFixed(2) }} em
            </span>
          </div>
          <AppSlider
            :model-value="appearance.letterSpacingEm.value"
            :min="-0.05"
            :max="0.3"
            :step="0.01"
            :aria-label="t('reader.letterSpacing')"
            @update:model-value="(v) => updatePref({ letter_spacing_em: Number(v.toFixed(2)) })"
            @commit="flushSync"
          />
        </div>

        <div class="space-y-1">
          <div class="flex items-center justify-between">
            <span class="text-label-medium text-on-surface-variant">{{ t('reader.lineHeight') }}</span>
            <span class="text-label-medium font-mono tabular-nums text-on-surface">
              {{ appearance.lineHeight.value.toFixed(2) }}
            </span>
          </div>
          <AppSlider
            :model-value="appearance.lineHeight.value"
            :min="1.2"
            :max="2.6"
            :step="0.05"
            :aria-label="t('reader.lineHeight')"
            @update:model-value="(v) => updatePref({ line_height: Number(v.toFixed(2)) })"
            @commit="flushSync"
          />
        </div>

        <div class="space-y-1">
          <div class="flex items-center justify-between">
            <span class="text-label-medium text-on-surface-variant">{{ t('reader.paragraphSpacing') }}</span>
            <span class="text-label-medium font-mono tabular-nums text-on-surface">
              {{ appearance.paragraphSpacingPx.value }} px
            </span>
          </div>
          <AppSlider
            :model-value="appearance.paragraphSpacingPx.value"
            :min="0"
            :max="48"
            :step="2"
            :aria-label="t('reader.paragraphSpacing')"
            @update:model-value="(v) => updatePref({ paragraph_spacing_px: v })"
            @commit="flushSync"
          />
        </div>

        <div class="space-y-1">
          <div class="flex items-center justify-between">
            <span class="text-label-medium text-on-surface-variant">{{ t('reader.chapterSpacing') }}</span>
            <span class="text-label-medium font-mono tabular-nums text-on-surface">
              {{ appearance.chapterSpacingPx.value }} px
            </span>
          </div>
          <AppSlider
            :model-value="appearance.chapterSpacingPx.value"
            :min="0"
            :max="96"
            :step="4"
            :aria-label="t('reader.chapterSpacing')"
            @update:model-value="(v) => updatePref({ chapter_spacing_px: v })"
            @commit="flushSync"
          />
        </div>
      </div>

      <!-- 4-Side Page Margins: Top, Bottom, Left, Right -->
      <div v-if="showMetrics" class="space-y-2.5">
        <span class="text-label-medium block text-on-surface-variant">
          {{ t('reader.marginsHeading') }}
        </span>
        <div class="grid grid-cols-2 gap-x-4 gap-y-3" :class="compact ? '' : 'lg:grid-cols-4'">
          <div class="space-y-1">
            <div class="flex items-center justify-between">
              <span class="text-label-small text-on-surface-variant">{{ t('reader.marginTop') }}</span>
              <span class="text-label-small font-mono tabular-nums text-on-surface">
                {{ appearance.marginTopPx.value }} px
              </span>
            </div>
            <AppSlider
              :model-value="appearance.marginTopPx.value"
              :min="0"
              :max="120"
              :step="4"
              :aria-label="t('reader.marginTop')"
              @update:model-value="(v) => updatePref({ margin_top_px: v })"
              @commit="flushSync"
            />
          </div>

          <div class="space-y-1">
            <div class="flex items-center justify-between">
              <span class="text-label-small text-on-surface-variant">{{ t('reader.marginBottom') }}</span>
              <span class="text-label-small font-mono tabular-nums text-on-surface">
                {{ appearance.marginBottomPx.value }} px
              </span>
            </div>
            <AppSlider
              :model-value="appearance.marginBottomPx.value"
              :min="0"
              :max="120"
              :step="4"
              :aria-label="t('reader.marginBottom')"
              @update:model-value="(v) => updatePref({ margin_bottom_px: v })"
              @commit="flushSync"
            />
          </div>

          <div class="space-y-1">
            <div class="flex items-center justify-between">
              <span class="text-label-small text-on-surface-variant">{{ t('reader.marginLeft') }}</span>
              <span class="text-label-small font-mono tabular-nums text-on-surface">
                {{ appearance.marginLeftPx.value }} px
              </span>
            </div>
            <AppSlider
              :model-value="appearance.marginLeftPx.value"
              :min="0"
              :max="120"
              :step="4"
              :aria-label="t('reader.marginLeft')"
              @update:model-value="(v) => updatePref({ margin_left_px: v, margin_px: v })"
              @commit="flushSync"
            />
          </div>

          <div class="space-y-1">
            <div class="flex items-center justify-between">
              <span class="text-label-small text-on-surface-variant">{{ t('reader.marginRight') }}</span>
              <span class="text-label-small font-mono tabular-nums text-on-surface">
                {{ appearance.marginRightPx.value }} px
              </span>
            </div>
            <AppSlider
              :model-value="appearance.marginRightPx.value"
              :min="0"
              :max="120"
              :step="4"
              :aria-label="t('reader.marginRight')"
              @update:model-value="(v) => updatePref({ margin_right_px: v })"
              @commit="flushSync"
            />
          </div>
        </div>
      </div>

      <!-- Chapter Heading Settings -->
      <section class="space-y-3.5 rounded-corner-md bg-surface-container p-3.5">
        <span class="text-title-small block text-on-surface">
          {{ t('reader.chapterHeadingSection') }}
        </span>

        <div :class="compact ? 'space-y-3' : 'grid grid-cols-1 gap-4 sm:grid-cols-2'">
          <div class="space-y-1.5">
            <label class="text-label-medium block text-on-surface-variant">
              {{ t('reader.chapterAlign') }}
            </label>
            <MdSegmentedButton
              :model-value="appearance.chapterAlign.value"
              :options="chapterAlignOptions"
              size="sm"
              full-width
              @update:model-value="(v) => updatePref({ chapter_align: v }, true)"
            />
          </div>

          <div class="space-y-1">
            <div class="flex items-center justify-between">
              <span class="text-label-medium text-on-surface-variant">
                {{ t('reader.chapterFontSize') }}
              </span>
              <span class="text-label-medium font-mono tabular-nums text-on-surface">
                {{ appearance.chapterFontSizePx.value }} px
              </span>
            </div>
            <AppSlider
              :model-value="appearance.chapterFontSizePx.value"
              :min="14"
              :max="44"
              :step="1"
              :aria-label="t('reader.chapterFontSize')"
              @update:model-value="(v) => updatePref({ chapter_font_size: v })"
              @commit="flushSync"
            />
          </div>
        </div>

        <AppCheckbox
          :model-value="appearance.chapterShowVolume.value"
          :label="t('reader.chapterShowVolume')"
          @update:model-value="(v) => updatePref({ chapter_show_volume: v }, true)"
        />
      </section>
    </div>

    <!-- 3. 6-Slot Status Toolbar Configurator -->
    <section
      v-if="!compact || activeCompactTab === 'toolbar'"
      data-reader-toolbar-settings
      class="space-y-4 rounded-corner-lg bg-surface-container p-3.5 sm:p-4"
    >
      <div class="flex items-center justify-between gap-3">
        <span class="text-title-small text-on-surface">
          {{ t('reader.toolbarSection') }}
        </span>
        <MdSwitch
          :model-value="preferencesStore.reader.toolbar.enabled"
          :aria-label="t('reader.toolbarEnabled')"
          @update:model-value="(v) => updateToolbar({ enabled: v }, true)"
        />
      </div>

      <!-- Compact Mini Preview -->
      <div
        v-if="compact && preferencesStore.reader.toolbar.enabled"
        class="space-y-1.5 rounded-corner-md border border-outline-variant/40 px-3 py-2"
        :style="{
          backgroundColor: appearance.resolvedBgColor.value,
          color: appearance.resolvedTextColor.value,
        }"
      >
        <ReaderStatusToolbar position="top" :status="previewStatus" preview-mode />
        <div class="border-t border-dashed border-current/15" />
        <ReaderStatusToolbar position="bottom" :status="previewStatus" preview-mode />
      </div>

      <template v-if="preferencesStore.reader.toolbar.enabled">
        <!-- Toolbar Font Size & Color -->
        <div :class="compact ? 'space-y-3' : 'grid grid-cols-1 gap-4 sm:grid-cols-2'">
          <div class="space-y-1">
            <div class="flex items-center justify-between">
              <span class="text-label-medium text-on-surface-variant">
                {{ t('reader.toolbarFontSize') }}
              </span>
              <span class="text-label-medium font-mono tabular-nums text-on-surface">
                {{ preferencesStore.reader.toolbar.font_size }} px
              </span>
            </div>
            <AppSlider
              :model-value="preferencesStore.reader.toolbar.font_size"
              :min="9"
              :max="20"
              :step="1"
              :aria-label="t('reader.toolbarFontSize')"
              @update:model-value="(v) => updateToolbar({ font_size: v }, false)"
              @commit="flushSync"
            />
          </div>

          <div class="flex items-center justify-between gap-2 rounded-corner-sm bg-surface-container-low px-3 py-2">
            <span class="text-label-medium truncate text-on-surface-variant">
              {{ t('reader.toolbarColor') }}
            </span>
            <div class="flex shrink-0 items-center gap-2">
              <button
                v-if="preferencesStore.reader.toolbar.color"
                type="button"
                class="md-state text-label-small cursor-pointer rounded-corner-full px-2 py-0.5 text-primary"
                @click="updateToolbar({ color: null }, true)"
              >
                {{ t('reader.toolbarFollowText') }}
              </button>
              <AppColorPicker
                :model-value="appearance.resolvedToolbarColor.value"
                @update:model-value="(hex) => updateToolbar({ color: hex }, false)"
              />
            </div>
          </div>
        </div>

        <!-- Progress Display Modes -->
        <div :class="compact ? 'space-y-3' : 'grid grid-cols-1 gap-4 sm:grid-cols-2'">
          <div class="space-y-1.5">
            <label class="text-label-medium block text-on-surface-variant">
              {{ t('reader.chapterProgressFormat') }}
            </label>
            <MdSegmentedButton
              :model-value="preferencesStore.reader.toolbar.chapter_progress_mode"
              :options="chapterProgressOptions"
              size="sm"
              full-width
              @update:model-value="(v) => updateToolbar({ chapter_progress_mode: v }, true)"
            />
          </div>

          <div class="space-y-1.5">
            <label class="text-label-medium block text-on-surface-variant">
              {{ t('reader.bookProgressFormat') }}
            </label>
            <MdSegmentedButton
              :model-value="preferencesStore.reader.toolbar.book_progress_mode"
              :options="bookProgressOptions"
              size="sm"
              full-width
              @update:model-value="(v) => updateToolbar({ book_progress_mode: v }, true)"
            />
          </div>
        </div>

        <!-- 6 Simultaneous Slots Grid (Top/Bottom x Left/Center/Right) -->
        <div class="space-y-2.5">
          <span class="text-label-medium block text-on-surface-variant">
            {{ t('reader.toolbarSlotsLabel') }}
          </span>

          <div
            class="grid grid-cols-1 gap-2.5"
            :class="compact ? '' : 'sm:grid-cols-3'"
          >
            <div
              v-for="slotKey in ALL_READER_TOOLBAR_SLOTS"
              :key="slotKey"
              :data-toolbar-slot="slotKey"
              class="flex flex-col gap-2 rounded-corner-md bg-surface-container-low p-3"
            >
              <div class="flex items-center justify-between gap-2">
                <span class="text-label-medium font-medium text-on-surface">
                  {{ t(`reader.slots.${slotKey}`) }}
                </span>

                <button
                  v-if="getAvailableWidgetsForSlot(slotKey).length > 0"
                  type="button"
                  class="md-state text-label-small inline-flex h-6 cursor-pointer items-center gap-0.5 rounded-corner-full bg-secondary-container px-2 text-on-secondary-container"
                  @click="openAddSlot = openAddSlot === slotKey ? null : slotKey"
                >
                  <LuPlus class="h-3 w-3" aria-hidden="true" />
                  <span>{{ t('reader.toolbarAddWidget') }}</span>
                </button>
              </div>

              <!-- Ordered Active Widgets in Slot -->
              <div v-if="getSlotWidgets(slotKey).length > 0" class="flex flex-wrap gap-1.5">
                <div
                  v-for="(w, wIdx) in getSlotWidgets(slotKey)"
                  :key="`${slotKey}-${w}`"
                  class="text-label-small inline-flex items-center gap-0.5 rounded-corner-full border border-outline-variant bg-surface-container px-2 py-0.5 text-on-surface"
                >
                  <button
                    v-if="wIdx > 0"
                    type="button"
                    class="cursor-pointer rounded-full p-0.5 text-on-surface-variant hover:text-primary"
                    :aria-label="t('reader.toolbarMovePrev')"
                    @click="moveWidgetInSlot(slotKey, wIdx, -1)"
                  >
                    <LuChevronLeft class="h-3 w-3" aria-hidden="true" />
                  </button>
                  <span class="px-0.5">{{ t(`reader.widgets.${w}`) }}</span>
                  <button
                    v-if="wIdx < getSlotWidgets(slotKey).length - 1"
                    type="button"
                    class="cursor-pointer rounded-full p-0.5 text-on-surface-variant hover:text-primary"
                    :aria-label="t('reader.toolbarMoveNext')"
                    @click="moveWidgetInSlot(slotKey, wIdx, 1)"
                  >
                    <LuChevronRight class="h-3 w-3" aria-hidden="true" />
                  </button>
                  <button
                    type="button"
                    class="cursor-pointer rounded-full p-0.5 text-on-surface-variant hover:text-error"
                    :aria-label="t('reader.toolbarRemoveWidget')"
                    @click="removeWidgetFromSlot(slotKey, wIdx)"
                  >
                    <LuX class="h-3 w-3" aria-hidden="true" />
                  </button>
                </div>
              </div>
              <span v-else class="text-label-small text-on-surface-variant/70">
                {{ t('reader.toolbarEmptySlot') }}
              </span>

              <!-- Addable Widget Picker Pills -->
              <div
                v-if="openAddSlot === slotKey && getAvailableWidgetsForSlot(slotKey).length > 0"
                class="flex flex-wrap gap-1 border-t border-outline-variant/40 pt-2"
              >
                <button
                  v-for="cand in getAvailableWidgetsForSlot(slotKey)"
                  :key="`add-${slotKey}-${cand}`"
                  type="button"
                  class="md-state text-label-small inline-flex h-6 cursor-pointer items-center gap-1 rounded-corner-full bg-surface-container-high px-2.5 text-on-surface hover:bg-primary-container hover:text-on-primary-container"
                  @click="addWidgetToSlot(slotKey, cand)"
                >
                  <LuPlus class="h-3 w-3" aria-hidden="true" />
                  <span>{{ t(`reader.widgets.${cand}`) }}</span>
                </button>
              </div>
            </div>
          </div>
        </div>
      </template>
    </section>

    <div v-if="isModifiedFromDefaults" class="flex justify-end pt-1">
      <button
        type="button"
        class="md-btn md-btn-text md-state"
        @click="resetTypographyDefaults"
      >
        <LuRotateCw class="h-3.5 w-3.5" aria-hidden="true" />
        <span>{{ t('reader.resetTypography') }}</span>
      </button>
    </div>
  </div>
</template>
