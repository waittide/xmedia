<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import {
  LuArrowUpDown,
  LuBookOpen,
  LuDownload,
  LuLibrary,
  LuPlay,
  LuRefreshCw,
} from 'vue-icons-plus/lu'
import { bookInteractionsApi } from '@/api/interactions'
import {
  MediaDetailTemplate,
  type MediaDetailSpec,
  type MediaDetailTag,
} from '@/components/domain'
import { CommentsPanel, type PluginCommentsLoader } from '@/components/interactions'
import {
  Button,
  Card,
  DropdownMenuItem,
  FormField,
  MdEmptyState,
  Skeleton,
} from '@/components/ui'
import { navigateBackOrFallback } from '@/composables/useBrowseSessionCache'
import OnlineDownloadModal, {
  type OnlineDownloadTarget,
} from '@/domains/book/components/OnlineDownloadModal.vue'
import {
  getOnlineBookReaderContext,
  setOnlineBookReaderContext,
  type ReaderContext,
} from '@/domains/book/components/online-reader/chapterMatch'
import { useBookI18n as useI18n } from '@/domains/book/i18n'
import {
  buildOnlineCoverUrl,
  onlineBookApi,
  type OnlineBookDetail,
  type OnlineChapterItem,
  type OnlineDownloadJobDto,
} from '@/domains/book/onlineApi'
import { useOnlineDownloadsStore } from '@/domains/book/onlineDownloads'
import { useCatalogStore } from '@/domains/book/store'
import {
  itemRoute,
  libraryRoute,
  parseItemRef,
  playRoute,
  useOnlineItemState,
  type OnlineItemMetadataInput,
  type TrackedItemRef,
} from '@/sources'
import { useSnackbarStore } from '@/stores/snackbar'

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
const route = useRoute()
const router = useRouter()
const snackbar = useSnackbarStore()
const catalogStore = useCatalogStore()
const onlineDownloadsStore = useOnlineDownloadsStore()

const loadingDetail = ref(true)
const loadingToc = ref(false)
const trackingBusy = ref(false)
const errorMessage = ref<string | null>(null)
const tocError = ref<string | null>(null)
const detail = ref<OnlineBookDetail | null>(null)
const chapters = ref<OnlineChapterItem[]>([])
const resolvedSourceId = ref('')
const resolvedSourceName = ref('')
const resolvedBookUrl = ref('')
const resolvedTocUrl = ref('')
const fallbackCtx = ref<ReaderContext | null>(null)

const orderAsc = ref(true)
const chapterQuery = ref('')
const downloadTarget = ref<OnlineDownloadTarget | null>(null)
const modalTrackedJobId = ref<string | null>(null)

let loadSeq = 0
let unmounted = false

function readQueryParam(key: string): string {
  const val = route.query[key]
  return typeof val === 'string' && val.trim() ? val.trim() : ''
}

function hydrateParams(): { sourceId: string; bookUrl: string; tocUrl: string } {
  const parsed = parseItemRef(route, 'book')
  const parsedOnline = parsed && parsed.scope !== 'local' ? parsed : null
  const parsedSourceId = parsedOnline?.sourceId || readQueryParam('source')
  const parsedBookUrl = parsedOnline?.ref || readQueryParam('ref')
  const parsedTocUrl = parsedOnline?.hints?.extra?.toc || readQueryParam('toc')
  const parsedTitle = parsedOnline?.hints?.title || readQueryParam('title')
  const parsedAuthor = parsedOnline?.hints?.author || readQueryParam('author')
  const parsedCover = parsedOnline?.hints?.cover || readQueryParam('cover')
  const qSourceName = readQueryParam('sourceName')

  const stored = getOnlineBookReaderContext()
  const matchesStored = Boolean(
    stored &&
      ((parsedSourceId &&
        parsedBookUrl &&
        stored.sourceId === parsedSourceId &&
        stored.bookUrl === parsedBookUrl) ||
        (!parsedSourceId && !parsedBookUrl && Boolean(stored.sourceId && stored.bookUrl))),
  )

  const sourceId = parsedSourceId || (matchesStored && stored ? stored.sourceId : '')
  const bookUrl = parsedBookUrl || (matchesStored && stored ? stored.bookUrl : '')
  const tocUrl = parsedTocUrl || (matchesStored && stored ? stored.tocUrl : '')

  fallbackCtx.value = {
    sourceId,
    sourceName: qSourceName || (matchesStored && stored ? stored.sourceName : ''),
    name: parsedTitle || (matchesStored && stored ? stored.name : ''),
    author: parsedAuthor || (matchesStored && stored ? stored.author : ''),
    bookUrl,
    tocUrl,
    coverUrl: parsedCover || (matchesStored && stored ? stored.coverUrl ?? null : null),
    coverAspect: matchesStored && stored ? stored.coverAspect ?? null : null,
    intro: matchesStored && stored ? stored.intro ?? null : null,
    currentChapterIndex: matchesStored && stored ? stored.currentChapterIndex : 0,
  }

  resolvedSourceId.value = sourceId
  resolvedSourceName.value = fallbackCtx.value.sourceName
  resolvedBookUrl.value = bookUrl
  resolvedTocUrl.value = tocUrl

  return { sourceId, bookUrl, tocUrl }
}

const displayTitle = computed(
  () => detail.value?.name || fallbackCtx.value?.name || resolvedBookUrl.value || t('catalog.title'),
)

const rawAuthor = computed(() => detail.value?.author || fallbackCtx.value?.author || '')
const displayAuthor = computed(() => rawAuthor.value || t('catalog.unknownAuthor'))
const displaySummary = computed(() => detail.value?.intro || fallbackCtx.value?.intro || null)
const effectiveSourceName = computed(
  () => resolvedSourceName.value || fallbackCtx.value?.sourceName || '',
)

const displayCoverUrl = computed(() => {
  const raw = detail.value?.cover_url ?? fallbackCtx.value?.coverUrl ?? null
  if (!raw) return null
  return buildOnlineCoverUrl(raw, resolvedSourceId.value || null) || raw
})

const displayCoverAspect = computed(
  () => detail.value?.cover_aspect || fallbackCtx.value?.coverAspect || 'poster',
)

const heroSubtitle = computed(() => {
  const parts: string[] = [displayAuthor.value]
  if (effectiveSourceName.value) parts.push(effectiveSourceName.value)
  if (detail.value?.word_count) parts.push(detail.value.word_count)
  return parts.join(' · ')
})

const kindTags = computed<MediaDetailTag[]>(() => {
  const raw = detail.value?.kind?.trim()
  if (!raw) return []
  return raw
    .split(/[,，/|、\s]+/)
    .map((s) => s.trim())
    .filter(Boolean)
    .slice(0, 8)
    .map((label) => ({ label }))
})

const detailSpecs = computed<MediaDetailSpec[]>(() => {
  const specs: MediaDetailSpec[] = []
  if (effectiveSourceName.value) {
    specs.push({ label: t('detail.sourceMode'), value: effectiveSourceName.value })
  }
  if (detail.value?.word_count) {
    specs.push({ label: t('detail.structure'), value: detail.value.word_count })
  }
  if (chapters.value.length > 0) {
    specs.push({
      label: t('detail.tocTab'),
      value: t('detail.chapters', { count: chapters.value.length }),
    })
  }
  if (detail.value?.last_chapter) {
    specs.push({ label: t('online.latestChapter'), value: detail.value.last_chapter })
  }
  return specs
})

const trackedRef = computed<TrackedItemRef | null>(() => {
  if (!resolvedSourceId.value || !resolvedBookUrl.value) return null
  return {
    scope: 'online',
    domain: 'book',
    sourceId: resolvedSourceId.value,
    ref: resolvedBookUrl.value,
    hints: {
      title: displayTitle.value || undefined,
      author: rawAuthor.value || undefined,
      cover: displayCoverUrl.value || undefined,
      extra: resolvedTocUrl.value ? { toc: resolvedTocUrl.value } : undefined,
    },
  }
})

const onlineMeta = computed<OnlineItemMetadataInput | null>(() => {
  if (!resolvedSourceId.value || !resolvedBookUrl.value) return null
  return {
    title: displayTitle.value,
    subtitle: rawAuthor.value || null,
    coverUrl: detail.value?.cover_url ?? fallbackCtx.value?.coverUrl ?? null,
    intro: displaySummary.value,
    extra: resolvedTocUrl.value ? { toc_url: resolvedTocUrl.value } : null,
  }
})

const onlineItemState = useOnlineItemState(trackedRef, onlineMeta)

const savedChapterIndex = computed<number | null>(() => {
  const idx = onlineItemState.record.value?.progress?.unitIndex
  return typeof idx === 'number' && Number.isFinite(idx) && idx >= 0 ? Math.floor(idx) : null
})

const readableChapters = computed(() =>
  chapters.value.filter((ch) => !ch.is_volume && Boolean(ch.url?.trim())),
)

const displayedChapters = computed(() => {
  const q = chapterQuery.value.trim().toLowerCase()
  const base = q
    ? chapters.value.filter((ch) => ch.title.toLowerCase().includes(q))
    : chapters.value
  return orderAsc.value ? base : [...base].reverse()
})

const modalTrackedJob = computed<OnlineDownloadJobDto | null>(() => {
  if (!modalTrackedJobId.value) return null
  return onlineDownloadsStore.jobs.find((j) => j.id === modalTrackedJobId.value) ?? null
})

const primaryActionLabel = computed(() =>
  savedChapterIndex.value !== null ? t('catalog.continueReading') : t('catalog.startReading'),
)

async function loadDetailAndToc(): Promise<void> {
  const { sourceId, bookUrl, tocUrl: initialTocUrl } = hydrateParams()
  const seq = ++loadSeq
  errorMessage.value = null
  tocError.value = null

  if (!sourceId || !bookUrl) {
    loadingDetail.value = false
    loadingToc.value = false
    errorMessage.value = t('detail.notFound')
    return
  }

  loadingDetail.value = true
  loadingToc.value = false
  detail.value = null
  chapters.value = []

  try {
    const infoRes = await onlineBookApi.fetchBookInfo(sourceId, bookUrl, {
      name: fallbackCtx.value?.name || '',
      author: fallbackCtx.value?.author || '',
      book_url: bookUrl,
      toc_url: initialTocUrl,
      cover_url: fallbackCtx.value?.coverUrl ?? null,
      intro: fallbackCtx.value?.intro ?? null,
    })
    if (unmounted || seq !== loadSeq) return

    detail.value = infoRes.detail
    if (infoRes.source_name) {
      resolvedSourceName.value = infoRes.source_name
    }
    const effectiveTocUrl = infoRes.detail.toc_url?.trim() || initialTocUrl || bookUrl
    resolvedTocUrl.value = effectiveTocUrl

    setOnlineBookReaderContext({
      sourceId,
      sourceName: resolvedSourceName.value,
      name: infoRes.detail.name || fallbackCtx.value?.name || '',
      author: infoRes.detail.author || fallbackCtx.value?.author || '',
      bookUrl: infoRes.detail.book_url || bookUrl,
      tocUrl: effectiveTocUrl,
      coverUrl: infoRes.detail.cover_url ?? fallbackCtx.value?.coverUrl ?? null,
      intro: infoRes.detail.intro ?? fallbackCtx.value?.intro ?? null,
      currentChapterIndex: savedChapterIndex.value ?? 0,
    })
    loadingDetail.value = false

    loadingToc.value = true
    try {
      const tocRes = await onlineBookApi.fetchToc(sourceId, effectiveTocUrl, {
        name: infoRes.detail.name || fallbackCtx.value?.name || '',
        author: infoRes.detail.author || fallbackCtx.value?.author || '',
        book_url: infoRes.detail.book_url || bookUrl,
        toc_url: effectiveTocUrl,
        cover_url: infoRes.detail.cover_url ?? fallbackCtx.value?.coverUrl ?? null,
        intro: infoRes.detail.intro ?? fallbackCtx.value?.intro ?? null,
      })
      if (unmounted || seq !== loadSeq) return
      chapters.value = tocRes.chapters ?? []
    } catch (err) {
      if (unmounted || seq !== loadSeq) return
      tocError.value = err instanceof Error ? err.message : String(err)
    } finally {
      if (!unmounted && seq === loadSeq) {
        loadingToc.value = false
      }
    }
  } catch (err) {
    if (unmounted || seq !== loadSeq) return
    loadingDetail.value = false
    errorMessage.value = err instanceof Error ? err.message : String(err)
  }
}

function openChapter(chapterIndex: number, chapterUrl?: string): void {
  if (!resolvedSourceId.value || !resolvedBookUrl.value) return
  const bookUrl = detail.value?.book_url || resolvedBookUrl.value
  const tocUrl = resolvedTocUrl.value || detail.value?.toc_url || bookUrl
  const ctx: ReaderContext = {
    sourceId: resolvedSourceId.value,
    sourceName: effectiveSourceName.value,
    name: displayTitle.value,
    author: rawAuthor.value,
    bookUrl,
    tocUrl,
    coverUrl: detail.value?.cover_url ?? fallbackCtx.value?.coverUrl ?? null,
    intro: displaySummary.value,
    currentChapterIndex: Math.max(0, chapterIndex),
  }
  setOnlineBookReaderContext(ctx)

  const refObj: TrackedItemRef = {
    scope: 'online',
    domain: 'book',
    sourceId: resolvedSourceId.value,
    ref: bookUrl,
    hints: {
      title: displayTitle.value,
      author: rawAuthor.value || undefined,
      cover: displayCoverUrl.value || undefined,
      extra: {
        ...(tocUrl ? { toc: tocUrl } : {}),
        ...(chapterUrl ? { chapterUrl } : {}),
      },
    },
  }

  void router.push(
    playRoute(refObj, {
      unitIndex: Math.max(0, chapterIndex),
      position: 0,
    }),
  )
}

function handlePrimaryRead(): void {
  if (savedChapterIndex.value !== null) {
    const ch = chapters.value[savedChapterIndex.value]
    openChapter(savedChapterIndex.value, ch?.url)
    return
  }
  const first = readableChapters.value[0] ?? chapters.value[0]
  openChapter(first ? first.index : 0, first?.url)
}

function handleBack(): void {
  navigateBackOrFallback(router, libraryRoute('book', { scope: 'online' }))
}

async function handleTrackToLibrary(): Promise<void> {
  if (trackingBusy.value || !resolvedSourceId.value || !resolvedBookUrl.value) return
  trackingBusy.value = true
  try {
    const bookUrl = detail.value?.book_url || resolvedBookUrl.value
    const tocUrl = resolvedTocUrl.value || detail.value?.toc_url || bookUrl
    const created = await onlineBookApi.trackOnlineBook({
      source_id: resolvedSourceId.value,
      name: displayTitle.value,
      author: rawAuthor.value,
      book_url: bookUrl,
      toc_url: tocUrl,
      cover_url: detail.value?.cover_url ?? fallbackCtx.value?.coverUrl ?? null,
      intro: displaySummary.value,
      kind: detail.value?.kind ?? null,
      last_chapter: detail.value?.last_chapter ?? chapters.value[chapters.value.length - 1]?.title ?? null,
    })
    void catalogStore.refreshSidebarData()
    snackbar.show({ message: t('online.trackedSuccess', { title: created.metadata.title }) })
    await router.push(itemRoute({ scope: 'local', domain: 'book', id: created.id }))
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    trackingBusy.value = false
  }
}

function handleOpenDownload(): void {
  if (!resolvedSourceId.value || !resolvedBookUrl.value) return
  const bookUrl = detail.value?.book_url || resolvedBookUrl.value
  const tocUrl = resolvedTocUrl.value || detail.value?.toc_url || bookUrl
  modalTrackedJobId.value = null
  downloadTarget.value = {
    sourceId: resolvedSourceId.value,
    sourceName: effectiveSourceName.value,
    bookName: displayTitle.value,
    author: rawAuthor.value,
    bookUrl,
    tocUrl,
    coverUrl: detail.value?.cover_url ?? fallbackCtx.value?.coverUrl ?? null,
    intro: displaySummary.value,
    totalChapters: chapters.value.length || undefined,
  }
}

function handleJobUpdated(job: OnlineDownloadJobDto): void {
  modalTrackedJobId.value = job.id
  onlineDownloadsStore.trackJob(job)
}

const bookInteractionKey = computed(() => {
  const url = detail.value?.book_url || resolvedBookUrl.value
  if (!resolvedSourceId.value || !url) return ''
  return `${resolvedSourceId.value}::${url}`
})

const bookPluginCommentsLoader = computed<PluginCommentsLoader | null>(() => {
  const srcId = resolvedSourceId.value
  const url = detail.value?.book_url || resolvedBookUrl.value
  if (!srcId || !url) return null
  return ({ page, sort, signal }) =>
    bookInteractionsApi.fetchOnlineComments(
      {
        source_id: srcId,
        detail_url: url,
        page,
        sort,
      },
      { signal },
    )
})

function closeDownloadModal(): void {
  downloadTarget.value = null
  modalTrackedJobId.value = null
}

onMounted(() => {
  unmounted = false
  void loadDetailAndToc()
})

onBeforeUnmount(() => {
  unmounted = true
  loadSeq += 1
})

watch(
  () => [route.query.source, route.query.ref],
  () => {
    void loadDetailAndToc()
  },
)
</script>

<template><div class="px-4 py-6 sm:px-6 md:px-8">
    <MediaDetailTemplate
      :title="displayTitle"
      :subtitle="heroSubtitle"
      :cover="displayCoverUrl"
      :aspect="displayCoverAspect"
      cover-style="book"
      :fallback-icon="LuBookOpen"
      :show-back="true"
      :back-label="t('detail.back')"
      :primary-action-label="primaryActionLabel"
      :primary-action-icon="LuPlay"
      :primary-action-disabled="loadingDetail && !detail"
      :secondary-action-label="detail ? t('online.saveToLibrary') : ''"
      :secondary-action-icon="LuLibrary"
      :secondary-action-disabled="trackingBusy"
      :description="displaySummary"
      :tags="kindTags"
      :specs="detailSpecs"
      :specs-title="t('detail.specifications')"
      :loading="loadingDetail && !detail"
      :error="errorMessage"
      @back="handleBack"
      @primary-action="handlePrimaryRead"
      @secondary-action="handleTrackToLibrary"
      @retry="loadDetailAndToc"
    >
      <template v-if="resolvedSourceId && resolvedBookUrl" #overflow-menu="{ close }">
        <DropdownMenuItem v-if="detail" @select="
            close();
            handleOpenDownload()
          "><component :is="LuDownload" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('online.startDownloadBtn') }}</span></DropdownMenuItem><DropdownMenuItem @select="
            close();
            loadDetailAndToc()
          "><component :is="LuRefreshCw" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ globalT('common.refresh') }}</span></DropdownMenuItem>
      </template><!-- Chapters / TOC Section --><section class="space-y-4">
        <div class="flex flex-wrap items-center justify-between gap-3">
          <div class="flex items-center gap-2.5">
            <h2 class="text-lg font-semibold text-foreground">
              {{ t('detail.tocTab') }}
            </h2><span
              v-if="chapters.length > 0"
              class="text-xs font-medium rounded-full bg-muted px-2.5 py-0.5 tabular-nums text-muted-foreground"
            >
              {{ t('detail.chapters', { count: chapters.length }) }}
            </span>
          </div><div v-if="chapters.length > 0" class="flex flex-wrap items-center gap-2.5">
            <div v-if="chapters.length > 10" class="w-48">
              <FormField size="sm" v-model="chapterQuery" type="search" clearable :placeholder="globalT('common.search')" />
            </div><Button variant="outline" @click="orderAsc = !orderAsc"><component :is="LuArrowUpDown" class="size-4 shrink-0" aria-hidden="true" />{{ orderAsc ? t('online.orderAsc') : t('online.orderDesc') }}</Button>
          </div>
        </div><div v-if="loadingToc" class="space-y-2">
          <Skeleton v-for="idx in 8" :key="idx" class="h-4 w-full h-11 w-full rounded-md" />
        </div><MdEmptyState
          v-else-if="tocError"
          compact
          :icon="LuBookOpen"
          :title="tocError"
        >
          <template #action>
            <Button variant="secondary" @click="loadDetailAndToc">{{ t('reader.retry') }}</Button>
          </template>
        </MdEmptyState><MdEmptyState
          v-else-if="chapters.length === 0"
          compact
          :icon="LuBookOpen"
          :title="t('reader.onlineEmptyToc')"
        /><MdEmptyState
          v-else-if="displayedChapters.length === 0"
          compact
          :icon="LuBookOpen"
          :title="globalT('common.noResults')"
        /><Card v-else class="p-0 overflow-hidden"><div class="divide-y divide-border/50">
            <button
              v-for="ch in displayedChapters"
              :key="`${ch.index}-${ch.url}`"
              type="button"
              :disabled="ch.is_volume || !ch.url"
              class="flex w-full items-center gap-3 px-4 py-3 text-left transition-colors duration-150 hover:bg-muted disabled:cursor-default disabled:bg-card disabled:opacity-70"
              :class="{ 'bg-primary/8': savedChapterIndex === ch.index }"
              @click="openChapter(ch.index, ch.url)"
            >
              <span
                class="text-[11px] font-medium shrink-0 rounded-sm bg-muted px-1.5 py-0.5 tabular-nums text-muted-foreground"
              >
                {{ ch.is_volume ? t('online.volumeBadge') : `#${ch.index + 1}` }}
              </span><span
                class="text-sm min-w-0 flex-1 truncate"
                :class="ch.is_volume ? 'font-semibold text-muted-foreground' : savedChapterIndex === ch.index ? 'font-medium text-primary' : 'text-foreground'"
              >
                {{ ch.title }}
              </span><span
                v-if="ch.update_time"
                class="text-[11px] font-medium shrink-0 text-muted-foreground"
              >
                {{ ch.update_time }}
              </span>
            </button>
          </div></Card>
      </section><section v-if="bookInteractionKey" class="mt-8 border-t border-border/60 pt-6">
        <CommentsPanel
          media-kind="book"
          target-scope="online"
          :target-key="bookInteractionKey"
          :plugin-loader="bookPluginCommentsLoader"
          :plugin-source-name="effectiveSourceName"
        />
      </section>
    </MediaDetailTemplate><OnlineDownloadModal
      :open="downloadTarget !== null"
      :target="downloadTarget"
      :external-job="modalTrackedJob"
      @close="closeDownloadModal"
      @job-updated="handleJobUpdated"
    />
  </div></template>
