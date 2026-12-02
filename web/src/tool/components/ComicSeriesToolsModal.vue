<script setup lang="ts">
import {
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FormField,
  SimpleSelect,
  TabBar,
} from '@/components/ui'
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { LuCheck, LuCombine, LuFileArchive, LuLayers } from 'vue-icons-plus/lu'
import AppSlider from '@/components/ui/AppSlider.vue'
import { formatBytes } from '@/utils/format'
import { toolApi } from '../api'
import type { ComicImageReencodeFormat, MediaFileDetail, MediaFileEntry } from '../types'

export type ComicToolsTab = 'sync' | 'merge' | 'optimize'

const props = withDefaults(
  defineProps<{
    open: boolean
    rootId: string | null
    entries: MediaFileEntry[]
    initialTab?: ComicToolsTab
  }>(),
  {
    initialTab: 'sync',
  },
)

const emit = defineEmits<{
  close: []
  updated: [detail: MediaFileDetail]
  completed: []
}>()

const { t } = useI18n()

const activeTab = ref<ComicToolsTab>('sync')
const busy = ref(false)
const errorMsg = ref('')
const successMsg = ref('')

// Batch Sync state
const series = ref('')
const seriesGroup = ref('')
const writers = ref('')
const pencillers = ref('')
const publisher = ref('')
const genres = ref('')
const tags = ref('')
const readingDirection = ref('')
const numberingMode = ref<'none' | 'chapter' | 'volume'>('chapter')
const startIndex = ref('1')
const padWidth = ref('2')

// Merge state
const mergeOutputName = ref('')
const mergeSeries = ref('')
const mergeTitle = ref('')
const mergeVolume = ref('1')

// Optimize Archive state
const optReencode = ref<ComicImageReencodeFormat>('keep')
const optJpegQuality = ref(84)
const optMaxWidth = ref('')

const tabOptions = computed(() => [
  { value: 'sync' as const, label: t('tool.modals.comicSeries.tabSync'), icon: LuLayers },
  { value: 'merge' as const, label: t('tool.modals.comicSeries.tabMerge'), icon: LuCombine },
  {
    value: 'optimize' as const,
    label: t('tool.modals.comicSeries.tabOptimize'),
    icon: LuFileArchive,
  },
])

const directionOptions = computed(() => [
  { value: '', label: t('tool.modals.comicSeries.keepOriginal') },
  { value: 'rtl', label: t('tool.forms.comic.dirRtl') },
  { value: 'ltr', label: t('tool.forms.comic.dirLtr') },
  { value: 'webtoon', label: t('tool.forms.comic.dirWebtoon') },
])

const numberingOptions = computed(() => [
  { value: 'none', label: t('tool.modals.comicSeries.numNone') },
  { value: 'chapter', label: t('tool.modals.comicSeries.numChapter') },
  { value: 'volume', label: t('tool.modals.comicSeries.numVolume') },
])

const reencodeOptions = computed(() => [
  { value: 'keep', label: t('tool.modals.comicPages.encKeep') },
  { value: 'jpeg', label: t('tool.modals.comicPages.encJpeg') },
  { value: 'webp', label: t('tool.modals.comicPages.encWebp') },
])

const maxWidthOptions = computed(() => [
  { value: '', label: t('tool.modals.comicPages.widthNone') },
  { value: '2000', label: t('tool.modals.comicPages.width2000') },
  { value: '1600', label: t('tool.modals.comicPages.width1600') },
  { value: '1280', label: t('tool.modals.comicPages.width1280') },
])

const sortedEntries = computed(() =>
  [...props.entries].sort((a, b) =>
    a.file_name.localeCompare(b.file_name, undefined, { numeric: true }),
  ),
)

const optimizableEntries = computed(() =>
  sortedEntries.value.filter((e) => e.extension === 'cbz' || e.extension === 'zip'),
)

watch(
  () => [props.open, props.initialTab] as const,
  ([isOpen, initTab]) => {
    if (!isOpen) return
    activeTab.value = initTab
    errorMsg.value = ''
    successMsg.value = ''
    const first = sortedEntries.value[0]
    if (first) {
      const parentDir = first.rel_path.includes('/')
        ? first.rel_path.slice(0, first.rel_path.lastIndexOf('/'))
        : ''
      const guessedSeries = first.display_title.replace(/\s*(?:Vol\.?|Ch\.?|#)\s*\d+.*$/i, '').trim()
      series.value = guessedSeries
      mergeSeries.value = guessedSeries
      mergeTitle.value = `${guessedSeries || 'Volume'} Vol.01`
      const baseName = `${guessedSeries || 'merged'}_Vol.01.cbz`
      mergeOutputName.value = parentDir ? `${parentDir}/${baseName}` : baseName
    }
  },
  { immediate: true },
)

function splitCsv(raw: string): string[] | undefined {
  const arr = raw
    .split(/[,，、;；]/)
    .map((s) => s.trim())
    .filter(Boolean)
  return arr.length > 0 ? arr : undefined
}

function toOptInt(val: string): number | undefined {
  if (!val.trim()) return undefined
  const n = Number.parseInt(val.trim(), 10)
  return Number.isFinite(n) ? n : undefined
}

async function handleBatchSync(): Promise<void> {
  if (!props.rootId || sortedEntries.value.length === 0) return
  busy.value = true
  errorMsg.value = ''
  successMsg.value = ''
  try {
    const rep = await toolApi.batchSyncComics(
      props.rootId,
      sortedEntries.value.map((e) => e.rel_path),
      {
        series: series.value.trim() || undefined,
        series_group: seriesGroup.value.trim() || undefined,
        writers: splitCsv(writers.value),
        pencillers: splitCsv(pencillers.value),
        publisher: publisher.value.trim() || undefined,
        genres: splitCsv(genres.value),
        tags: splitCsv(tags.value),
        reading_direction: readingDirection.value || undefined,
        numbering_mode: numberingMode.value,
        start_index: toOptInt(startIndex.value) ?? 1,
        pad_width: toOptInt(padWidth.value) ?? 2,
      },
    )
    successMsg.value = t('tool.modals.comicSeries.syncedReport', { count: rep.updated_count })
    emit('completed')
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    busy.value = false
  }
}

async function handleMerge(): Promise<void> {
  if (!props.rootId || sortedEntries.value.length < 2) return
  if (!mergeOutputName.value.trim()) {
    errorMsg.value = t('tool.modals.comicSeries.outputRequired')
    return
  }
  busy.value = true
  errorMsg.value = ''
  successMsg.value = ''
  try {
    const res = await toolApi.mergeComics(
      props.rootId,
      sortedEntries.value.map((e) => e.rel_path),
      mergeOutputName.value.trim(),
      mergeSeries.value.trim() || undefined,
      mergeTitle.value.trim() || undefined,
      toOptInt(mergeVolume.value) ?? null,
    )
    successMsg.value = t('tool.modals.comicSeries.mergedReport', {
      count: res.report.source_count,
      output: res.report.output_rel_path,
      pages: res.report.total_pages,
    })
    emit('completed')
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    busy.value = false
  }
}

async function handleOptimize(): Promise<void> {
  if (!props.rootId || optimizableEntries.value.length === 0) return
  busy.value = true
  errorMsg.value = ''
  successMsg.value = ''
  try {
    const maxWidth = toOptInt(optMaxWidth.value) ?? null
    let totalBefore = 0
    let totalAfter = 0
    let lastDetail: MediaFileDetail | null = null
    for (const entry of optimizableEntries.value) {
      const res = await toolApi.optimizeComic(
        props.rootId,
        entry.rel_path,
        optReencode.value,
        optJpegQuality.value,
        maxWidth,
      )
      totalBefore += res.report.before_bytes
      totalAfter += res.report.after_bytes
      lastDetail = res.detail
    }
    if (lastDetail && optimizableEntries.value.length === 1) {
      emit('updated', lastDetail)
    }
    successMsg.value = t('tool.modals.comicSeries.optimizedReport', {
      count: optimizableEntries.value.length,
      before: formatBytes(totalBefore),
      after: formatBytes(totalAfter),
    })
    emit('completed')
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    busy.value = false
  }
}
</script>

<template><Dialog :open="open" :disable-close="!(!busy)" @update:open="(v: boolean) => { if (!v) { !busy && emit('close') } }"><DialogContent :disable-close="!(!busy)" class="flex flex-col sm:max-w-2xl"><DialogHeader class="flex-row items-start justify-between gap-3 pr-8"><div class="flex min-w-0 flex-col gap-1"><DialogTitle class="flex items-center gap-2"><LuLayers class="h-5 w-5" aria-hidden="true" /><span>{{ t('tool.modals.comicSeries.title', { count: sortedEntries.length }) }}</span></DialogTitle><DialogDescription>{{ t('tool.modals.comicSeries.subtitle') }}</DialogDescription></div></DialogHeader><div class="space-y-4 py-1">
      <TabBar v-model="activeTab" :tabs="tabOptions" :aria-label="t('tool.modals.comicSeries.title', { count: sortedEntries.length })" /><div v-if="activeTab === 'sync'" class="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <FormField size="sm" v-model="series" :label="t('tool.modals.comicSeries.seriesKeepEmpty')" /><FormField size="sm" v-model="seriesGroup" :label="t('tool.forms.comic.seriesGroup')" /><FormField size="sm" v-model="writers" :label="t('tool.forms.comic.writers')" /><FormField size="sm" v-model="pencillers" :label="t('tool.forms.comic.pencillers')" /><FormField size="sm" v-model="publisher" :label="t('tool.forms.common.publisher')" /><div class="flex flex-col gap-1">
          <span class="text-xs font-medium text-muted-foreground">
            {{ t('tool.forms.comic.direction') }}
          </span><SimpleSelect size="sm" v-model="readingDirection" :options="directionOptions" />
        </div><FormField size="sm" v-model="genres" :label="t('tool.forms.comic.genres')" /><FormField size="sm" v-model="tags" :label="t('tool.forms.comic.tags')" /><div class="space-y-2.5 rounded-lg bg-background p-4 sm:col-span-2">
          <div class="text-sm font-medium text-foreground">
            {{ t('tool.modals.comicSeries.numberingHeading') }}
          </div><div class="grid grid-cols-1 gap-3 sm:grid-cols-12">
            <div class="sm:col-span-6">
              <span class="text-xs font-medium mb-1 block text-muted-foreground">
                {{ t('tool.modals.comicSeries.tabSync') }}
              </span><SimpleSelect size="sm" :model-value="numberingMode" :options="numberingOptions" @update:model-value="(v) => (numberingMode = v as 'none' | 'chapter' | 'volume')" />
            </div><div v-if="numberingMode !== 'none'" class="sm:col-span-3">
              <FormField size="sm" v-model="startIndex" type="number" min="0" :label="t('tool.modals.comicSeries.startIndex')" />
            </div><div v-if="numberingMode === 'chapter'" class="sm:col-span-3">
              <FormField size="sm" v-model="padWidth" type="number" min="1" max="4" :label="t('tool.modals.comicSeries.padWidth')" />
            </div>
          </div>
        </div>
      </div><div v-else-if="activeTab === 'merge'" class="space-y-3">
        <FormField size="sm" v-model="mergeOutputName" :label="t('tool.modals.comicSeries.outputRelPath')" /><div class="grid grid-cols-1 gap-3 sm:grid-cols-3">
          <FormField size="sm" v-model="mergeSeries" :label="t('tool.forms.comic.series')" /><FormField size="sm" v-model="mergeTitle" :label="t('tool.modals.comicSeries.volumeTitle')" /><FormField size="sm" v-model="mergeVolume" type="number" min="1" :label="t('tool.forms.comic.volume')" />
        </div><div class="rounded-lg bg-background p-4">
          <div class="text-xs font-medium mb-1.5 text-muted-foreground">
            {{ t('tool.modals.comicSeries.mergeOrderHeading') }}
          </div><ol class="text-xs max-h-36 list-decimal space-y-1 overflow-y-auto pl-5">
            <li v-for="e in sortedEntries" :key="e.rel_path" class="truncate">
              {{ e.file_name }}
            </li>
          </ol>
        </div>
      </div><div v-else class="space-y-3.5">
        <div class="space-y-3 rounded-lg bg-background p-4">
          <p class="text-xs text-muted-foreground">
            {{ t('tool.modals.comicSeries.optimizeDesc') }}
          </p><div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <div class="flex flex-col gap-1">
              <span class="text-xs font-medium text-muted-foreground">
                {{ t('tool.modals.comicPages.imageEncoding') }}
              </span><SimpleSelect :model-value="optReencode" :options="reencodeOptions" @update:model-value="(v) => (optReencode = v as ComicImageReencodeFormat)" />
            </div><div class="flex flex-col gap-1">
              <span class="text-xs font-medium text-muted-foreground">
                {{ t('tool.modals.comicPages.maxWidth') }}
              </span><SimpleSelect v-model="optMaxWidth" :options="maxWidthOptions" />
            </div>
          </div><div v-if="optReencode === 'jpeg'" class="space-y-1 pt-1">
            <div class="text-xs font-medium flex items-center justify-between text-muted-foreground">
              <span>{{ t('tool.modals.comicPages.quality', { q: optJpegQuality }) }}</span><span class="font-mono">{{ optJpegQuality }}%</span>
            </div><AppSlider v-model="optJpegQuality" :min="55" :max="98" :step="1" />
          </div>
        </div><div class="rounded-lg bg-background p-4">
          <div class="text-xs font-medium mb-1.5 text-muted-foreground">
            {{
              t('tool.modals.comicSeries.optimizeTargetsHeading', {
                count: optimizableEntries.length,
              })
            }}
          </div><ul
            v-if="optimizableEntries.length > 0"
            class="text-xs max-h-36 space-y-1 overflow-y-auto"
          >
            <li
              v-for="e in optimizableEntries"
              :key="e.rel_path"
              class="flex items-center justify-between gap-2"
            >
              <span class="truncate">{{ e.file_name }}</span><span class="text-[11px] font-medium shrink-0 font-mono text-muted-foreground">
                {{ formatBytes(e.file_size) }}
              </span>
            </li>
          </ul><p v-else class="text-xs text-muted-foreground">
            {{ t('tool.modals.comicSeries.noCbzTargets') }}
          </p>
        </div>
      </div><div
        v-if="errorMsg"
        role="alert"
        class="text-xs rounded-lg bg-destructive/15 px-3.5 py-2.5 text-destructive"
      >
        {{ errorMsg }}
      </div><div
        v-if="successMsg"
        class="text-xs flex items-center gap-1.5 rounded-lg bg-success/15 px-3.5 py-2.5 text-success"
      >
        <LuCheck class="h-4 w-4 shrink-0" aria-hidden="true" /><span>{{ successMsg }}</span>
      </div>
    </div><DialogFooter><div class="ml-auto flex items-center gap-2">
        <Button variant="ghost" :disabled="busy" @click="emit('close')">{{ t('tool.common.close') }}</Button><Button v-if="activeTab === 'sync'" :loading="busy" :disabled="sortedEntries.length === 0" @click="handleBatchSync">{{ t('tool.modals.comicSeries.executeSync') }}</Button><Button v-else-if="activeTab === 'merge'" :loading="busy" :disabled="sortedEntries.length < 2" @click="handleMerge">{{ t('tool.modals.comicSeries.executeMerge') }}</Button><Button v-else :loading="busy" :disabled="optimizableEntries.length === 0" @click="handleOptimize"><component :is="LuFileArchive" v-if="!(busy)" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.modals.comicSeries.executeOptimize', { count: optimizableEntries.length }) }}</Button>
      </div></DialogFooter></DialogContent></Dialog></template>
