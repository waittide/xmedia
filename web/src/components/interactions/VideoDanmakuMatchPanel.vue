<script setup lang="ts">
import { ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { LuFileUp, LuSearch, LuSparkles, LuTrash2 } from 'vue-icons-plus/lu'
import {
  videoInteractionsApi,
  type LocalVideoXmlDanmakuDto,
  type PluginDanmakuItemDto,
  type VideoDanmakuSearchCandidateDto,
} from '@/api/interactions'
import { Button, Input, MdEmptyState, Spinner } from '@/components/ui'
import { useSnackbarStore } from '@/stores/snackbar'

const props = withDefaults(
  defineProps<{
    defaultQuery: string
    episodeLabel?: string
    localVideoId?: string | null
    hasUploadedXml?: boolean
    activeExternalLabel?: string | null
  }>(),
  {
    episodeLabel: '',
    localVideoId: null,
    hasUploadedXml: false,
    activeExternalLabel: null,
  },
)

const emit = defineEmits<{
  'loaded-external': [payload: { items: PluginDanmakuItemDto[]; label: string }]
  'clear-external': []
  'xml-updated': [payload: LocalVideoXmlDanmakuDto]
  'xml-deleted': []
}>()

const { t } = useI18n()
const snackbar = useSnackbarStore()

const keyword = ref(props.defaultQuery)
const searching = ref(false)
const searchedOnce = ref(false)
const sourcesQueried = ref(0)
const candidates = ref<VideoDanmakuSearchCandidateDto[]>([])
const loadingCandidateId = ref<string | null>(null)
const uploadingXml = ref(false)
const deletingXml = ref(false)
const fileInputRef = ref<HTMLInputElement | null>(null)

watch(
  () => props.defaultQuery,
  (next) => {
    if (!keyword.value.trim() && next) {
      keyword.value = next
    }
  },
)

async function runSearch(): Promise<void> {
  const q = keyword.value.trim()
  if (!q || searching.value) return
  searching.value = true
  searchedOnce.value = true
  try {
    const res = await videoInteractionsApi.searchOnlineDanmaku({
      title: props.defaultQuery || q,
      keyword: q,
      episode: props.episodeLabel || undefined,
    })
    sourcesQueried.value = res.sources_queried
    candidates.value = res.candidates
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    searching.value = false
  }
}

async function selectCandidate(cand: VideoDanmakuSearchCandidateDto): Promise<void> {
  if (loadingCandidateId.value) return
  const key = `${cand.source_id}:${cand.danmaku_id}`
  loadingCandidateId.value = key
  try {
    const res = await videoInteractionsApi.fetchOnlineDanmaku({
      source_id: cand.source_id,
      danmaku_id: cand.danmaku_id,
    })
    const label = [cand.title, cand.episode_title].filter(Boolean).join(' · ')
    emit('loaded-external', { items: res.items, label })
    snackbar.show({ message: t('interactions.danmakuLoadedToast', { count: res.items.length }) })
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    loadingCandidateId.value = null
  }
}

function triggerXmlPicker(): void {
  fileInputRef.value?.click()
}

async function onXmlFileChange(ev: Event): Promise<void> {
  const input = ev.target as HTMLInputElement | null
  const file = input?.files?.[0]
  if (input) input.value = ''
  if (!file || !props.localVideoId) return
  uploadingXml.value = true
  try {
    const res = await videoInteractionsApi.uploadLocalXmlDanmaku(props.localVideoId, file)
    emit('xml-updated', res)
    snackbar.show({ message: t('interactions.danmakuXmlUploadedToast', { count: res.total }) })
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    uploadingXml.value = false
  }
}

async function handleDeleteXml(): Promise<void> {
  if (!props.localVideoId || deletingXml.value) return
  deletingXml.value = true
  try {
    await videoInteractionsApi.deleteLocalXmlDanmaku(props.localVideoId)
    emit('xml-deleted')
    snackbar.show({ message: t('interactions.danmakuXmlDeletedToast') })
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    deletingXml.value = false
  }
}
</script>

<template>
  <div class="space-y-4 text-xs" @keydown.stop>
    <!-- Active external match banner -->
    <div
      v-if="activeExternalLabel"
      class="flex items-center justify-between gap-2 rounded-md border border-primary/40 bg-primary/10 px-3 py-2"
    >
      <span class="min-w-0 truncate font-medium text-foreground">
        {{ activeExternalLabel }}
      </span>
      <Button variant="ghost" size="xs" @click="emit('clear-external')">
        {{ t('interactions.danmakuClearExternal') }}
      </Button>
    </div>

    <!-- Third-Party Danmaku Plugin Search -->
    <div class="space-y-2.5">
      <form class="flex items-center gap-2" @submit.prevent="runSearch">
        <Input
          v-model="keyword"
          type="search"
          :placeholder="t('interactions.danmakuSearchPlaceholder')"
          class="h-8 flex-1 text-xs"
        />
        <Button type="submit" size="sm" :loading="searching" :disabled="!keyword.trim() || searching">
          <LuSearch class="size-3.5 shrink-0" aria-hidden="true" />
          {{ t('interactions.danmakuSearchBtn') }}
        </Button>
      </form>

      <div v-if="searching" class="flex items-center justify-center gap-2 py-6 text-muted-foreground">
        <Spinner />
        <span>{{ t('interactions.danmakuSearching') }}</span>
      </div>

      <MdEmptyState
        v-else-if="searchedOnce && sourcesQueried === 0"
        compact
        :icon="LuSparkles"
        :title="t('interactions.danmakuNoProviders')"
      />

      <MdEmptyState
        v-else-if="searchedOnce && candidates.length === 0"
        compact
        :icon="LuSearch"
        :title="t('interactions.danmakuNoCandidates')"
      />

      <div v-else-if="candidates.length > 0" class="max-h-72 space-y-1.5 overflow-y-auto pr-0.5">
        <button
          v-for="cand in candidates"
          :key="`${cand.source_id}:${cand.danmaku_id}`"
          type="button"
          :disabled="loadingCandidateId !== null"
          class="flex w-full cursor-pointer items-center justify-between gap-2 rounded-md border border-border/70 bg-card px-3 py-2 text-left transition-colors hover:border-border hover:bg-muted/60 disabled:opacity-50"
          @click="selectCandidate(cand)"
        >
          <div class="min-w-0 flex-1">
            <p class="truncate font-medium text-foreground">{{ cand.title }}</p>
            <p class="truncate text-[11px] text-muted-foreground">
              {{ [cand.episode_title, cand.source_name].filter(Boolean).join(' · ') }}
            </p>
          </div>
          <div class="flex shrink-0 items-center gap-2">
            <span
              v-if="cand.danmaku_count != null"
              class="text-[11px] text-muted-foreground tabular-nums"
            >
              {{ cand.danmaku_count }}
            </span>
            <Spinner
              v-if="loadingCandidateId === `${cand.source_id}:${cand.danmaku_id}`"
              class="size-3.5"
            />
          </div>
        </button>
      </div>
    </div>

    <!-- Local Video XML Upload Section -->
    <div v-if="localVideoId" class="space-y-2 border-t border-border pt-3.5">
      <p class="font-medium text-foreground">{{ t('interactions.danmakuXmlSection') }}</p>
      <p class="text-[11px] text-muted-foreground">{{ t('interactions.danmakuXmlHint') }}</p>
      <input
        ref="fileInputRef"
        type="file"
        accept=".xml,text/xml,application/xml"
        class="hidden"
        @change="onXmlFileChange"
      />
      <div class="flex flex-wrap items-center gap-2">
        <Button variant="outline" size="sm" :loading="uploadingXml" @click="triggerXmlPicker">
          <LuFileUp class="size-3.5 shrink-0" aria-hidden="true" />
          {{ t('interactions.danmakuXmlUploadBtn') }}
        </Button>
        <Button
          v-if="hasUploadedXml"
          variant="ghost"
          size="sm"
          class="text-destructive hover:text-destructive"
          :loading="deletingXml"
          @click="handleDeleteXml"
        >
          <LuTrash2 class="size-3.5 shrink-0" aria-hidden="true" />
          {{ t('interactions.danmakuXmlDeleteBtn') }}
        </Button>
      </div>
    </div>
  </div>
</template>
