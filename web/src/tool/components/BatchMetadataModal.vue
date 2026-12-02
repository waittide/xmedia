<script setup lang="ts">
import {
  Button,
  Checkbox,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FormField,
  SegmentedControl,
} from '@/components/ui'
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuAlertCircle,
  LuCheckCircle2,
  LuChevronDown,
  LuChevronUp,
  LuLanguages,
  LuPencil,
  LuReplace,
  LuRotateCcw,
  LuUndo2,
  LuWand2,
} from 'vue-icons-plus/lu'
import type { MediaKind } from '@/types/api'
import { toolApi } from '../api'
import {
  BATCH_TITLE_TEMPLATE_TOKENS,
  normalizeTitleTemplateForBackend,
  renderTitleTemplatePreview,
} from '../templates'
import type {
  BatchMetadataEditInputDto,
  BatchMetadataEditReportDto,
  MediaFileEntry,
} from '../types'

const props = defineProps<{
  open: boolean
  rootId: string
  domain: MediaKind
  entries: MediaFileEntry[]
}>()

const emit = defineEmits<{
  close: []
  completed: [report: BatchMetadataEditReportDto]
  openHistory: []
}>()

const { t } = useI18n()

const titleTemplate = ref('')
const creator = ref('')
const seriesOrAlbum = ref('')
const publisherOrStudio = ref('')
const yearText = ref('')
const language = ref('')
const genre = ref('')
const addTagsText = ref('')
const removeTagsText = ref('')

const replaceFind = ref('')
const replaceWith = ref('')
const replaceRegex = ref(false)
const replaceFields = ref<string[]>(['title', 'series'])

const zhDirection = ref<'none' | 't2s' | 's2t'>('none')

const showFilesList = ref(false)
const submitting = ref(false)
const undoing = ref(false)
const errorMsg = ref<string | null>(null)
const report = ref<BatchMetadataEditReportDto | null>(null)
const undoSuccessMsg = ref<string | null>(null)

watch(
  () => props.open,
  (isOpen) => {
    if (isOpen) {
      errorMsg.value = null
      report.value = null
      undoSuccessMsg.value = null
      showFilesList.value = false
    }
  },
)

const domainFieldLabels = computed(() => {
  switch (props.domain) {
    case 'book':
      return {
        domainName: t('tool.domains.book'),
        creator: t('tool.forms.book.authors'),
        series: t('tool.forms.book.series'),
        publisher: t('tool.forms.book.publisher'),
        genre: t('tool.forms.common.genres'),
        showGenre: false,
      }
    case 'comic':
      return {
        domainName: t('tool.domains.comic'),
        creator: t('tool.forms.comic.writers'),
        series: t('tool.forms.comic.series'),
        publisher: t('tool.forms.common.publisher'),
        genre: t('tool.forms.comic.genres'),
        showGenre: true,
      }
    case 'music':
      return {
        domainName: t('tool.domains.music'),
        creator: t('tool.forms.music.artist'),
        series: t('tool.forms.music.album'),
        publisher: t('tool.forms.music.albumArtist'),
        genre: t('tool.forms.music.genre'),
        showGenre: true,
      }
    case 'video':
      return {
        domainName: t('tool.domains.video'),
        creator: t('tool.forms.video.directors'),
        series: t('tool.forms.video.showTitle'),
        publisher: t('tool.forms.video.studio'),
        genre: t('tool.forms.video.genres'),
        showGenre: true,
      }
  }
})

const templateTokens = BATCH_TITLE_TEMPLATE_TOKENS

const replacePresets = computed(() => [
  { label: t('tool.modals.batchMeta.presetBracketCn'), find: '【[^】]+】', replace: '', regex: true },
  { label: t('tool.modals.batchMeta.presetBracketEn'), find: '\\[[^\\]]+\\]', replace: '', regex: true },
  { label: t('tool.modals.batchMeta.presetParens'), find: '\\([^)]+\\)', replace: '', regex: true },
  { label: t('tool.modals.batchMeta.presetUnderscore'), find: '_', replace: ' ', regex: false },
])

const replaceFieldChoices = computed(() => [
  { id: 'title', label: t('tool.sort.title') },
  { id: 'series', label: t('tool.forms.comic.series') },
  { id: 'creator', label: t('tool.forms.music.artist') },
  { id: 'summary', label: t('tool.forms.common.summary') },
])

function insertToken(tok: string): void {
  titleTemplate.value = titleTemplate.value ? `${titleTemplate.value}${tok}` : tok
}

function applyReplacePreset(p: { find: string; replace: string; regex: boolean }): void {
  replaceFind.value = p.find
  replaceWith.value = p.replace
  replaceRegex.value = p.regex
  if (replaceFields.value.length === 0) {
    replaceFields.value = ['title', 'series']
  }
}

function toggleReplaceField(fieldId: string): void {
  const next = new Set(replaceFields.value)
  if (next.has(fieldId)) {
    next.delete(fieldId)
  } else {
    next.add(fieldId)
  }
  replaceFields.value = [...next]
}

function splitTokens(raw: string): string[] {
  return raw
    .split(/[,，、;；\n]+/)
    .map((s) => s.trim())
    .filter(Boolean)
}

const firstTitlePreview = computed(() => {
  const first = props.entries[0]
  if (!first) return null
  return renderTitleTemplatePreview({
    template: titleTemplate.value,
    entry: first,
    creatorOverride: creator.value,
    seriesOverride: seriesOrAlbum.value,
    yearOverride: yearText.value,
    counter: 1,
  })
})

const hasAnyRule = computed(() => {
  return Boolean(
    titleTemplate.value.trim() ||
      creator.value.trim() ||
      seriesOrAlbum.value.trim() ||
      publisherOrStudio.value.trim() ||
      yearText.value.trim() ||
      language.value.trim() ||
      genre.value.trim() ||
      addTagsText.value.trim() ||
      removeTagsText.value.trim() ||
      replaceFind.value.length > 0 ||
      zhDirection.value !== 'none',
  )
})

function resetForm(): void {
  titleTemplate.value = ''
  creator.value = ''
  seriesOrAlbum.value = ''
  publisherOrStudio.value = ''
  yearText.value = ''
  language.value = ''
  genre.value = ''
  addTagsText.value = ''
  removeTagsText.value = ''
  replaceFind.value = ''
  replaceWith.value = ''
  replaceRegex.value = false
  replaceFields.value = ['title', 'series']
  zhDirection.value = 'none'
  errorMsg.value = null
  report.value = null
  undoSuccessMsg.value = null
}

async function handleSubmit(): Promise<void> {
  if (props.entries.length === 0 || !hasAnyRule.value || submitting.value) return
  errorMsg.value = null
  undoSuccessMsg.value = null

  const parsedYear = yearText.value.trim() ? Number.parseInt(yearText.value.trim(), 10) : null
  if (yearText.value.trim() && (!Number.isFinite(parsedYear) || (parsedYear ?? 0) <= 0)) {
    errorMsg.value = t('tool.modals.batchMeta.invalidYear')
    return
  }

  const payload: BatchMetadataEditInputDto = {
    paths: props.entries.map((e) => e.rel_path),
    media_kind: props.domain,
  }
  if (titleTemplate.value.trim()) {
    payload.title_template = normalizeTitleTemplateForBackend(titleTemplate.value.trim())
  }
  if (creator.value.trim()) payload.creator = creator.value.trim()
  if (seriesOrAlbum.value.trim()) payload.series_or_album = seriesOrAlbum.value.trim()
  if (publisherOrStudio.value.trim()) payload.publisher_or_studio = publisherOrStudio.value.trim()
  if (parsedYear && parsedYear > 0) payload.year = parsedYear
  if (language.value.trim()) payload.language = language.value.trim()
  if (genre.value.trim()) payload.genre = genre.value.trim()

  const addTags = splitTokens(addTagsText.value)
  if (addTags.length > 0) payload.add_tags = addTags
  const removeTags = splitTokens(removeTagsText.value)
  if (removeTags.length > 0) payload.remove_tags = removeTags

  if (replaceFind.value.length > 0) {
    payload.replace_rule = {
      find: replaceFind.value,
      replace: replaceWith.value,
      use_regex: replaceRegex.value,
      fields: replaceFields.value.length > 0 ? replaceFields.value : ['title', 'series'],
    }
  }
  if (zhDirection.value !== 'none') {
    payload.zh_direction = zhDirection.value
  }

  submitting.value = true
  try {
    const res = await toolApi.batchEditMetadata(props.rootId, payload)
    report.value = res
    emit('completed', res)
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    submitting.value = false
  }
}

async function handleUndoLastBatch(): Promise<void> {
  if (!report.value?.batch_id || undoing.value) return
  undoing.value = true
  errorMsg.value = null
  try {
    const res = await toolApi.undoMetadataBatch(report.value.batch_id)
    undoSuccessMsg.value = t('tool.modals.batchMeta.undoReport', {
      count: res.restored_count,
    })
    report.value = { ...report.value, batch_id: null }
    emit('completed', {
      batch_id: null,
      updated_count: res.restored_count,
      skipped_count: 0,
      failed_count: res.failed_paths.length,
      errors: res.failed_paths,
    })
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    undoing.value = false
  }
}
</script>

<template><Dialog :open="open" @update:open="(v: boolean) => { if (!v) { emit('close') } }"><DialogContent class="flex flex-col sm:max-w-2xl"><DialogHeader class="flex-row items-start justify-between gap-3 pr-8"><div class="flex min-w-0 flex-col gap-1"><DialogTitle class="flex items-center gap-2"><LuPencil class="h-5 w-5" aria-hidden="true" /><span>{{ t('tool.modals.batchMeta.title', { domain: domainFieldLabels.domainName }) }}</span></DialogTitle><DialogDescription>{{ t('tool.modals.batchMeta.subtitle', { count: entries.length }) }}</DialogDescription></div><div class="flex shrink-0 items-center gap-1.5"><Button variant="secondary" @click="emit('openHistory')"><component :is="LuUndo2" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.modals.batchMeta.historyBtn') }}</Button></div></DialogHeader><div class="space-y-5 py-2">
      <!-- Selected Files Collapsible Preview --><div class="rounded-lg bg-background">
        <button
          type="button"
          class="text-xs flex w-full cursor-pointer items-center justify-between px-4 py-2.5 text-left"
          @click="showFilesList = !showFilesList"
        >
          <span class="font-medium text-foreground">
            {{ t('tool.modals.batchMeta.targetSummary', { count: entries.length }) }}
            <span v-if="entries[0]" class="font-normal text-muted-foreground">
              {{ t('tool.modals.batchMeta.firstItem', { name: entries[0].file_name }) }}
            </span>
          </span><LuChevronUp v-if="showFilesList" class="h-4 w-4 text-muted-foreground" aria-hidden="true" /><LuChevronDown v-else class="h-4 w-4 text-muted-foreground" aria-hidden="true" />
        </button><div
          v-if="showFilesList"
          class="max-h-32 divide-y divide-border/30 overflow-y-auto bg-card px-4 py-1.5"
        >
          <div
            v-for="(item, idx) in entries"
            :key="item.rel_path"
            class="text-xs flex items-center justify-between gap-2 py-1"
          >
            <span class="truncate text-foreground">
              <span class="text-[11px] font-medium mr-1.5 font-mono text-muted-foreground">
                {{ String(idx + 1).padStart(2, '0') }}
              </span>
              {{ item.file_name }}
            </span><span class="text-[11px] font-medium shrink-0 truncate text-muted-foreground">
              {{ item.display_title }}
            </span>
          </div>
        </div>
      </div><!-- Feedback Banners --><div
        v-if="errorMsg"
        role="alert"
        class="text-xs flex items-start gap-2 rounded-lg bg-destructive/15 px-4 py-3 text-destructive"
      >
        <LuAlertCircle class="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" /><span>{{ errorMsg }}</span>
      </div><div
        v-if="undoSuccessMsg"
        class="text-xs flex items-center gap-2 rounded-lg bg-success/15 px-4 py-3 font-medium text-success"
      >
        <LuCheckCircle2 class="h-4 w-4 shrink-0" aria-hidden="true" /><span>{{ undoSuccessMsg }}</span>
      </div><div
        v-if="report"
        class="text-xs space-y-2 rounded-lg bg-success/15 px-4 py-3 text-success"
      >
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex items-center gap-2 font-medium">
            <LuCheckCircle2 class="h-4 w-4 shrink-0" aria-hidden="true" /><span>
              {{
                t('tool.modals.batchMeta.batchDone', {
                  updated: report.updated_count,
                  skipped: report.skipped_count,
                })
              }}{{
                report.failed_count > 0
                  ? t('tool.modals.batchMeta.failedSuffix', { failed: report.failed_count })
                  : ''
              }}
            </span>
          </div><Button variant="secondary" v-if="report.batch_id" :loading="undoing" @click="handleUndoLastBatch"><component :is="LuRotateCcw" v-if="!(undoing)" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.modals.batchMeta.undoNow') }}</Button>
        </div><ul
          v-if="report.errors.length > 0"
          class="text-[11px] font-medium max-h-24 space-y-0.5 overflow-y-auto pl-6 font-mono text-destructive"
        >
          <li v-for="e in report.errors" :key="e">{{ e }}</li>
        </ul>
      </div><!-- Section 1: Title Template --><section class="space-y-2 rounded-lg bg-background p-4">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <span class="text-sm font-medium text-foreground">
            {{ t('tool.modals.batchMeta.titleTemplate') }}
          </span><div class="flex flex-wrap gap-1">
            <Button size="xs" variant="outline" v-for="tk in templateTokens" :key="tk.token" :title="t('tool.modals.batchMeta.insertToken', { label: tk.label })" @click="insertToken(tk.token)" class="h-7 rounded-md text-xs"><span>{{ tk.token }}</span></Button>
          </div>
        </div><FormField size="sm" v-model="titleTemplate" :aria-label="t('tool.modals.batchMeta.titleTemplate')" :placeholder="t('tool.modals.batchMeta.titlePlaceholder')" /><p v-if="firstTitlePreview" class="text-xs text-muted-foreground">
          {{ t('tool.modals.batchMeta.firstPreview') }}
          <span class="font-medium text-primary">{{ firstTitlePreview }}</span>
        </p>
      </section><!-- Section 2: Common Field Overrides --><section class="space-y-3 rounded-lg bg-background p-4">
        <div class="text-sm font-medium text-foreground">
          {{ t('tool.modals.batchMeta.overrideHeading') }}
        </div><div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <FormField size="sm" v-model="creator" :label="domainFieldLabels.creator" /><FormField size="sm" v-model="seriesOrAlbum" :label="domainFieldLabels.series" /><FormField size="sm" v-model="publisherOrStudio" :label="domainFieldLabels.publisher" /><div class="grid grid-cols-2 gap-2.5">
            <FormField size="sm" v-model="yearText" inputmode="numeric" :label="t('tool.forms.common.year')" placeholder="2024" /><FormField size="sm" v-model="language" :label="t('tool.modals.batchMeta.languageCode')" placeholder="zh / ja / en" />
          </div><div v-if="domainFieldLabels.showGenre" class="sm:col-span-2">
            <FormField size="sm" v-model="genre" :label="domainFieldLabels.genre" :placeholder="t('tool.modals.batchMeta.genrePlaceholder')" />
          </div>
        </div>
      </section><!-- Section 3: Tag Add / Remove --><section v-if="domain !== 'music'" class="space-y-2.5 rounded-lg bg-background p-4">
        <div class="text-sm font-medium text-foreground">
          {{ t('tool.modals.batchMeta.tagsHeading') }}
        </div><div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <FormField size="sm" v-model="addTagsText" :label="t('tool.modals.batchMeta.addTags')" :placeholder="t('tool.modals.batchMeta.addTagsPlaceholder')" /><FormField size="sm" v-model="removeTagsText" :label="t('tool.modals.batchMeta.removeTags')" :placeholder="t('tool.modals.batchMeta.removeTagsPlaceholder')" />
        </div>
      </section><!-- Section 4: Regex / Text Replace --><section class="space-y-3 rounded-lg bg-background p-4">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="text-sm font-medium flex items-center gap-1.5 text-foreground">
            <LuReplace class="h-4 w-4 text-primary" aria-hidden="true" /><span>{{ t('tool.modals.batchMeta.replaceHeading') }}</span>
          </div><div class="flex flex-wrap gap-1">
            <Button size="xs" variant="outline" v-for="p in replacePresets" :key="p.label" @click="applyReplacePreset(p)" class="h-7 rounded-md text-xs"><span>{{ p.label }}</span></Button>
          </div>
        </div><div class="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
          <FormField size="sm" v-model="replaceFind" :label="t('tool.modals.batchMeta.findLabel')" /><FormField size="sm" v-model="replaceWith" :label="t('tool.modals.batchMeta.replaceLabel')" />
        </div><div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex flex-wrap items-center gap-1.5">
            <span class="text-xs font-medium text-muted-foreground">
              {{ t('tool.modals.batchMeta.targetFields') }}
            </span><Button size="xs" :variant="(replaceFields.includes(f.id)) ? 'default' : 'outline'" v-for="f in replaceFieldChoices" :key="f.id" @click="toggleReplaceField(f.id)" class="h-7 rounded-md text-xs"><span>{{ f.label }}</span></Button>
          </div><label class="inline-flex cursor-pointer items-start gap-2.5 text-sm"><Checkbox v-model="replaceRegex" /><span class="min-w-0 leading-snug"><span class="block font-medium text-foreground">{{ t('tool.modals.batchMeta.useRegex') }}</span></span></label>
        </div>
      </section><!-- Section 5: Traditional <-> Simplified Conversion --><section
        class="flex flex-wrap items-center justify-between gap-3 rounded-lg bg-background px-4 py-3"
      >
        <div class="flex items-center gap-2.5">
          <LuLanguages class="h-4 w-4 text-primary" aria-hidden="true" /><div>
            <div class="text-sm font-medium text-foreground">{{ t('tool.modals.batchMeta.zhHeading') }}</div><div class="text-xs text-muted-foreground">
              {{ t('tool.modals.batchMeta.zhDesc') }}
            </div>
          </div>
        </div><SegmentedControl size="sm" v-model="zhDirection" :options="[
            { value: 'none', label: t('tool.modals.batchMeta.zhNone') },
            { value: 't2s', label: t('tool.modals.batchMeta.zhT2s') },
            { value: 's2t', label: t('tool.modals.batchMeta.zhS2t') },
          ]" />
      </section>
    </div><DialogFooter><Button variant="ghost" @click="resetForm"><component :is="LuRotateCcw" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.modals.batchMeta.resetForm') }}</Button><div class="flex items-center gap-2">
        <Button variant="ghost" @click="emit('close')">{{ t('tool.common.close') }}</Button><Button :loading="submitting" :disabled="!hasAnyRule || entries.length === 0" @click="handleSubmit"><component :is="LuWand2" v-if="!(submitting)" class="size-4 shrink-0" aria-hidden="true" />{{
            submitting
              ? t('tool.actions.saving')
              : t('tool.modals.batchMeta.applyCount', { count: entries.length })
          }}</Button>
      </div></DialogFooter></DialogContent></Dialog></template>
