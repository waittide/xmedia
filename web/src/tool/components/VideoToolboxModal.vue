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
  SimpleSelect,
  TabBar,
} from '@/components/ui'
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuCheck,
  LuDownload,
  LuFilm,
  LuListOrdered,
  LuLoader2,
  LuSubtitles,
} from 'vue-icons-plus/lu'
import { toolApi } from '../api'
import type {
  MediaFileDetail,
  MediaFileEntry,
  ProbedSubtitleStreamDto,
  VideoSubtitleInfoDto,
} from '../types'

const props = defineProps<{
  open: boolean
  rootId: string | null
  entries: MediaFileEntry[]
}>()

const emit = defineEmits<{
  close: []
  updated: [detail: MediaFileDetail]
  completed: []
}>()

const { t } = useI18n()

const isSingleMode = computed(() => props.entries.length === 1)
const primaryEntry = computed(() => props.entries[0] ?? null)
const sortedEntries = computed(() =>
  [...props.entries].sort((a, b) => a.file_name.localeCompare(b.file_name, undefined, { numeric: true })),
)

const activeTab = ref<'subtitles' | 'episodes'>('subtitles')
const loading = ref(false)
const busy = ref(false)
const errorMsg = ref('')
const successMsg = ref('')

// Subtitle state
const subtitles = ref<VideoSubtitleInfoDto[]>([])
const embeddedStreams = ref<ProbedSubtitleStreamDto[]>([])
const selectedSubName = ref('')
const convertUtf8 = ref(true)
const subOffsetMsStr = ref('0')
const subZhDir = ref<'t2s' | 's2t' | ''>('')
const renameLang = ref('')
const subForced = ref(false)
const extractExt = ref<'srt' | 'ass'>('srt')

// Episode batch remap state
const showTitle = ref('')
const seasonNumberStr = ref('1')
const remapMode = ref<'sequential' | 'absolute_offset'>('sequential')
const startEpisodeStr = ref('1')
const episodeOffsetStr = ref('-24')
const writeSeasonNfo = ref(true)

const tabOptions = computed(() => {
  const list: Array<{ value: 'subtitles' | 'episodes'; label: string; icon: typeof LuFilm }> = []
  if (isSingleMode.value) {
    list.push({ value: 'subtitles', label: t('tool.modals.videoTools.tabSubtitles'), icon: LuSubtitles })
  }
  list.push({ value: 'episodes', label: t('tool.modals.videoTools.tabEpisodes'), icon: LuListOrdered })
  return list
})

const dialogTitle = computed(() =>
  isSingleMode.value && primaryEntry.value
    ? t('tool.modals.videoTools.titleSingle', { name: primaryEntry.value.file_name })
    : t('tool.modals.videoTools.titleBatch', { count: sortedEntries.value.length }),
)

const zhSubOptions = computed(() => [
  { value: '', label: t('tool.modals.batchMeta.zhNone') },
  { value: 't2s', label: t('tool.modals.videoTools.zhSubT2s') },
  { value: 's2t', label: t('tool.modals.videoTools.zhSubS2t') },
])

const renameLangOptions = computed(() => [
  { value: '', label: t('tool.modals.videoTools.keepFilename') },
  { value: 'zh-CN', label: '.zh-CN' },
  { value: 'zh-TW', label: '.zh-TW' },
  { value: 'en', label: '.en' },
  { value: 'ja', label: '.ja' },
])

const extractExtOptions = computed(() => [
  { value: 'srt', label: t('tool.modals.videoTools.extractSrt') },
  { value: 'ass', label: t('tool.modals.videoTools.extractAss') },
])

const remapModeOptions = computed(() => [
  { value: 'sequential', label: t('tool.modals.videoTools.remapSequential') },
  { value: 'absolute_offset', label: t('tool.modals.videoTools.remapOffset') },
])

let videoLoadSeq = 0

async function loadVideoContext(): Promise<void> {
  if (!primaryEntry.value) return
  const seq = ++videoLoadSeq
  const target = primaryEntry.value
  loading.value = true
  errorMsg.value = ''
  try {
    const [subs, detail] = await Promise.all([
      toolApi.listVideoSubtitles(target.root_id, target.rel_path),
      toolApi.inspectFile(target.root_id, target.rel_path, 'video'),
    ])
    if (seq !== videoLoadSeq || !props.open) return
    subtitles.value = subs
    selectedSubName.value = subs[0]?.filename ?? ''
    if (detail.metadata.kind === 'video') {
      embeddedStreams.value = detail.metadata.data.subtitle_streams
      showTitle.value = detail.metadata.data.show_title || detail.metadata.data.title || ''
      seasonNumberStr.value = String(detail.metadata.data.season_number ?? 1)
    }
  } catch (err) {
    if (seq === videoLoadSeq && props.open) {
      errorMsg.value = err instanceof Error ? err.message : String(err)
    }
  } finally {
    if (seq === videoLoadSeq) {
      loading.value = false
    }
  }
}

watch(
  [
    () => props.open,
    () => props.entries.length,
    () => primaryEntry.value?.root_id,
    () => primaryEntry.value?.rel_path,
  ],
  ([isOpen]) => {
    if (!isOpen) {
      videoLoadSeq += 1
      return
    }
    errorMsg.value = ''
    successMsg.value = ''
    subOffsetMsStr.value = '0'
    activeTab.value = isSingleMode.value ? 'subtitles' : 'episodes'
    if (isSingleMode.value) {
      void loadVideoContext()
    } else if (sortedEntries.value[0]) {
      videoLoadSeq += 1
      showTitle.value = sortedEntries.value[0].display_title
    }
  },
  { immediate: true },
)

function toOptInt(raw: string): number | undefined {
  if (!raw.trim()) return undefined
  const parsed = Number.parseInt(raw.trim(), 10)
  return Number.isFinite(parsed) ? parsed : undefined
}

function shiftSubOffset(delta: number): void {
  const cur = toOptInt(subOffsetMsStr.value) ?? 0
  subOffsetMsStr.value = String(cur + delta)
}

async function handleProcessSubtitle(): Promise<void> {
  if (!primaryEntry.value || !selectedSubName.value) return
  busy.value = true
  errorMsg.value = ''
  successMsg.value = ''
  try {
    const res = await toolApi.processVideoSubtitle(
      primaryEntry.value.root_id,
      primaryEntry.value.rel_path,
      {
        subtitle_filename: selectedSubName.value,
        convert_utf8: convertUtf8.value,
        offset_ms: toOptInt(subOffsetMsStr.value) ?? 0,
        zh_direction: subZhDir.value || null,
        rename_language: renameLang.value.trim() || undefined,
        forced: subForced.value,
      },
    )
    subOffsetMsStr.value = '0'
    successMsg.value = t('tool.modals.videoTools.subProcessed', {
      filename: res.report.final_filename,
      encoding: res.report.original_encoding,
    })
    emit('updated', res.detail)
    await loadVideoContext()
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    busy.value = false
  }
}

async function handleExtractStream(stream: ProbedSubtitleStreamDto): Promise<void> {
  if (!primaryEntry.value) return
  busy.value = true
  errorMsg.value = ''
  successMsg.value = ''
  try {
    const lang = stream.language || 'zh-CN'
    const res = await toolApi.extractVideoSubtitle(
      primaryEntry.value.root_id,
      primaryEntry.value.rel_path,
      stream.stream_index,
      lang,
      extractExt.value,
    )
    successMsg.value = t('tool.modals.videoTools.subExtracted', {
      filename: res.report.created_filename,
      kb: (res.report.file_size / 1024).toFixed(1),
    })
    emit('updated', res.detail)
    await loadVideoContext()
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    busy.value = false
  }
}

async function handleBatchRemap(): Promise<void> {
  if (!props.rootId || sortedEntries.value.length === 0) return
  busy.value = true
  errorMsg.value = ''
  successMsg.value = ''
  try {
    const rep = await toolApi.batchRemapVideoEpisodes(
      props.rootId,
      sortedEntries.value.map((e) => e.rel_path),
      {
        show_title: showTitle.value.trim() || undefined,
        season_number: toOptInt(seasonNumberStr.value),
        mode: remapMode.value,
        start_episode: toOptInt(startEpisodeStr.value) ?? 1,
        episode_offset: toOptInt(episodeOffsetStr.value) ?? 0,
        write_season_nfo: writeSeasonNfo.value,
      },
    )
    successMsg.value = t('tool.modals.videoTools.episodesRemapped', { count: rep.updated_count })
    emit('completed')
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    busy.value = false
  }
}
</script>

<template><Dialog :open="open" :disable-close="!(!busy)" @update:open="(v: boolean) => { if (!v) { !busy && emit('close') } }"><DialogContent :disable-close="!(!busy)" class="flex flex-col sm:max-w-2xl"><DialogHeader class="flex-row items-start justify-between gap-3 pr-8"><div class="flex min-w-0 flex-col gap-1"><DialogTitle class="flex items-center gap-2"><LuFilm class="h-5 w-5" aria-hidden="true" /><span>{{ dialogTitle }}</span></DialogTitle><DialogDescription>{{ t('tool.modals.videoTools.subtitle') }}</DialogDescription></div></DialogHeader><div class="space-y-4 py-1">
      <TabBar v-model="activeTab" :tabs="tabOptions" :aria-label="dialogTitle" /><!-- TAB 1: Subtitles --><div v-if="activeTab === 'subtitles' && isSingleMode" class="space-y-4">
        <div
          v-if="loading"
          class="text-xs flex items-center justify-center gap-2 py-8 text-muted-foreground"
        >
          <LuLoader2 class="h-4 w-4 animate-spin text-primary" aria-hidden="true" /><span>{{ t('tool.modals.videoTools.scanningSubs') }}</span>
        </div><template v-else>
          <!-- Sidecar subtitles --><div class="space-y-3 rounded-lg bg-background p-4">
            <div class="text-sm font-medium text-foreground">
              {{ t('tool.modals.videoTools.sidecarHeading', { count: subtitles.length }) }}
            </div><div v-if="subtitles.length === 0" class="text-xs text-muted-foreground">
              {{ t('tool.modals.videoTools.noSidecarSubs') }}
            </div><div v-else class="space-y-3">
              <div
                role="radiogroup"
                :aria-label="t('tool.modals.videoTools.sidecarHeading', { count: subtitles.length })"
                class="space-y-1.5"
              >
                <div
                  v-for="sub in subtitles"
                  :key="sub.filename"
                  class="flex w-full items-center justify-between gap-2 rounded-md px-3 py-2 transition"
                  :class="selectedSubName === sub.filename ? 'bg-secondary/65' : 'bg-card'"
                >
                  <button type="button" role="radio" :aria-checked="selectedSubName === sub.filename" @click="selectedSubName = sub.filename" class="inline-flex cursor-pointer items-center gap-2 text-sm text-foreground min-w-0 flex-1"><span class="flex size-4 shrink-0 items-center justify-center rounded-full border border-input" :class="(selectedSubName === sub.filename) ? 'border-primary' : ''"><span v-if="selectedSubName === sub.filename" class="size-2 rounded-full bg-primary" /></span><span>{{ sub.filename }}</span></button><div class="flex shrink-0 items-center gap-1.5">
                    <span
                      class="text-[11px] font-medium rounded-full px-2 py-0.5"
                      :class="sub.is_utf8 ? 'bg-success/15 text-success' : 'bg-warning/15 text-warning'"
                    >
                      {{ sub.detected_encoding }}
                    </span><span
                      v-if="sub.language_tag"
                      class="text-[11px] font-medium rounded-full bg-muted px-2 py-0.5 text-muted-foreground"
                    >
                      {{ sub.language_tag }}
                    </span>
                  </div>
                </div>
              </div><div class="grid grid-cols-1 gap-3 pt-1 sm:grid-cols-2">
                <label class="inline-flex cursor-pointer items-start gap-2.5 text-sm"><Checkbox v-model="convertUtf8" /><span class="min-w-0 leading-snug"><span class="block font-medium text-foreground">{{ t('tool.modals.videoTools.convertUtf8') }}</span></span></label><div class="inline-flex items-center gap-2">
                  <span class="text-xs font-medium text-muted-foreground">
                    {{ t('tool.modals.musicTools.zhConvert') }}
                  </span><div class="w-48">
                    <SimpleSelect size="sm" :model-value="subZhDir" :options="zhSubOptions" @update:model-value="(v) => (subZhDir = v as '' | 't2s' | 's2t')" />
                  </div>
                </div><div class="flex flex-wrap items-end gap-2 sm:col-span-2">
                  <div class="w-36">
                    <FormField size="sm" v-model="subOffsetMsStr" type="number" step="100" :label="t('tool.modals.videoTools.offsetLabel')" />
                  </div><Button variant="outline" @click="shiftSubOffset(-500)">-0.5s</Button><Button variant="outline" @click="shiftSubOffset(500)">+0.5s</Button>
                </div><div class="flex flex-wrap items-center gap-2 sm:col-span-2">
                  <span class="text-xs font-medium text-muted-foreground">
                    {{ t('tool.modals.videoTools.renameSuffix') }}
                  </span><div class="w-44">
                    <SimpleSelect size="sm" v-model="renameLang" :options="renameLangOptions" />
                  </div><label class="inline-flex cursor-pointer items-start gap-2.5 text-sm"><Checkbox v-if="renameLang" v-model="subForced" /><span class="min-w-0 leading-snug"><span class="block font-medium text-foreground">{{ t('tool.modals.videoTools.forcedSub') }}</span></span></label>
                </div>
              </div><div class="flex justify-end">
                <Button :loading="busy" :disabled="!selectedSubName" @click="handleProcessSubtitle">{{ t('tool.modals.videoTools.applySubBtn') }}</Button>
              </div>
            </div>
          </div><!-- Embedded subtitle streams --><div class="space-y-2.5 rounded-lg bg-background p-4">
            <div class="flex items-center justify-between gap-2">
              <span class="text-sm font-medium text-foreground">
                {{ t('tool.modals.videoTools.embeddedHeading', { count: embeddedStreams.length }) }}
              </span><div class="w-36">
                <SimpleSelect size="sm" :model-value="extractExt" :options="extractExtOptions" @update:model-value="(v) => (extractExt = v as 'srt' | 'ass')" />
              </div>
            </div><div v-if="embeddedStreams.length === 0" class="text-xs text-muted-foreground">
              {{ t('tool.modals.videoTools.noEmbeddedSubs') }}
            </div><div v-else class="space-y-1.5">
              <div
                v-for="st in embeddedStreams"
                :key="st.stream_index"
                class="flex items-center justify-between rounded-md bg-card px-3 py-2"
              >
                <div class="min-w-0">
                  <span class="text-xs font-medium text-foreground">
                    {{
                      t('tool.modals.videoTools.streamLabel', {
                        index: st.stream_index,
                        codec: st.codec,
                      })
                    }}
                  </span><span class="text-xs ml-2 text-muted-foreground">
                    {{ st.language || 'und' }}{{ st.title ? ` (${st.title})` : '' }}
                  </span>
                </div><Button variant="secondary" :disabled="busy" @click="handleExtractStream(st)"><component :is="LuDownload" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.modals.videoTools.extractBtn') }}</Button>
              </div>
            </div>
          </div>
        </template>
      </div><!-- TAB 2: Batch Episode Remap --><div v-else class="space-y-3">
        <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <FormField size="sm" v-model="showTitle" :label="t('tool.forms.video.showTitle')" /><FormField size="sm" v-model="seasonNumberStr" type="number" min="0" :label="t('tool.modals.videoTools.seasonLabel')" />
        </div><div class="space-y-3 rounded-lg bg-background p-4">
          <div class="text-sm font-medium text-foreground">
            {{ t('tool.modals.videoTools.remapStrategy') }}
          </div><div class="grid grid-cols-1 gap-3 sm:grid-cols-12">
            <div class="flex flex-col gap-1 sm:col-span-8">
              <span class="text-xs font-medium text-muted-foreground">
                {{ t('tool.modals.videoTools.tabEpisodes') }}
              </span><SimpleSelect size="sm" :model-value="remapMode" :options="remapModeOptions" @update:model-value="(v) => (remapMode = v as 'sequential' | 'absolute_offset')" />
            </div><div v-if="remapMode === 'sequential'" class="sm:col-span-4">
              <FormField size="sm" v-model="startEpisodeStr" type="number" min="1" :label="t('tool.modals.videoTools.startEpisode')" />
            </div><div v-else class="sm:col-span-4">
              <FormField size="sm" v-model="episodeOffsetStr" type="number" :label="t('tool.modals.videoTools.episodeOffset')" />
            </div>
          </div><label class="inline-flex cursor-pointer items-start gap-2.5 text-sm"><Checkbox v-model="writeSeasonNfo" /><span class="min-w-0 leading-snug"><span class="block font-medium text-foreground">{{ t('tool.modals.videoTools.writeSeasonNfo') }}</span></span></label>
        </div><div class="flex justify-end">
          <Button :loading="busy" :disabled="sortedEntries.length === 0" @click="handleBatchRemap">{{ t('tool.modals.videoTools.applyRemapBtn', { count: sortedEntries.length }) }}</Button>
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
    </div><DialogFooter><div class="ml-auto">
        <Button variant="ghost" @click="emit('close')">{{ t('tool.common.close') }}</Button>
      </div></DialogFooter></DialogContent></Dialog></template>
