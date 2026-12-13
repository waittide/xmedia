<script setup lang="ts">
import { computed, ref } from 'vue'
import { LuChevronDown, LuChevronUp, LuPlus, LuX } from 'vue-icons-plus/lu'
import {
  AppColorPicker, Button, DropdownMenu, DropdownMenuContent, DropdownMenuItem,
  DropdownMenuTrigger, SimpleSelect, Switch, type SelectOption,
} from '@/components/ui'
import { useReaderAppearance } from '@/domains/book/composables/useReaderAppearance'
import { useBookI18n } from '@/domains/book/i18n'
import {
  ALL_READER_TOOLBAR_SLOTS, ALL_READER_TOOLBAR_WIDGETS, cloneToolbarConfig, type ReaderLiveStatus,
} from '@/domains/book/readerSchemes'
import { usePreferencesStore } from '@/stores/preferences'
import type {
  BookProgressDisplayMode, ChapterProgressDisplayMode, ReaderToolbarConfig, ReaderToolbarSlotKey,
  ReaderToolbarWidget,
} from '@/types/api'
import ReaderSlider from './ReaderSlider.vue'
import ReaderStatusToolbar from './ReaderStatusToolbar.vue'

defineProps<{ status: ReaderLiveStatus }>()
const { t } = useBookI18n()
const store = usePreferencesStore()
const appearance = useReaderAppearance()
const toolbar = appearance.toolbar
const slot = ref<ReaderToolbarSlotKey>('top_left')
const positions = computed(() => ALL_READER_TOOLBAR_SLOTS.map(value => ({
  value, label: t(`reader.slots.${value}`),
})))
const widgets = computed(() => toolbar.value[slot.value])
const available = computed(() => ALL_READER_TOOLBAR_WIDGETS.filter(w => !widgets.value.includes(w)))

const chapterProgressOptions = computed<SelectOption<ChapterProgressDisplayMode>[]>(() => [
  { value: 'pages', label: t('reader.progressPages') },
  { value: 'percent', label: t('reader.progressPercent') },
])

const bookProgressOptions = computed<SelectOption<BookProgressDisplayMode>[]>(() => [
  { value: 'percent', label: t('reader.progressPercent') },
  { value: 'chapters', label: t('reader.progressChapters') },
  { value: 'pages', label: t('reader.progressPages') },
])

function update(patch: Partial<ReaderToolbarConfig>, immediate = true): void {
  store.updateReaderPreferences(
    { toolbar: { ...cloneToolbarConfig(toolbar.value), ...patch } },
    immediate ? { immediate: true, notifyOnError: true } : undefined,
  )
}

function addWidget(widget: ReaderToolbarWidget): void {
  if (available.value.includes(widget)) update({ [slot.value]: [...widgets.value, widget] })
}

function moveWidget(index: number, delta: -1 | 1): void {
  const next = [...widgets.value]
  const [widget] = next.splice(index, 1)
  if (widget) {
    next.splice(index + delta, 0, widget)
    update({ [slot.value]: next })
  }
}
</script>

<template>
  <div data-reader-toolbar-settings class="space-y-4">
    <label class="flex min-h-10 cursor-pointer items-center justify-between gap-2 text-sm">
      {{ t('reader.toolbarEnabled') }}
      <Switch :model-value="toolbar.enabled" @update:model-value="update({ enabled: $event })" />
    </label>
    <template v-if="toolbar.enabled">
      <div
        class="space-y-2 rounded-lg border p-3"
        :style="{ backgroundColor: appearance.resolvedBgColor.value, color: appearance.resolvedTextColor.value }"
      >
        <ReaderStatusToolbar position="top" :status="status" preview-mode />
        <div class="border-t border-dashed border-current/15" />
        <ReaderStatusToolbar position="bottom" :status="status" preview-mode />
      </div>
      <div class="space-y-2">
        <p class="text-xs font-medium text-muted-foreground">{{ t('reader.toolbarSlotsLabel') }}</p>
        <div class="flex items-center gap-2">
          <SimpleSelect
            :model-value="slot"
            :options="positions"
            :aria-label="t('reader.toolbarSlotsLabel')"
            class="h-10"
            @update:model-value="slot = $event as ReaderToolbarSlotKey"
          />
          <DropdownMenu>
            <DropdownMenuTrigger as-child>
              <Button variant="secondary" size="icon" class="size-10" :disabled="!available.length" :aria-label="t('reader.toolbarAddWidget')">
                <LuPlus />
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent>
              <DropdownMenuItem v-for="widget in available" :key="widget" @select="addWidget(widget)">
                {{ t(`reader.widgets.${widget}`) }}
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
        <div :data-toolbar-slot="slot" class="divide-y rounded-lg bg-muted/50 px-2">
          <div v-for="(widget, index) in widgets" :key="widget" class="flex min-h-11 items-center gap-1 text-sm">
            <span class="min-w-0 flex-1">{{ t(`reader.widgets.${widget}`) }}</span>
            <template v-if="widgets.length > 1">
              <Button variant="ghost" size="icon" :aria-label="[t('reader.toolbarMovePrev'), t(`reader.widgets.${widget}`)].join(' ')" :disabled="index === 0" @click="moveWidget(index, -1)"><LuChevronUp /></Button>
              <Button variant="ghost" size="icon" :aria-label="[t('reader.toolbarMoveNext'), t(`reader.widgets.${widget}`)].join(' ')" :disabled="index === widgets.length - 1" @click="moveWidget(index, 1)"><LuChevronDown /></Button>
            </template>
            <Button
              variant="ghost" size="icon" :aria-label="[t('reader.toolbarRemoveWidget'), t(`reader.widgets.${widget}`)].join(' ')"
              @click="update({ [slot]: widgets.filter(w => w !== widget) })"
            ><LuX /></Button>
          </div>
          <p v-if="!widgets.length" class="py-3 text-center text-xs text-muted-foreground">{{ t('reader.toolbarEmptySlot') }}</p>
        </div>
      </div>
      <div class="grid grid-cols-1 gap-3 @min-[30rem]/controls:grid-cols-2">
        <label class="space-y-1.5 text-sm">
          <span>{{ t('reader.chapterProgressFormat') }}</span>
          <SimpleSelect :model-value="toolbar.chapter_progress_mode" :options="chapterProgressOptions" @change="update({ chapter_progress_mode: $event as ChapterProgressDisplayMode })" />
        </label>
        <label class="space-y-1.5 text-sm">
          <span>{{ t('reader.bookProgressFormat') }}</span>
          <SimpleSelect :model-value="toolbar.book_progress_mode" :options="bookProgressOptions" @change="update({ book_progress_mode: $event as BookProgressDisplayMode })" />
        </label>
      </div>
      <ReaderSlider :label="t('reader.toolbarFontSize')" :model-value="toolbar.font_size" :min="9" :max="20" @update:model-value="update({ font_size: $event }, false)" />
      <div class="flex flex-wrap items-center gap-2 text-sm">
        <span class="mr-auto">{{ t('reader.toolbarColor') }}</span>
        <Button v-if="toolbar.color" size="sm" variant="ghost" @click="update({ color: null })">{{ t('reader.toolbarFollowText') }}</Button>
        <AppColorPicker :model-value="appearance.resolvedToolbarColor.value" @update:model-value="update({ color: $event }, false)" />
      </div>
    </template>
  </div>
</template>
