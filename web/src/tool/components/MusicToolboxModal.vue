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
  LuDisc3,
  LuImage,
  LuMusic,
  LuScissors,
  LuSlidersHorizontal,
  LuVolume2,
} from 'vue-icons-plus/lu'
import { toolApi } from '../api'
import type { MediaFileDetail, MediaFileEntry } from '../types'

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

const activeTab = ref<'lyrics' | 'audio' | 'album'>('lyrics')
const busy = ref(false)
const errorMsg = ref('')
const successMsg = ref('')

// Lyrics state
const lyricsText = ref('')
const offsetMsStr = ref('0')
const stripCreditNoise = ref(true)
const zhDirection = ref<'t2s' | 's2t' | ''>('')
const syncMode = ref<'both' | 'sidecar_to_embedded' | 'embedded_to_sidecar' | 'none'>('both')

// Cover optimize state
const coverMaxDimStr = ref('1000')
const coverQuality = ref(86)

const tabOptions = computed(() => {
  const list: Array<{ value: 'lyrics' | 'audio' | 'album'; label: string; icon: typeof LuMusic }> = []
  if (isSingleMode.value) {
    list.push({ value: 'lyrics', label: t('tool.modals.musicTools.tabLyrics'), icon: LuSlidersHorizontal })
  }
  list.push({ value: 'audio', label: t('tool.modals.musicTools.tabAudio'), icon: LuVolume2 })
  list.push({ value: 'album', label: t('tool.modals.musicTools.tabAlbum'), icon: LuDisc3 })
  return list
})

const dialogTitle = computed(() =>
  isSingleMode.value && primaryEntry.value
    ? t('tool.modals.musicTools.titleSingle', { name: primaryEntry.value.file_name })
    : t('tool.modals.musicTools.titleBatch', { count: sortedEntries.value.length }),
)

const zhOptions = computed(() => [
  { value: '', label: t('tool.modals.batchMeta.zhNone') },
  { value: 't2s', label: t('tool.modals.batchMeta.zhT2s') },
  { value: 's2t', label: t('tool.modals.batchMeta.zhS2t') },
])

const syncModeOptions = computed(() => [
  { value: 'both', label: t('tool.modals.musicTools.syncBoth') },
  { value: 'sidecar_to_embedded', label: t('tool.modals.musicTools.syncEmbeddedOnly') },
  { value: 'embedded_to_sidecar', label: t('tool.modals.musicTools.syncSidecarOnly') },
  { value: 'none', label: t('tool.modals.musicTools.syncBufferOnly') },
])

const coverDimOptions = computed(() => [
  { value: '1200', label: '1200 px' },
  { value: '1000', label: '1000 px' },
  { value: '800', label: '800 px' },
])

// Album batch sync state
const albumName = ref('')
const albumArtist = ref('')
const trackArtist = ref('')
const albumYearStr = ref('')
const albumGenre = ref('')
const discNumberStr = ref('1')
const autoNumberTracks = ref(true)
const startTrackStr = ref('1')

let musicLoadSeq = 0

watch(
  [
    () => props.open,
    () => props.entries.length,
    () => primaryEntry.value?.root_id,
    () => primaryEntry.value?.rel_path,
  ],
  async ([isOpen]) => {
    const seq = ++musicLoadSeq
    if (!isOpen) return
    errorMsg.value = ''
    successMsg.value = ''
    offsetMsStr.value = '0'
    activeTab.value = isSingleMode.value ? 'lyrics' : 'album'

    if (isSingleMode.value && primaryEntry.value) {
      const target = primaryEntry.value
      try {
        const detail = await toolApi.inspectFile(target.root_id, target.rel_path, 'music')
        if (seq !== musicLoadSeq || !props.open) return
        if (detail.metadata.kind === 'music') {
          lyricsText.value =
            detail.metadata.data.sidecar_lrc || detail.metadata.data.embedded_lyrics || ''
          albumName.value = detail.metadata.data.album || ''
          albumArtist.value = detail.metadata.data.album_artist || detail.metadata.data.artist || ''
          albumYearStr.value =
            detail.metadata.data.year != null ? String(detail.metadata.data.year) : ''
          albumGenre.value = detail.metadata.data.genre || ''
        }
      } catch {
        // ignore preview error
      }
    }
  },
  { immediate: true },
)

function toOptInt(raw: string): number | undefined {
  if (!raw.trim()) return undefined
  const parsed = Number.parseInt(raw.trim(), 10)
  return Number.isFinite(parsed) ? parsed : undefined
}

function shiftOffset(delta: number): void {
  const cur = toOptInt(offsetMsStr.value) ?? 0
  offsetMsStr.value = String(cur + delta)
}

async function handleProcessLyrics(): Promise<void> {
  if (!primaryEntry.value) return
  busy.value = true
  errorMsg.value = ''
  successMsg.value = ''
  try {
    const res = await toolApi.runMusicLyricsTool(
      primaryEntry.value.root_id,
      primaryEntry.value.rel_path,
      {
        offset_ms: toOptInt(offsetMsStr.value) ?? 0,
        strip_credit_noise: stripCreditNoise.value,
        zh_direction: zhDirection.value || null,
        sync_mode: syncMode.value,
        custom_text: lyricsText.value.trim() ? lyricsText.value : undefined,
      },
    )
    lyricsText.value = res.report.final_lyrics
    offsetMsStr.value = '0'
    successMsg.value = t('tool.common.saved')
    emit('updated', res.detail)
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    busy.value = false
  }
}

async function handleOptimizeCover(): Promise<void> {
  if (!primaryEntry.value) return
  busy.value = true
  errorMsg.value = ''
  successMsg.value = ''
  try {
    const res = await toolApi.optimizeMusicCover(
      primaryEntry.value.root_id,
      primaryEntry.value.rel_path,
      Number(coverMaxDimStr.value) || 1000,
      coverQuality.value,
    )
    if (!res.report.had_cover) {
      successMsg.value = t('tool.modals.musicTools.noEmbeddedCover')
    } else if (!res.report.optimized) {
      successMsg.value = t('tool.modals.musicTools.coverAlreadyOptimal', {
        kb: (res.report.before_bytes / 1024).toFixed(1),
      })
    } else {
      successMsg.value = t('tool.modals.musicTools.coverOptimized', {
        before: (res.report.before_bytes / 1024).toFixed(1),
        after: (res.report.after_bytes / 1024).toFixed(1),
        w: res.report.width,
        h: res.report.height,
      })
      emit('updated', res.detail)
    }
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    busy.value = false
  }
}

async function handleReplayGain(): Promise<void> {
  if (!props.rootId || sortedEntries.value.length === 0) return
  busy.value = true
  errorMsg.value = ''
  successMsg.value = ''
  try {
    const rep = await toolApi.applyMusicReplayGain(
      props.rootId,
      sortedEntries.value.map((e) => e.rel_path),
    )
    successMsg.value = t('tool.modals.musicTools.replayGainDone', { count: rep.processed })
    emit('completed')
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    busy.value = false
  }
}

async function handleSplitCue(): Promise<void> {
  if (!primaryEntry.value) return
  busy.value = true
  errorMsg.value = ''
  successMsg.value = ''
  try {
    const rep = await toolApi.splitMusicCue(primaryEntry.value.root_id, primaryEntry.value.rel_path)
    successMsg.value = t('tool.modals.musicTools.cueDone', { count: rep.created_files.length })
    emit('completed')
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    busy.value = false
  }
}

async function handleBatchSyncAlbum(): Promise<void> {
  if (!props.rootId || sortedEntries.value.length === 0) return
  busy.value = true
  errorMsg.value = ''
  successMsg.value = ''
  try {
    const rep = await toolApi.batchSyncMusicAlbum(
      props.rootId,
      sortedEntries.value.map((e) => e.rel_path),
      {
        album: albumName.value.trim() || undefined,
        album_artist: albumArtist.value.trim() || undefined,
        artist: trackArtist.value.trim() || undefined,
        year: toOptInt(albumYearStr.value),
        genre: albumGenre.value.trim() || undefined,
        disc_number: toOptInt(discNumberStr.value),
        auto_number_tracks: autoNumberTracks.value,
        start_track: toOptInt(startTrackStr.value) ?? 1,
      },
    )
    successMsg.value = t('tool.modals.musicTools.albumSynced', { count: rep.updated_count })
    emit('completed')
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    busy.value = false
  }
}
</script>

<template><Dialog :open="open" :disable-close="!(!busy)" @update:open="(v: boolean) => { if (!v) { !busy && emit('close') } }"><DialogContent :disable-close="!(!busy)" class="flex flex-col sm:max-w-2xl"><DialogHeader class="flex-row items-start justify-between gap-3 pr-8"><div class="flex min-w-0 flex-col gap-1"><DialogTitle class="flex items-center gap-2"><LuMusic class="h-5 w-5" aria-hidden="true" /><span>{{ dialogTitle }}</span></DialogTitle><DialogDescription>{{ t('tool.modals.musicTools.subtitle') }}</DialogDescription></div></DialogHeader><div class="space-y-4 py-1">
      <TabBar v-model="activeTab" :tabs="tabOptions" :aria-label="dialogTitle" /><!-- TAB 1: Lyrics --><div v-if="activeTab === 'lyrics' && isSingleMode" class="space-y-3">
        <div class="flex flex-wrap items-end gap-2">
          <div class="w-36">
            <FormField size="sm" v-model="offsetMsStr" type="number" step="100" :label="t('tool.modals.musicTools.offsetLabel')" />
          </div><Button variant="outline" @click="shiftOffset(-500)">-0.5s</Button><Button variant="outline" @click="shiftOffset(-100)">-0.1s</Button><Button variant="outline" @click="shiftOffset(100)">+0.1s</Button><Button variant="outline" @click="shiftOffset(500)">+0.5s</Button>
        </div><div class="flex flex-wrap items-center gap-4">
          <label class="inline-flex cursor-pointer items-start gap-2.5 text-sm"><Checkbox v-model="stripCreditNoise" /><span class="min-w-0 leading-snug"><span class="block font-medium text-foreground">{{ t('tool.modals.musicTools.stripNoise') }}</span></span></label><div class="inline-flex items-center gap-1.5">
            <span class="text-xs font-medium text-muted-foreground">
              {{ t('tool.modals.musicTools.zhConvert') }}
            </span><div class="w-28">
              <SimpleSelect size="sm" :model-value="zhDirection" :options="zhOptions" @update:model-value="(v) => (zhDirection = v as '' | 't2s' | 's2t')" />
            </div>
          </div><div class="inline-flex items-center gap-1.5">
            <span class="text-xs font-medium text-muted-foreground">
              {{ t('tool.modals.musicTools.syncTarget') }}
            </span><div class="w-48">
              <SimpleSelect size="sm" :model-value="syncMode" :options="syncModeOptions" @update:model-value="(v) => (syncMode = v as 'both' | 'sidecar_to_embedded' | 'embedded_to_sidecar' | 'none')" />
            </div>
          </div>
        </div><FormField v-model="lyricsText" multiline :rows="11" :placeholder="t('tool.modals.musicTools.lyricsPlaceholder')" :aria-label="t('tool.modals.musicTools.tabLyrics')" /><div class="flex justify-end">
          <Button :loading="busy" @click="handleProcessLyrics">{{ t('tool.modals.musicTools.applyLyrics') }}</Button>
        </div>
      </div><!-- TAB 2: Audio / ReplayGain / Cover / CUE --><div v-else-if="activeTab === 'audio'" class="space-y-3.5">
        <div class="rounded-lg bg-background p-4">
          <div class="text-sm font-medium mb-1 flex items-center gap-2 text-foreground">
            <LuVolume2 class="h-4 w-4 text-primary" aria-hidden="true" /><span>{{ t('tool.modals.musicTools.replayGainHeading') }}</span>
          </div><p class="text-xs mb-3 text-muted-foreground">
            {{ t('tool.modals.musicTools.replayGainDesc') }}
          </p><Button :loading="busy" @click="handleReplayGain">{{ t('tool.modals.musicTools.runReplayGain', { count: sortedEntries.length }) }}</Button>
        </div><div v-if="isSingleMode" class="rounded-lg bg-background p-4">
          <div class="text-sm font-medium mb-1 flex items-center gap-2 text-foreground">
            <LuImage class="h-4 w-4 text-primary" aria-hidden="true" /><span>{{ t('tool.modals.musicTools.coverOptHeading') }}</span>
          </div><p class="text-xs mb-3 text-muted-foreground">
            {{ t('tool.modals.musicTools.coverOptDesc') }}
          </p><div class="flex flex-wrap items-center gap-3">
            <div class="inline-flex items-center gap-1.5">
              <span class="text-xs font-medium text-muted-foreground">
                {{ t('tool.modals.musicTools.maxEdge') }}
              </span><div class="w-36">
                <SimpleSelect size="sm" v-model="coverMaxDimStr" :options="coverDimOptions" />
              </div>
            </div><Button variant="secondary" :loading="busy" @click="handleOptimizeCover">{{ t('tool.modals.musicTools.optCoverBtn') }}</Button>
          </div>
        </div><div v-if="isSingleMode" class="rounded-lg bg-background p-4">
          <div class="text-sm font-medium mb-1 flex items-center gap-2 text-foreground">
            <LuScissors class="h-4 w-4 text-primary" aria-hidden="true" /><span>{{ t('tool.modals.musicTools.cueHeading') }}</span>
          </div><p class="text-xs mb-3 text-muted-foreground">
            {{ t('tool.modals.musicTools.cueDesc') }}
          </p><Button variant="secondary" :loading="busy" @click="handleSplitCue">{{ t('tool.modals.musicTools.splitCueBtn') }}</Button>
        </div>
      </div><!-- TAB 3: Album Cluster Batch Sync --><div v-else class="space-y-3">
        <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <FormField size="sm" v-model="albumName" :label="t('tool.modals.musicTools.albumKeepEmpty')" /><FormField size="sm" v-model="albumArtist" :label="t('tool.forms.music.albumArtist')" /><FormField size="sm" v-model="trackArtist" :label="t('tool.modals.musicTools.trackArtistKeepEmpty')" /><FormField size="sm" v-model="albumGenre" :label="t('tool.forms.music.genre')" /><FormField size="sm" v-model="albumYearStr" type="number" :label="t('tool.forms.music.year')" /><FormField size="sm" v-model="discNumberStr" type="number" min="1" :label="t('tool.forms.music.disc')" />
        </div><div class="flex flex-wrap items-center justify-between gap-3 rounded-lg bg-background p-4">
          <label class="inline-flex cursor-pointer items-start gap-2.5 text-sm"><Checkbox v-model="autoNumberTracks" /><span class="min-w-0 leading-snug"><span class="block font-medium text-foreground">{{ t('tool.modals.musicTools.autoTrackNumbers') }}</span></span></label><div v-if="autoNumberTracks" class="w-32">
            <FormField size="sm" v-model="startTrackStr" type="number" min="1" :label="t('tool.modals.musicTools.startTrack')" />
          </div>
        </div><div class="flex justify-end">
          <Button :loading="busy" @click="handleBatchSyncAlbum">{{ t('tool.modals.musicTools.syncAlbumBtn', { count: sortedEntries.length }) }}</Button>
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
