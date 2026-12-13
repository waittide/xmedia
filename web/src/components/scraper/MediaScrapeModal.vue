<script setup lang="ts">
import OptionalFields from '@/components/ui/OptionalFields.vue'
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuCheck,
  LuImage,
  LuLayers,
  LuLoader2,
  LuLock,
  LuSearch,
  LuSparkles,
  LuStar,
  LuUnlock,
} from 'vue-icons-plus/lu'
import {
  resolveScraperPreviewImageUrl,
  scraperApi,
  type AggregateScrapeResponseDto,
  type ArtworkCandidateDto,
  type FieldSourceBadgeDto,
  type ScrapeApplyReportDto,
  type ScrapeCandidateDto,
  type ScrapeConfidenceDto,
  type ScrapeEntityKind,
  type ScrapeQueryDto,
  type ScrapedMetadataDto,
  type ScrapeTargetKind,
} from '@/api/scraper'
import {
  Badge,
  Button,
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Input,
  Switch,
} from '@/components/ui'
import { useEventsStore } from '@/stores/events'
import { useSnackbarStore } from '@/stores/snackbar'

const props = defineProps<{
  open: boolean
  entityKind: ScrapeEntityKind
  entityId: string
  initialTitle?: string
  initialQuery?: ScrapeQueryDto | null
  initialWriteSidecar?: boolean
}>()

const emit = defineEmits<{
  'update:open': [value: boolean]
  applied: [report: ScrapeApplyReportDto]
}>()

const { t } = useI18n()
const snackbar = useSnackbarStore()
const eventsStore = useEventsStore()

const keyword = ref('')
const creator = ref('')
const yearText = ref('')
const isbn = ref('')
const targetKind = ref<ScrapeTargetKind>('movie')

const onlyFillMissing = ref(false)
const applyCover = ref(true)
const writeSidecar = ref(true)

const searching = ref(false)
const loadingDetail = ref(false)
const applying = ref(false)
const scrapingEpisodes = ref(false)
const savingLocks = ref(false)
const errorMsg = ref('')

const candidates = ref<ScrapeCandidateDto[]>([])
const mergedResult = ref<AggregateScrapeResponseDto | null>(null)
const activeMetadata = ref<ScrapedMetadataDto | null>(null)
const activeFieldSources = ref<Record<string, FieldSourceBadgeDto>>({})
const activeConfidence = ref<ScrapeConfidenceDto | null>(null)
const artworkPool = ref<ArtworkCandidateDto[]>([])
const selectedCoverUrl = ref<string | null>(null)
const selectedCandidateKey = ref<string>('__merged__')
const savedExternalIds = ref<Record<string, string>>({})
const lockedFields = ref<string[]>([])

// Monotonic request sequence & AbortController prevent stale async responses from overwriting newer UI state
let requestSeq = 0
let activeAbort: AbortController | null = null

function nextAbortSignal(): { seq: number; signal: AbortSignal } {
  activeAbort?.abort()
  activeAbort = new AbortController()
  return { seq: ++requestSeq, signal: activeAbort.signal }
}

function isAbortError(err: unknown): boolean {
  return err instanceof DOMException && err.name === 'AbortError'
}

const isBook = computed(() => props.entityKind === 'book')
const isVideoShow = computed(() => props.entityKind === 'video_show')

const lockableFieldDefs = computed(() => {
  const base = [
    { key: 'title', label: t('scraper.fieldTitle') },
    { key: 'cover', label: t('scraper.fieldCover') },
    { key: 'year', label: t('scraper.fieldYear') },
    { key: 'tags', label: t('scraper.fieldTags') },
  ]
  if (props.entityKind !== 'music_album' && props.entityKind !== 'music_track') {
    base.splice(1, 0, { key: 'summary', label: t('scraper.fieldSummary') })
  }
  if (
    props.entityKind !== 'video_movie' &&
    props.entityKind !== 'video_show' &&
    props.entityKind !== 'video_episode'
  ) {
    base.splice(1, 0, { key: 'creators', label: t('scraper.fieldCreator') })
  }
  return base
})

const resolvedTmdbId = computed(() => {
  if (activeMetadata.value?.external_ids?.tmdb) return activeMetadata.value.external_ids.tmdb
  if (activeMetadata.value?.provider_id === 'tmdb' && activeMetadata.value.external_id) {
    return activeMetadata.value.external_id
  }
  return savedExternalIds.value.tmdb || null
})

const coverCandidates = computed(() => artworkPool.value.filter((a) => a.slot === 'cover'))

const effectiveCoverPreview = computed(() =>
  resolveScraperPreviewImageUrl(selectedCoverUrl.value || activeMetadata.value?.cover_url || null),
)

const confidenceBadgeClass = computed(() => {
  const tier = activeConfidence.value?.tier
  if (tier === 'high') return 'bg-emerald-500/15 text-emerald-700 dark:text-emerald-300'
  if (tier === 'medium') return 'bg-amber-500/15 text-amber-700 dark:text-amber-300'
  return 'bg-destructive/15 text-destructive'
})

const confidenceLabel = computed(() => {
  const c = activeConfidence.value
  if (!c) return ''
  if (c.tier === 'high') return t('scraper.confidenceHigh', { score: c.score })
  if (c.tier === 'medium') return t('scraper.confidenceMedium', { score: c.score })
  return t('scraper.confidenceLow', { score: c.score })
})

function defaultTargetForEntity(kind: ScrapeEntityKind): ScrapeTargetKind {
  switch (kind) {
    case 'book':
      return 'book'
    case 'comic_series':
      return 'comic'
    case 'music_album':
      return 'music_album'
    case 'music_track':
      return 'music_track'
    case 'video_movie':
      return 'movie'
    case 'video_show':
    case 'video_episode':
      return 'tv_show'
  }
}

function buildQuery(): ScrapeQueryDto {
  const parsedYear = Number.parseInt(yearText.value.trim(), 10)
  return {
    target: targetKind.value,
    keyword: keyword.value.trim(),
    artist_or_author: creator.value.trim() || null,
    year: Number.isFinite(parsedYear) && parsedYear > 1800 ? parsedYear : null,
    isbn: isbn.value.trim() || null,
  }
}

function applyQueryFields(q: ScrapeQueryDto): void {
  if (q.target) targetKind.value = q.target
  keyword.value = q.keyword || props.initialTitle || ''
  creator.value = q.artist_or_author || ''
  yearText.value = q.year ? String(q.year) : ''
  isbn.value = q.isbn || ''
}

async function initModal(): Promise<void> {
  const { seq, signal } = nextAbortSignal()
  errorMsg.value = ''
  candidates.value = []
  mergedResult.value = null
  activeMetadata.value = null
  activeFieldSources.value = {}
  activeConfidence.value = null
  artworkPool.value = []
  selectedCoverUrl.value = null
  selectedCandidateKey.value = '__merged__'
  savedExternalIds.value = {}
  lockedFields.value = []
  targetKind.value = defaultTargetForEntity(props.entityKind)
  onlyFillMissing.value = false
  applyCover.value = true
  writeSidecar.value = props.initialWriteSidecar ?? true

  try {
    const resolved = await scraperApi.resolveEntityQuery(props.entityKind, props.entityId, {
      signal,
    })
    if (seq !== requestSeq) return
    writeSidecar.value = resolved.write_sidecar_default
    savedExternalIds.value = resolved.external_ids ?? {}
    lockedFields.value = resolved.locked_fields ?? []
    if (props.initialQuery) {
      applyQueryFields(props.initialQuery)
    } else {
      applyQueryFields(resolved.query)
    }
    if (keyword.value.trim() || isbn.value.trim()) {
      await runAggregate()
    }
  } catch (err) {
    if (isAbortError(err) || seq !== requestSeq) return
    if (props.initialQuery) {
      applyQueryFields(props.initialQuery)
      await runAggregate()
      return
    }
    keyword.value = props.initialTitle ?? ''
    errorMsg.value = err instanceof Error ? err.message : String(err)
  }
}

async function runAggregate(): Promise<void> {
  const q = buildQuery()
  if (!q.keyword && !q.isbn) return
  const { seq, signal } = nextAbortSignal()
  searching.value = true
  loadingDetail.value = false
  errorMsg.value = ''
  try {
    const agg = await scraperApi.aggregate(q, { signal })
    if (seq !== requestSeq) return
    mergedResult.value = agg
    candidates.value = agg.candidates
    activeMetadata.value = agg.merged.metadata
    activeFieldSources.value = agg.merged.field_sources
    activeConfidence.value = agg.merged.confidence
    artworkPool.value = agg.merged.artwork_candidates ?? []
    selectedCoverUrl.value = agg.merged.metadata.cover_url
    selectedCandidateKey.value = '__merged__'
  } catch (err) {
    if (isAbortError(err) || seq !== requestSeq) return
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    if (seq === requestSeq) searching.value = false
  }
}

function selectMerged(): void {
  if (!mergedResult.value) return
  selectedCandidateKey.value = '__merged__'
  activeMetadata.value = mergedResult.value.merged.metadata
  activeFieldSources.value = mergedResult.value.merged.field_sources
  activeConfidence.value = mergedResult.value.merged.confidence
  selectedCoverUrl.value = mergedResult.value.merged.metadata.cover_url
}

async function selectCandidate(cand: ScrapeCandidateDto): Promise<void> {
  const key = `${cand.provider_id}::${cand.external_id}`
  selectedCandidateKey.value = key
  const { seq, signal } = nextAbortSignal()
  loadingDetail.value = true
  errorMsg.value = ''
  try {
    const detail = await scraperApi.fetchDetail(
      {
        provider_id: cand.provider_id,
        external_id: cand.external_id,
        target: cand.target,
      },
      { signal },
    )
    if (seq !== requestSeq) return
    activeMetadata.value = detail
    activeFieldSources.value = {}
    activeConfidence.value = null
    selectedCoverUrl.value = detail.cover_url
    if (
      detail.cover_url &&
      !artworkPool.value.some((a) => a.slot === 'cover' && a.url === detail.cover_url)
    ) {
      artworkPool.value = [
        {
          slot: 'cover',
          url: detail.cover_url,
          provider_id: cand.provider_id,
          provider_name: cand.provider_name,
        },
        ...artworkPool.value,
      ]
    }
  } catch (err) {
    if (isAbortError(err) || seq !== requestSeq) return
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    if (seq === requestSeq) loadingDetail.value = false
  }
}

async function toggleLockedField(field: string): Promise<void> {
  if (savingLocks.value) return
  const exists = lockedFields.value.includes(field)
  const next = exists
    ? lockedFields.value.filter((f) => f !== field)
    : [...lockedFields.value, field]
  savingLocks.value = true
  try {
    const updated = await scraperApi.updateEntityState({
      entity_kind: props.entityKind,
      entity_id: props.entityId,
      locked_fields: next,
    })
    lockedFields.value = updated.locked_fields
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    savingLocks.value = false
  }
}

async function handleApply(): Promise<void> {
  if (!activeMetadata.value || applying.value) return
  applying.value = true
  errorMsg.value = ''
  try {
    const report = await scraperApi.apply({
      entity_kind: props.entityKind,
      entity_id: props.entityId,
      metadata: activeMetadata.value,
      only_fill_missing: onlyFillMissing.value,
      apply_cover: applyCover.value,
      selected_cover_url: selectedCoverUrl.value,
      write_sidecar: writeSidecar.value,
    })
    eventsStore.bumpDomain(report.media_kind)
    if (report.sidecar_warning) {
      snackbar.show({
        message: t('scraper.appliedSidecarWarnToast', { warning: report.sidecar_warning }),
      })
    } else if (report.sidecar_written) {
      snackbar.show(t('scraper.appliedWithSidecarToast', { title: report.title }))
    } else {
      snackbar.show(t('scraper.appliedToast', { title: report.title }))
    }
    emit('applied', report)
    emit('update:open', false)
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    applying.value = false
  }
}

async function handleScrapeShowEpisodes(): Promise<void> {
  if (!isVideoShow.value || scrapingEpisodes.value) return
  scrapingEpisodes.value = true
  errorMsg.value = ''
  try {
    const report = await scraperApi.scrapeShowEpisodes(props.entityId, {
      provider_id: resolvedTmdbId.value ? 'tmdb' : undefined,
      external_id: resolvedTmdbId.value ?? undefined,
      only_fill_missing: onlyFillMissing.value,
      write_sidecar: writeSidecar.value,
    })
    eventsStore.bumpDomain('video')
    snackbar.show(
      t('scraper.scrapeEpisodesDoneToast', {
        seasons: report.seasons_fetched,
        episodes: report.episodes_updated,
      }),
    )
    emit('applied', {
      media_kind: 'video',
      entity_kind: 'video_show',
      entity_id: props.entityId,
      title: activeMetadata.value?.title || props.initialTitle || '',
      db_updated: report.episodes_updated > 0,
      cover_updated: false,
      sidecar_written: !report.sidecar_warning && report.episodes_updated > 0,
      sidecar_warning: report.sidecar_warning,
    })
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    scrapingEpisodes.value = false
  }
}

watch(
  () => [props.open, props.entityKind, props.entityId] as const,
  ([isOpen]) => {
    if (isOpen && props.entityId) {
      void initModal()
    } else {
      activeAbort?.abort()
    }
  },
  { immediate: true },
)

onBeforeUnmount(() => {
  activeAbort?.abort()
})
</script>

<template>
  <Dialog
    :open="open"
    :disable-close="applying || scrapingEpisodes"
    @update:open="(v: boolean) => { if (!applying && !scrapingEpisodes) emit('update:open', v) }"
  >
    <DialogContent mobile-page :disable-close="applying || scrapingEpisodes" class="flex max-h-[90vh] flex-col gap-3.5 overflow-hidden sm:max-w-4xl">
      <DialogHeader class="pr-8">
        <DialogTitle class="flex items-center gap-2">
          <LuSparkles class="size-5 text-primary" />
          <span>{{ t('scraper.modalTitle') }}</span>
        </DialogTitle>
      </DialogHeader>

      <!-- Search Form -->
      <form class="grid grid-cols-1 gap-2 sm:grid-cols-[1fr_auto]" @submit.prevent="runAggregate">
        <Input v-model="keyword" :aria-label="t('scraper.keywordLabel')" :placeholder="t('scraper.keywordLabel')" :disabled="searching" />
        <OptionalFields class="sm:col-span-full sm:row-start-2" :label="t('settings.advancedFilters')" :summary="[creator, yearText, isbn].filter(Boolean).join(' · ')">
          <div class="grid gap-2 sm:grid-cols-2">
            <Input v-model="creator" :aria-label="t('scraper.creatorLabel')" :placeholder="t('scraper.creatorLabel')" :disabled="searching" />
            <Input v-model="yearText" :aria-label="t('scraper.yearLabel')" :placeholder="t('scraper.yearLabel')" :disabled="searching" />
            <Input v-if="isBook" v-model="isbn" :aria-label="t('scraper.isbnLabel')" :placeholder="t('scraper.isbnLabel')" :disabled="searching" />
          </div>
        </OptionalFields>
        <div>
          <Button
            type="submit"
            class="w-full sm:w-auto"
            :loading="searching"
            :disabled="!keyword.trim() && !isbn.trim()"
          >
            <LuSearch v-if="!searching" class="size-4 shrink-0" />
            <span>{{ t('scraper.aggregateBtn') }}</span>
          </Button>
        </div>
      </form>

      <div
        v-if="errorMsg"
        role="alert"
        class="rounded-md bg-destructive/15 px-3.5 py-2 text-xs text-destructive"
      >
        {{ errorMsg }}
      </div>

      <!-- Two-pane Results: Candidates List + Detail & Artwork Pool -->
      <div class="grid min-h-0 flex-1 grid-cols-1 gap-4 overflow-y-auto md:grid-cols-12">
        <!-- Left: Candidates -->
        <div class="flex flex-col gap-2 md:col-span-5 md:max-h-[44vh] md:overflow-y-auto md:pr-1">
          <div class="flex items-center justify-between text-xs font-medium text-muted-foreground">
            <span>{{ t('scraper.candidatesTitle', { count: candidates.length }) }}</span>
          </div>

          <button
            v-if="mergedResult && mergedResult.merged.metadata.title"
            type="button"
            class="flex items-center justify-between gap-2 rounded-lg border px-3 py-2 text-left transition-colors"
            :class="
              selectedCandidateKey === '__merged__'
                ? 'border-primary bg-primary/10'
                : 'border-border hover:bg-muted/60'
            "
            @click="selectMerged"
          >
            <div class="min-w-0 flex-1">
              <div class="flex items-center gap-1.5 text-sm font-semibold text-foreground">
                <LuSparkles class="size-3.5 shrink-0 text-primary" />
                <span class="truncate">{{ mergedResult.merged.metadata.title }}</span>
              </div>
              <p class="mt-0.5 truncate text-xs text-muted-foreground">
                {{ t('scraper.mergedPreviewTitle') }} ·
                {{ Object.keys(mergedResult.details_by_provider).length }}
              </p>
            </div>
            <span
              v-if="mergedResult.merged.confidence"
              class="shrink-0 rounded-full px-2 py-0.5 text-[11px] font-medium"
              :class="confidenceBadgeClass"
            >
              {{ mergedResult.merged.confidence.score }}%
            </span>
          </button>

          <button
            v-for="cand in candidates"
            :key="cand.provider_id + '::' + cand.external_id"
            type="button"
            class="flex items-start gap-2.5 rounded-lg border p-2 text-left transition-colors"
            :class="
              selectedCandidateKey === cand.provider_id + '::' + cand.external_id
                ? 'border-primary bg-primary/10'
                : 'border-border hover:bg-muted/60'
            "
            @click="selectCandidate(cand)"
          >
            <img
              v-if="cand.cover_url"
              :src="resolveScraperPreviewImageUrl(cand.cover_url)"
              :alt="cand.title"
              class="h-14 w-10 shrink-0 rounded object-cover bg-muted"
              loading="lazy"
            />
            <div
              v-else
              class="flex h-14 w-10 shrink-0 items-center justify-center rounded bg-muted text-muted-foreground"
            >
              <LuImage class="size-4" />
            </div>
            <div class="min-w-0 flex-1">
              <div class="flex items-center gap-1.5">
                <span class="truncate text-sm font-medium text-foreground">{{ cand.title }}</span>
                <span v-if="cand.year" class="shrink-0 text-xs text-muted-foreground">
                  ({{ cand.year }})
                </span>
              </div>
              <p v-if="cand.subtitle" class="mt-0.5 truncate text-xs text-muted-foreground">
                {{ cand.subtitle }}
              </p>
              <Badge variant="secondary" class="mt-1 text-[10px]">{{ cand.provider_name }}</Badge>
            </div>
          </button>

          <p
            v-if="!searching && candidates.length === 0"
            class="rounded-md bg-muted/50 px-3 py-6 text-center text-xs text-muted-foreground"
          >
            {{ t('scraper.noMatchHint') }}
          </p>
        </div>

        <!-- Right: Selected Preview + Artwork Candidate Pool -->
        <div
          class="flex flex-col gap-3 rounded-lg border border-border bg-muted/20 p-3.5 md:col-span-7 md:max-h-[44vh] md:overflow-y-auto"
        >
          <div
            v-if="searching || loadingDetail"
            class="flex items-center justify-center gap-2 py-12 text-sm text-muted-foreground"
          >
            <LuLoader2 class="size-4 animate-spin" />
            <span>{{ t('common.loading') }}</span>
          </div>

          <template v-else-if="activeMetadata && (activeMetadata.title || activeMetadata.cover_url)">
            <div class="flex items-start gap-3.5">
              <img
                v-if="effectiveCoverPreview"
                :src="effectiveCoverPreview"
                :alt="activeMetadata.title || ''"
                class="h-32 w-24 shrink-0 rounded-md object-cover shadow-sm bg-muted"
              />
              <div
                v-else
                class="flex h-32 w-24 shrink-0 items-center justify-center rounded-md bg-muted text-muted-foreground"
              >
                <LuImage class="size-6" />
              </div>

              <div class="min-w-0 flex-1 space-y-1.5">
                <div class="flex flex-wrap items-center gap-2">
                  <h3 class="text-base font-semibold text-foreground">
                    {{ activeMetadata.title || '—' }}
                  </h3>
                  <span
                    v-if="activeConfidence"
                    class="rounded-full px-2 py-0.5 text-[11px] font-medium"
                    :class="confidenceBadgeClass"
                  >
                    {{ confidenceLabel }}
                  </span>
                </div>
                <p v-if="activeMetadata.original_title" class="text-xs text-muted-foreground">
                  {{ activeMetadata.original_title }}
                </p>
                <div class="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
                  <span v-if="activeMetadata.creators.length">
                    {{ activeMetadata.creators.join(' / ') }}
                  </span>
                  <span v-if="activeMetadata.year">· {{ activeMetadata.year }}</span>
                  <span v-if="activeMetadata.publisher_or_studio">
                    · {{ activeMetadata.publisher_or_studio }}
                  </span>
                  <span
                    v-if="activeMetadata.rating"
                    class="inline-flex items-center gap-0.5 text-amber-500"
                  >
                    <LuStar class="size-3" /> {{ activeMetadata.rating.toFixed(1) }}
                  </span>
                </div>
                <div
                  v-if="activeMetadata.genres.length || activeMetadata.tags.length"
                  class="flex flex-wrap gap-1 pt-0.5"
                >
                  <Badge
                    v-for="tag in [...activeMetadata.genres, ...activeMetadata.tags].slice(0, 8)"
                    :key="tag"
                    variant="outline"
                    class="text-[11px]"
                  >
                    {{ tag }}
                  </Badge>
                </div>
                <div v-if="Object.keys(activeFieldSources).length" class="flex flex-wrap gap-1 pt-1">
                  <span
                    v-if="activeFieldSources.title"
                    class="rounded bg-muted px-1.5 py-0.5 text-[10px] text-muted-foreground"
                  >
                    {{ activeFieldSources.title.provider_name }}
                  </span>
                  <span
                    v-if="
                      activeFieldSources.summary &&
                      activeFieldSources.summary.provider_id !== activeFieldSources.title?.provider_id
                    "
                    class="rounded bg-muted px-1.5 py-0.5 text-[10px] text-muted-foreground"
                  >
                    {{ t('scraper.fieldSummary') }}: {{ activeFieldSources.summary.provider_name }}
                  </span>
                  <span
                    v-if="
                      activeFieldSources.cover_url &&
                      activeFieldSources.cover_url.provider_id !==
                        activeFieldSources.title?.provider_id
                    "
                    class="rounded bg-muted px-1.5 py-0.5 text-[10px] text-muted-foreground"
                  >
                    {{ t('scraper.fieldCover') }}: {{ activeFieldSources.cover_url.provider_name }}
                  </span>
                </div>
              </div>
            </div>

            <p
              v-if="activeMetadata.summary || activeMetadata.show_summary"
              class="line-clamp-4 whitespace-pre-line text-xs leading-relaxed text-muted-foreground"
            >
              {{ activeMetadata.show_summary || activeMetadata.summary }}
            </p>

            <!-- Multi-source Artwork Candidate Pool -->
            <div v-if="coverCandidates.length > 1" class="space-y-1.5 border-t border-border pt-2.5">
              <p class="text-xs font-medium text-muted-foreground">
                {{ t('scraper.artworkPoolTitle') }}
              </p>
              <div class="flex gap-2 overflow-x-auto pb-1">
                <button
                  v-for="art in coverCandidates"
                  :key="art.url"
                  type="button"
                  class="relative shrink-0 overflow-hidden rounded-md border-2 transition-all"
                  :class="
                    (selectedCoverUrl || activeMetadata.cover_url) === art.url
                      ? 'border-primary ring-2 ring-primary/30'
                      : 'border-transparent opacity-75 hover:opacity-100'
                  "
                  :title="art.provider_name"
                  @click="selectedCoverUrl = art.url"
                >
                  <img
                    :src="resolveScraperPreviewImageUrl(art.url)"
                    :alt="art.provider_name"
                    class="h-20 w-14 object-cover bg-muted"
                    loading="lazy"
                  />
                  <span
                    class="absolute inset-x-0 bottom-0 truncate bg-black/65 px-1 py-0.5 text-[9px] text-white"
                  >
                    {{ art.provider_name }}
                  </span>
                  <span
                    v-if="(selectedCoverUrl || activeMetadata.cover_url) === art.url"
                    class="absolute top-1 right-1 flex size-4 items-center justify-center rounded-full bg-primary text-primary-foreground"
                  >
                    <LuCheck class="size-2.5" />
                  </span>
                </button>
              </div>
            </div>
          </template>

          <div v-else class="flex items-center justify-center py-12 text-xs text-muted-foreground">
            {{ t('scraper.noMatchHint') }}
          </div>
        </div>
      </div>

      <!-- Field Locks + Saved External IDs + Apply Switches -->
      <OptionalFields :label="t('settings.applyOptions')" class="max-h-[36dvh] shrink-0 overflow-y-auto text-xs" :summary="writeSidecar ? t('scraper.badgeSidecarOn') : undefined">
        <div class="flex flex-wrap items-center gap-1.5">
          <span class="text-[11px] font-medium text-muted-foreground">
            {{ t('scraper.lockedFieldsTitle') }}:
          </span>
          <button
            v-for="f in lockableFieldDefs"
            :key="f.key"
            type="button"
            :disabled="savingLocks"
            class="inline-flex min-h-9 items-center gap-1 rounded-full border px-2 text-xs transition-colors"
            :class="
              lockedFields.includes(f.key)
                ? 'border-amber-500/50 bg-amber-500/15 text-amber-700 dark:text-amber-300'
                : 'border-border bg-background/60 text-muted-foreground hover:text-foreground'
            "
            @click="toggleLockedField(f.key)"
          >
            <component :is="lockedFields.includes(f.key) ? LuLock : LuUnlock" class="size-3" />
            <span>{{ f.label }}</span>
          </button>
          <template v-if="Object.keys(savedExternalIds).length">
            <span class="text-xs wrap-anywhere text-muted-foreground">
              {{ t('scraper.externalIdsTitle') }}:
              <span
                v-for="(val, key) in savedExternalIds"
                :key="key"
                class="ml-1 rounded bg-background px-1.5 py-0.5 font-mono"
              >
                {{ key }}:{{ val }}
              </span>
            </span>
          </template>
        </div>

        <div class="flex flex-wrap items-center gap-x-5 gap-y-2 border-t border-border/60 pt-2">
          <label class="inline-flex cursor-pointer items-center gap-2 text-foreground">
            <Switch v-model="onlyFillMissing" :disabled="applying" />
            <span>{{ t('scraper.onlyFillMissingLabel') }}</span>
          </label>
          <label class="inline-flex cursor-pointer items-center gap-2 text-foreground">
            <Switch v-model="applyCover" :disabled="applying" />
            <span>{{ t('scraper.applyCoverLabel') }}</span>
          </label>
          <label class="inline-flex cursor-pointer items-center gap-2 text-foreground">
            <Switch v-model="writeSidecar" :disabled="applying" />
            <span>{{ t('scraper.writeSidecarLabel') }}</span>
          </label>
        </div>
      </OptionalFields>

      <DialogFooter class="flex-wrap gap-2">
        <Button
          v-if="isVideoShow && resolvedTmdbId"
          variant="outline"
          class="mr-auto"
          :loading="scrapingEpisodes"
          :disabled="applying"
          @click="handleScrapeShowEpisodes"
        >
          <LuLayers v-if="!scrapingEpisodes" class="size-4 shrink-0" />
          <span>{{ t('scraper.scrapeEpisodesBtn') }}</span>
        </Button>
        <Button
          variant="ghost"
          :disabled="applying || scrapingEpisodes"
          @click="emit('update:open', false)"
        >
          {{ t('common.cancel') }}
        </Button>
        <Button
          :loading="applying"
          :disabled="
            scrapingEpisodes || !activeMetadata || (!activeMetadata.title && !activeMetadata.cover_url)
          "
          @click="handleApply"
        >
          <LuCheck v-if="!applying" class="size-4 shrink-0" />
          <span>{{ applying ? t('scraper.applyingBtn') : t('scraper.applyBtn') }}</span>
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
