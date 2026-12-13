<script setup lang="ts">
import OptionalFields from '@/components/ui/OptionalFields.vue'
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import {
  LuArrowDown,
  LuArrowUp,
  LuCheck,
  LuChevronLeft,
  LuChevronRight,
  LuDatabase,
  LuImage,
  LuLock,
  LuPlay,
  LuSave,
  LuSlidersHorizontal,
  LuSparkles,
  LuTrash2,
  LuX,
} from 'vue-icons-plus/lu'
import { api, withAuthToken } from '@/api/client'
import {
  resolveScraperPreviewImageUrl,
  scraperApi,
  type ProviderStatusDto,
  type PublicScraperSettingsDto,
  type ScrapeAuditItemDto,
  type ScrapeAuditResponseDto,
  type ScrapeCacheStatsDto,
  type ScrapeEntityKind,
  type ScrapeJobDto,
  type ScrapeQueryDto,
  type ScrapeReviewItemDto,
  type ScraperPrioritiesDto,
} from '@/api/scraper'
import MediaScrapeModal from '@/components/scraper/MediaScrapeModal.vue'
import SettingsScraperPluginsPanel from '@/components/settings/SettingsScraperPluginsPanel.vue'
import {
  Badge,
  Button,
  Card,
  FormField,
  Input,
  EmptyState,
  MediaCoverImage,
  Progress,
  RefreshButton,
  SimpleSelect,
  Switch,
  TabBar,
  type TabItem,
} from '@/components/ui'
import { useAuthStore } from '@/stores/auth'
import { useEventsStore } from '@/stores/events'
import { useSnackbarStore } from '@/stores/snackbar'
import type { CoreLibraryDto, MediaKind } from '@/types/api'
import { formatBytes } from '@/utils/format'
import { resolveLocalizedName } from '@/utils/localizedName'

const { t, locale } = useI18n()
const route = useRoute()
const router = useRouter()
const authStore = useAuthStore()
const eventsStore = useEventsStore()
const snackbar = useSnackbarStore()

type ScraperTab = 'audit' | 'review' | 'settings' | 'plugins'
function resolveTabFromQuery(raw: unknown): ScraperTab {
  const val = typeof raw === 'string' ? raw.trim() : ''
  if (val === 'settings' || val === 'review' || val === 'audit' || val === 'plugins') return val
  return 'audit'
}
const activeTab = ref<ScraperTab>(resolveTabFromQuery(route.query.tab))
const pluginsPanelRef = ref<InstanceType<typeof SettingsScraperPluginsPanel> | null>(null)

// Audit state + pagination + debounced search
const filterDomain = ref<'all' | MediaKind>('all')
const filterLibraryId = ref<string>('')
const filterStatus = ref<'incomplete' | 'missing_cover' | 'missing_summary' | 'complete' | 'all'>(
  'incomplete',
)
const searchText = ref('')
const currentPage = ref(1)
const pageSize = 50
const loadingAudit = ref(false)
const auditData = ref<ScrapeAuditResponseDto | null>(null)
const libraries = ref<CoreLibraryDto[]>([])
const jobs = ref<ScrapeJobDto[]>([])
const startingBatch = ref(false)
const cancellingBatch = ref(false)

let auditAbort: AbortController | null = null
let searchDebounceTimer: ReturnType<typeof setTimeout> | null = null

// Review queue state
const loadingReview = ref(false)
const reviewItems = ref<ScrapeReviewItemDto[]>([])
const busyReviewId = ref<string | null>(null)

// Settings & providers state
const loadingSettings = ref(false)
const savingSettings = ref(false)
const clearingCache = ref(false)
const settingsDto = ref<PublicScraperSettingsDto | null>(null)
const providers = ref<ProviderStatusDto[]>([])
const cacheStats = ref<ScrapeCacheStatsDto | null>(null)
const providerFilterDomain = ref<'all' | MediaKind>('all')
const reordering = ref(false)
const savingOrder = ref(false)
watch([providerFilterDomain, activeTab], () => { reordering.value = false })

const formHttpProxy = ref('')
const formLocale = ref('zh-CN')
const formAdult = ref(false)

// In-place Scrape Modal state
const modalOpen = ref(false)
const modalTarget = ref<{
  entityKind: ScrapeEntityKind
  entityId: string
  title: string
  query: ScrapeQueryDto | null
  writeSidecar: boolean
} | null>(null)

const tabItems = computed<TabItem<ScraperTab>[]>(() => [
  { value: 'audit', label: t('scraper.tabAudit') },
  {
    value: 'review',
    label: t('scraper.tabReview'),
    badge: reviewItems.value.length > 0 ? reviewItems.value.length : undefined,
  },
  { value: 'settings', label: t('scraper.tabSettings') },
  { value: 'plugins', label: t('scraper.tabPlugins') },
])

const domainOptions = computed(() => [
  { value: 'all', label: t('scraper.filterAllDomains') },
  ...authStore.enabledModules.map((k) => ({
    value: k,
    label: t(`app.domains.${k}`),
  })),
])

const libraryOptions = computed(() => {
  const list = libraries.value.filter(
    (l) => filterDomain.value === 'all' || l.media_kind === filterDomain.value,
  )
  return [
    { value: '', label: t('scraper.filterAllLibraries') },
    ...list.map((l) => ({
      value: l.id,
      label: resolveLocalizedName(l.name, l.localized_names, String(locale.value)),
    })),
  ]
})

const statusOptions = computed(() => [
  { value: 'incomplete', label: t('scraper.filterIncomplete') },
  { value: 'missing_cover', label: t('scraper.filterMissingCover') },
  { value: 'missing_summary', label: t('scraper.filterMissingSummary') },
  { value: 'all', label: t('scraper.filterAll') },
  { value: 'complete', label: t('scraper.filterComplete') },
])

const localeOptions = [
  { value: 'zh-CN', label: '简体中文 (zh-CN)' },
  { value: 'zh-TW', label: '繁體中文 (zh-TW)' },
  { value: 'en-US', label: 'English (en-US)' },
  { value: 'ja-JP', label: '日本語 (ja-JP)' },
]

const totalPages = computed(() => {
  const total = auditData.value?.total ?? 0
  return Math.max(1, Math.ceil(total / pageSize))
})

const activeRunningJob = computed(() => {
  const sse = eventsStore.latestScrapeJob
  if (sse && sse.status === 'running') return sse
  const running = jobs.value.find((j) => j.status === 'running')
  if (running) {
    return {
      job_id: running.id,
      status: running.status,
      completed: running.completed,
      total: running.total,
      applied: running.applied,
      review_queued: running.review_queued,
      failed: running.failed,
    }
  }
  return null
})

const filteredProviders = computed(() => {
  if (providerFilterDomain.value === 'all') return providers.value
  const dom = providerFilterDomain.value
  const list = providers.value.filter((p) =>
    p.supported_targets.some((tgt) => {
      if (dom === 'book') return tgt === 'book'
      if (dom === 'comic') return tgt === 'comic'
      if (dom === 'music') {
        return tgt === 'music_track' || tgt === 'music_album' || tgt === 'lyrics'
      }
      return tgt === 'movie' || tgt === 'tv_show'
    }),
  )
  const order = settingsDto.value?.scraper_priorities?.[dom] ?? []
  if (order.length === 0) return list
  return [...list].sort((a, b) => {
    const ia = order.indexOf(a.id)
    const ib = order.indexOf(b.id)
    return (ia === -1 ? 999 : ia) - (ib === -1 ? 999 : ib)
  })
})

function coverSrc(raw: string | null): string {
  if (!raw) return ''
  return raw.startsWith('/api/') ? withAuthToken(raw) : resolveScraperPreviewImageUrl(raw)
}

async function loadAudit(): Promise<void> {
  if (!authStore.isAdmin) return
  auditAbort?.abort()
  auditAbort = new AbortController()
  const signal = auditAbort.signal
  loadingAudit.value = true
  try {
    const [res, libs, jobList] = await Promise.all([
      scraperApi.audit(
        {
          media_kind: filterDomain.value,
          library_id: filterLibraryId.value || undefined,
          filter: filterStatus.value,
          search: searchText.value,
          page: currentPage.value,
          page_size: pageSize,
        },
        { signal },
      ),
      api.listLibraries(),
      scraperApi.listJobs(),
    ])
    if (signal.aborted) return
    auditData.value = res
    libraries.value = libs
    jobs.value = jobList
  } catch (err) {
    if (err instanceof DOMException && err.name === 'AbortError') return
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    if (!signal.aborted) loadingAudit.value = false
  }
}

async function loadReviewQueue(): Promise<void> {
  if (!authStore.isAdmin) return
  loadingReview.value = true
  try {
    reviewItems.value = await scraperApi.listReviewQueue()
  } catch {
    // non-fatal
  } finally {
    loadingReview.value = false
  }
}

async function loadSettingsAndProviders(preserveDraft = false): Promise<void> {
  if (!authStore.isAdmin) return
  loadingSettings.value = true
  try {
    const [s, provs, c] = await Promise.all([
      scraperApi.getSettings(),
      scraperApi.listProviders(),
      scraperApi.getCacheStats(),
    ])
    settingsDto.value = s
    providers.value = provs
    cacheStats.value = c
    if (!preserveDraft) {
      formHttpProxy.value = s.http_proxy ?? ''
      formLocale.value = s.default_scrape_locale || 'zh-CN'
    }
    formAdult.value = s.enable_adult_scrapers
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    loadingSettings.value = false
  }
}

async function refreshAll(): Promise<void> {
  await Promise.all([loadAudit(), loadReviewQueue()])
  if (activeTab.value === 'settings') {
    await loadSettingsAndProviders()
  } else if (activeTab.value === 'plugins') {
    await pluginsPanelRef.value?.refresh()
  }
}

async function handlePluginsChanged(): Promise<void> {
  await loadSettingsAndProviders()
}

function openScrapeModalForAudit(item: ScrapeAuditItemDto): void {
  modalTarget.value = {
    entityKind: item.entity_kind,
    entityId: item.entity_id,
    title: item.title,
    query: item.suggested_query,
    writeSidecar: item.write_sidecar_default,
  }
  modalOpen.value = true
}

function openScrapeModalForReview(item: ScrapeReviewItemDto): void {
  modalTarget.value = {
    entityKind: item.entity_kind,
    entityId: item.entity_id,
    title: item.current_title,
    query: item.query,
    writeSidecar: item.write_sidecar_default,
  }
  modalOpen.value = true
}

async function handleStartBatch(): Promise<void> {
  if (startingBatch.value) return
  startingBatch.value = true
  try {
    const job = await scraperApi.startBatch({
      media_kind: filterDomain.value,
      library_id: filterLibraryId.value || undefined,
      only_fill_missing: true,
      apply_cover: true,
      limit: 100,
    })
    if (job.total === 0) {
      snackbar.show(t('scraper.batchEmptyToast'))
    } else {
      snackbar.show(t('scraper.batchStartedToast', { total: job.total }))
    }
    await loadAudit()
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    startingBatch.value = false
  }
}

async function handleCancelBatch(): Promise<void> {
  const job = activeRunningJob.value
  if (!job || cancellingBatch.value) return
  cancellingBatch.value = true
  try {
    await scraperApi.cancelJob(job.job_id)
    snackbar.show(t('scraper.batchCancelledToast'))
  } finally {
    cancellingBatch.value = false
  }
}

async function handleApproveReview(item: ScrapeReviewItemDto): Promise<void> {
  if (busyReviewId.value) return
  busyReviewId.value = item.id
  try {
    const report = await scraperApi.approveReview(item.id, {
      only_fill_missing: true,
      apply_cover: true,
      write_sidecar: item.write_sidecar_default,
    })
    eventsStore.bumpDomain(report.media_kind)
    snackbar.show(
      report.sidecar_written
        ? t('scraper.appliedWithSidecarToast', { title: report.title })
        : t('scraper.appliedToast', { title: report.title }),
    )
    await Promise.all([loadReviewQueue(), loadAudit()])
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    busyReviewId.value = null
  }
}

async function handleDismissReview(item: ScrapeReviewItemDto): Promise<void> {
  if (busyReviewId.value) return
  busyReviewId.value = item.id
  try {
    await scraperApi.dismissReview(item.id)
    await Promise.all([loadReviewQueue(), loadAudit()])
  } finally {
    busyReviewId.value = null
  }
}

async function handleSaveSettings(): Promise<void> {
  if (savingSettings.value) return
  savingSettings.value = true
  try {
    await scraperApi.updateSettings({
      http_proxy: formHttpProxy.value,
      default_scrape_locale: formLocale.value,
      enable_adult_scrapers: formAdult.value,
    })
    snackbar.show(t('scraper.settingsSavedToast'))
    await loadSettingsAndProviders()
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    savingSettings.value = false
  }
}

async function toggleAdultScrapers(next: boolean): Promise<void> {
  formAdult.value = next
  try {
    await scraperApi.updateSettings({ enable_adult_scrapers: next })
    await loadSettingsAndProviders(true)
  } catch (err) {
    formAdult.value = !next
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}

function openProviderSettings(prov: ProviderStatusDto): void {
  void router.push({
    name: 'settings-scraper-provider',
    params: { providerId: prov.id },
  })
}

async function toggleProviderEnabled(prov: ProviderStatusDto, next: boolean): Promise<void> {
  const existing = settingsDto.value?.provider_configs?.[prov.id] ?? {}
  try {
    await scraperApi.updateSettings({
      provider_configs: {
        [prov.id]: {
          ...existing,
          enabled: next,
        },
      },
    })
    await loadSettingsAndProviders(true)
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}

async function moveProviderPriority(provId: string, delta: -1 | 1): Promise<void> {
  if (providerFilterDomain.value === 'all' || !settingsDto.value || savingOrder.value) return
  const dom = providerFilterDomain.value
  const currentIds = filteredProviders.value.map((p) => p.id)
  const idx = currentIds.indexOf(provId)
  const target = idx + delta
  if (idx < 0 || target < 0 || target >= currentIds.length) return
  const swapped = [...currentIds]
  ;[swapped[idx], swapped[target]] = [swapped[target]!, swapped[idx]!]
  const nextPriorities: ScraperPrioritiesDto = {
    ...settingsDto.value.scraper_priorities,
    [dom]: swapped,
  }
  savingOrder.value = true
  try {
    settingsDto.value = await scraperApi.updateSettings({
      scraper_priorities: nextPriorities,
    })
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    savingOrder.value = false
  }
}

async function handleClearCache(): Promise<void> {
  if (clearingCache.value) return
  clearingCache.value = true
  try {
    const res = await scraperApi.clearCache()
    snackbar.show(t('scraper.cacheClearedToast', { count: res.cleared }))
    cacheStats.value = await scraperApi.getCacheStats()
  } finally {
    clearingCache.value = false
  }
}

function goPage(next: number): void {
  const clamped = Math.max(1, Math.min(totalPages.value, next))
  if (clamped === currentPage.value) return
  currentPage.value = clamped
  void loadAudit()
}

watch([filterDomain, filterLibraryId, filterStatus], () => {
  currentPage.value = 1
  void loadAudit()
})

watch(searchText, () => {
  if (searchDebounceTimer) clearTimeout(searchDebounceTimer)
  searchDebounceTimer = setTimeout(() => {
    currentPage.value = 1
    void loadAudit()
  }, 300)
})

watch(
  () => route.query.tab,
  (next) => {
    const resolved = resolveTabFromQuery(next)
    if (resolved !== activeTab.value) {
      activeTab.value = resolved
    }
  },
)

watch(activeTab, (tab) => {
  const currentQueryTab = typeof route.query.tab === 'string' ? route.query.tab.trim() : ''
  if (currentQueryTab !== tab) {
    void router.replace({ query: { ...route.query, tab } })
  }
  if (tab === 'settings' && !settingsDto.value) {
    void loadSettingsAndProviders()
  } else if (tab === 'review') {
    void loadReviewQueue()
  }
})

// Track both job_id AND status so consecutive completed/cancelled batch jobs always refresh
watch(
  () => [eventsStore.latestScrapeJob?.job_id, eventsStore.latestScrapeJob?.status] as const,
  ([, st]) => {
    if (st === 'completed' || st === 'cancelled') {
      void Promise.all([loadAudit(), loadReviewQueue()])
    }
  },
)

onMounted(() => {
  if (authStore.isAdmin) {
    void Promise.all([loadAudit(), loadReviewQueue()])
    if (activeTab.value === 'settings') {
      void loadSettingsAndProviders()
    }
  }
})

onBeforeUnmount(() => {
  auditAbort?.abort()
  if (searchDebounceTimer) clearTimeout(searchDebounceTimer)
})
</script>

<template>
  <Card v-if="!authStore.isAdmin" class="p-6 py-14 text-center">
    <div
      class="mx-auto mb-3 flex h-12 w-12 items-center justify-center rounded-lg bg-muted text-muted-foreground"
    >
      <LuLock class="h-5 w-5" />
    </div>
    <p class="text-base font-semibold text-foreground">{{ t('settings.librariesAdminOnly') }}</p>
  </Card>

  <div v-else class="@container/scraper flex min-w-0 flex-col gap-4 wrap-anywhere">
    <div class="flex min-w-0 items-center justify-between gap-2">
      <TabBar v-model="activeTab" class="min-w-0" :tabs="tabItems" />
      <RefreshButton :action="refreshAll" />
    </div>

    <!-- Live Batch Scrape Progress Banner -->
    <Card v-if="activeRunningJob" class="border-primary/40 bg-primary/5 p-3.5">
      <div class="flex flex-wrap items-center justify-between gap-2 text-xs font-medium text-foreground">
        <span class="flex items-center gap-1.5">
          <LuSparkles class="size-4 text-primary animate-pulse" />
          {{
            t('scraper.batchRunning', {
              completed: activeRunningJob.completed,
              total: activeRunningJob.total,
            })
          }}
        </span>
        <div class="flex items-center gap-3">
          <span class="text-muted-foreground tabular-nums">
            {{
              t('scraper.batchProgressSummary', {
                applied: activeRunningJob.applied,
                review: activeRunningJob.review_queued,
                failed: activeRunningJob.failed,
              })
            }}
          </span>
          <Button
            size="xs"
            variant="outline"
            :loading="cancellingBatch"
            @click="handleCancelBatch"
          >
            {{ t('scraper.cancelBatchBtn') }}
          </Button>
        </div>
      </div>
      <Progress
        class="mt-2 h-1.5"
        :model-value="
          activeRunningJob.total > 0
            ? Math.round((activeRunningJob.completed / activeRunningJob.total) * 100)
            : 0
        "
      />
    </Card>

    <!-- Tab 1: Audit & Batch Scrape -->
    <template v-if="activeTab === 'audit'">
      <div v-if="auditData" class="grid grid-cols-3 gap-2 rounded-xl border bg-card p-3 text-center">
        <div v-for="stat in [
          { label: t('scraper.statTotal'), value: auditData.counts.total },
          { label: t('scraper.statIncomplete'), value: auditData.counts.incomplete },
          { label: t('scraper.statMissingCover'), value: auditData.counts.missing_cover },
        ]" :key="stat.label">
          <div class="text-lg font-semibold tabular-nums">{{ stat.value }}</div>
          <div class="text-xs text-muted-foreground">{{ stat.label }}</div>
        </div>
        <div class="col-span-full flex flex-wrap justify-center gap-x-4 border-t pt-2 text-xs text-muted-foreground">
          <span>{{ t('scraper.statComplete') }} · {{ auditData.counts.complete }}</span>
          <button type="button" class="cursor-pointer font-medium text-primary hover:underline" @click="activeTab = 'review'">
            {{ t('scraper.statReview') }} · {{ reviewItems.length }}
          </button>
        </div>
      </div>
      <div class="grid min-w-0 gap-2 @min-[34rem]/scraper:grid-cols-[1fr_auto]">
        <Input v-model="searchText" :placeholder="t('scraper.searchPlaceholder')" :aria-label="t('scraper.searchPlaceholder')" @keydown.enter="loadAudit" />
        <OptionalFields
          class="@min-[34rem]/scraper:col-span-full @min-[34rem]/scraper:row-start-2"
          :label="t('common.filters')"
          :summary="[filterDomain !== 'all' && domainOptions.find(o => o.value === filterDomain)?.label,
            filterLibraryId && libraryOptions.find(o => o.value === filterLibraryId)?.label,
            statusOptions.find(o => o.value === filterStatus)?.label].filter(Boolean).join(' · ')"
        >
          <div class="grid gap-2 @min-[34rem]/scraper:grid-cols-3">
            <div class="min-w-0">
              <SimpleSelect
                :aria-label="t('scraper.filterAllDomains')"
                :model-value="filterDomain"
                :options="domainOptions"
                @update:model-value="
                  filterDomain = $event as 'all' | MediaKind;
                  filterLibraryId = ''
                "
              />
            </div>
            <div class="min-w-0">
              <SimpleSelect
                :aria-label="t('scraper.filterAllLibraries')"
                :model-value="filterLibraryId"
                :options="libraryOptions"
                @update:model-value="filterLibraryId = String($event)"
              />
            </div>
            <div class="min-w-0">
              <SimpleSelect
                :aria-label="t('common.filter')"
                :model-value="filterStatus"
                :options="statusOptions"
                @update:model-value="filterStatus = $event as typeof filterStatus"
              />
            </div>
          </div>
        </OptionalFields>
        <Button :loading="startingBatch" :disabled="Boolean(activeRunningJob)" @click="handleStartBatch">
          <LuPlay v-if="!startingBatch" class="size-3.5" />{{ t('scraper.batchScrapeBtn') }}
        </Button>
      </div>

      <!-- Audit Entity List -->
      <Card class="overflow-hidden p-0">
        <EmptyState
          v-if="!loadingAudit && (auditData?.items.length ?? 0) === 0"
          compact
          :icon="LuSparkles"
          :title="t('scraper.emptyAuditTitle')"
          :description="t('scraper.emptyAuditDesc')"
        />
        <ul v-else class="divide-y divide-border">
          <li
            v-for="item in auditData?.items ?? []"
            :key="`${item.entity_kind}:${item.entity_id}`"
            class="flex items-center gap-3 px-4 py-3 hover:bg-muted/30 transition-colors"
          >
            <MediaCoverImage
              :src="coverSrc(item.cover_url)"
              :alt="item.title"
              aspect-class="aspect-[3/4]"
              rounded="rounded"
              class="w-9 shrink-0"
              :fallback-icon="LuImage"
            />

            <div class="min-w-0 flex-1">
              <div class="flex flex-wrap items-center gap-1.5">
                <span class="truncate text-sm font-medium text-foreground">{{ item.title }}</span>
                <span v-if="item.year" class="text-xs text-muted-foreground">({{ item.year }})</span>
                <Badge variant="outline" class="max-w-full text-[10px] whitespace-normal">
                  {{ t(`app.domains.${item.media_kind}`) }} · {{ item.library_name }}
                </Badge>
              </div>
              <div class="mt-1 flex flex-wrap items-center gap-1.5 text-[11px]">
                <span
                  class="rounded px-1.5 py-0.5"
                  :class="
                    item.completeness.has_cover
                      ? 'bg-emerald-500/15 text-emerald-700 dark:text-emerald-300'
                      : 'bg-destructive/15 text-destructive'
                  "
                >
                  {{ t('scraper.fieldCover') }}
                </span>
                <span
                  v-if="item.media_kind !== 'music'"
                  class="rounded px-1.5 py-0.5"
                  :class="
                    item.completeness.has_summary
                      ? 'bg-emerald-500/15 text-emerald-700 dark:text-emerald-300'
                      : 'bg-destructive/15 text-destructive'
                  "
                >
                  {{ t('scraper.fieldSummary') }}
                </span>
                <span
                  v-if="item.media_kind !== 'video'"
                  class="rounded px-1.5 py-0.5"
                  :class="
                    item.completeness.has_creator
                      ? 'bg-emerald-500/15 text-emerald-700 dark:text-emerald-300'
                      : 'bg-amber-500/15 text-amber-700 dark:text-amber-300'
                  "
                >
                  {{ t('scraper.fieldCreator') }}
                </span>
                <span
                  class="rounded px-1.5 py-0.5"
                  :class="
                    item.completeness.has_year
                      ? 'bg-emerald-500/15 text-emerald-700 dark:text-emerald-300'
                      : 'bg-muted text-muted-foreground'
                  "
                >
                  {{ t('scraper.fieldYear') }}
                </span>
                <span
                  class="rounded px-1.5 py-0.5"
                  :class="
                    item.completeness.has_tags
                      ? 'bg-emerald-500/15 text-emerald-700 dark:text-emerald-300'
                      : 'bg-muted text-muted-foreground'
                  "
                >
                  {{ t('scraper.fieldTags') }}
                </span>
              </div>
            </div>

            <Button
              size="sm"
              variant="outline"
              class="size-9 p-0 @min-[25rem]/scraper:w-auto @min-[25rem]/scraper:px-3"
              :aria-label="t('scraper.scrapeOneBtn')"
              @click="openScrapeModalForAudit(item)"
            >
              <LuSparkles class="size-3.5 shrink-0" />
              <span class="hidden @min-[25rem]/scraper:inline">{{ t('scraper.scrapeOneBtn') }}</span>
            </Button>
          </li>
        </ul>

        <!-- Pagination Footer -->
        <div
          v-if="auditData && auditData.total > pageSize"
          class="flex flex-wrap items-center justify-between gap-2 border-t border-border px-4 py-2.5 text-xs text-muted-foreground"
        >
          <span class="tabular-nums">
            {{
              t('scraper.paginationInfo', {
                page: currentPage,
                totalPages,
                total: auditData.total,
              })
            }}
          </span>
          <div class="flex items-center gap-1.5">
            <Button
              size="xs"
              variant="outline"
              :disabled="currentPage <= 1 || loadingAudit"
              @click="goPage(currentPage - 1)"
            >
              <LuChevronLeft class="size-3.5" />
              <span>{{ t('scraper.prevPageBtn') }}</span>
            </Button>
            <Button
              size="xs"
              variant="outline"
              :disabled="currentPage >= totalPages || loadingAudit"
              @click="goPage(currentPage + 1)"
            >
              <span>{{ t('scraper.nextPageBtn') }}</span>
              <LuChevronRight class="size-3.5" />
            </Button>
          </div>
        </div>
      </Card>
    </template>

    <!-- Tab 2: Pending Review Queue -->
    <template v-else-if="activeTab === 'review'">
      <Card class="overflow-hidden p-0">
        <EmptyState
          v-if="!loadingReview && reviewItems.length === 0"
          compact
          :icon="LuCheck"
          :title="t('scraper.emptyReviewTitle')"
          :description="t('scraper.emptyReviewDesc')"
        />
        <ul v-else class="divide-y divide-border">
          <li
            v-for="item in reviewItems"
            :key="item.id"
            class="flex flex-col gap-3 px-4 py-3.5 @min-[36rem]/scraper:flex-row @min-[36rem]/scraper:items-center"
          >
            <img
              v-if="item.proposed.cover_url"
              :src="resolveScraperPreviewImageUrl(item.proposed.cover_url)"
              :alt="item.proposed.title || item.current_title"
              class="h-16 w-12 shrink-0 rounded object-cover bg-muted"
              loading="lazy"
            />
            <div class="min-w-0 flex-1 space-y-1">
              <div class="flex flex-wrap items-center gap-2">
                <span class="text-xs text-muted-foreground line-through">
                  {{ item.current_title }}
                </span>
                <span class="text-xs text-muted-foreground">→</span>
                <span class="text-sm font-semibold text-foreground">
                  {{ item.proposed.title || item.current_title }}
                </span>
                <span
                  class="rounded-full px-2 py-0.5 text-[11px] font-medium"
                  :class="
                    item.confidence.tier === 'medium'
                      ? 'bg-amber-500/15 text-amber-700 dark:text-amber-300'
                      : 'bg-destructive/15 text-destructive'
                  "
                >
                  {{ item.confidence.score }}%
                </span>
              </div>
              <p class="truncate text-xs text-muted-foreground">
                {{ t(`app.domains.${item.media_kind}`) }} · {{ item.library_name }}
                <template v-if="item.proposed.creators.length">
                  · {{ item.proposed.creators.join(' / ') }}
                </template>
                <template v-if="item.proposed.year"> · {{ item.proposed.year }}</template>
              </p>
            </div>
            <div class="flex shrink-0 items-center gap-1.5">
              <Button
                size="sm"
                :loading="busyReviewId === item.id"
                @click="handleApproveReview(item)"
              >
                <LuCheck v-if="busyReviewId !== item.id" class="size-3.5 shrink-0" />
                <span>{{ t('scraper.approveBtn') }}</span>
              </Button>
              <Button
                size="sm"
                variant="outline"
                :disabled="busyReviewId === item.id"
                @click="openScrapeModalForReview(item)"
              >
                <LuSlidersHorizontal class="size-3.5 shrink-0" />
                <span>{{ t('scraper.adjustBtn') }}</span>
              </Button>
              <Button
                size="icon-sm"
                variant="ghost"
                :title="t('scraper.dismissBtn')"
                :disabled="busyReviewId === item.id"
                @click="handleDismissReview(item)"
              >
                <LuX class="size-4" />
              </Button>
            </div>
          </li>
        </ul>
      </Card>
    </template>

    <!-- Tab 4: QuickJS Scraper Plugins & Market -->
    <SettingsScraperPluginsPanel
      v-else-if="activeTab === 'plugins'"
      ref="pluginsPanelRef"
      @changed="handlePluginsChanged"
    />

    <!-- Tab 3: Providers & Credentials -->
    <template v-else>
      <OptionalFields :label="t('scraper.settingsCredentialsTitle')">
        <div class="grid grid-cols-1 gap-4 @min-[32rem]/scraper:grid-cols-2">
          <FormField
            v-model="formHttpProxy"
            :label="t('scraper.httpProxyLabel')"
            :placeholder="t('scraper.httpProxyPlaceholder')"
          />
          <div>
            <label class="mb-1.5 block text-xs font-medium text-muted-foreground">
              {{ t('scraper.localeLabel') }}
            </label>
            <SimpleSelect
              :model-value="formLocale"
              :options="localeOptions"
              @update:model-value="formLocale = String($event)"
            />
          </div>
        </div>

        <div
          class="mt-4 flex items-center justify-between gap-3 rounded-md bg-muted/50 px-3.5 py-2.5"
        >
          <span class="text-sm font-medium text-foreground">{{ t('scraper.nsfwLabel') }}</span>
          <Switch
            :model-value="formAdult"
            @update:model-value="toggleAdultScrapers(Boolean($event))"
          />
        </div>

        <div
          v-if="cacheStats"
          class="mt-3 flex flex-wrap items-center justify-between gap-2 px-1 text-xs text-muted-foreground"
        >
          <div class="flex items-center gap-2">
            <LuDatabase class="size-3.5 shrink-0" />
            <span>
              {{
                t('scraper.cacheSummary', {
                  valid: cacheStats.valid_entries,
                  total: cacheStats.total_entries,
                  size: formatBytes(cacheStats.total_bytes),
                })
              }}
            </span>
          </div>
          <Button
            size="xs"
            variant="outline"
            :loading="clearingCache"
            @click="handleClearCache"
          >
            <LuTrash2 v-if="!clearingCache" class="size-3.5 shrink-0" />
            <span>{{ t('scraper.clearCacheBtn') }}</span>
          </Button>
        </div>
        <div class="flex justify-end">
          <Button size="sm" :loading="savingSettings" @click="handleSaveSettings">
            <LuSave v-if="!savingSettings" class="size-3.5 shrink-0" />
            <span>{{ t('scraper.saveSettingsBtn') }}</span>
          </Button>
        </div>
      </OptionalFields>

      <!-- Provider Matrix with Per-Domain Priority Reordering -->
      <Card class="overflow-hidden p-0">
        <div
          class="flex flex-wrap items-center justify-between gap-2 border-b border-border px-4 py-3"
        >
          <div>
            <span class="text-sm font-semibold text-foreground">
              {{ t('scraper.providersTitle', { count: filteredProviders.length }) }}
            </span>
            <p v-if="providerFilterDomain === 'all'" class="text-[11px] text-muted-foreground">
              {{ t('scraper.priorityHint') }}
            </p>
          </div>
          <div class="flex w-full items-center gap-2 @min-[36rem]/scraper:w-auto">
            <SimpleSelect
              class="min-w-0 @min-[36rem]/scraper:w-48" :aria-label="t('scraper.filterAllDomains')"
              :model-value="providerFilterDomain" :options="domainOptions"
              @change="providerFilterDomain = $event as 'all' | MediaKind"
            />
            <Button
              v-if="providerFilterDomain !== 'all'" size="sm" :variant="reordering ? 'default' : 'outline'"
              :aria-pressed="reordering" @click="reordering = !reordering"
            >
              {{ reordering ? t('common.done') : t('settings.reorder') }}
            </Button>
          </div>
        </div>
        <ul class="divide-y divide-border">
          <li
            v-for="(prov, idx) in filteredProviders"
            :key="prov.id"
            class="flex items-center justify-between gap-3 px-4 py-2.5"
          >
            <button type="button" class="min-h-11 min-w-0 flex-1 cursor-pointer text-left disabled:cursor-default" :disabled="reordering" @click="openProviderSettings(prov)">
              <span class="flex flex-wrap items-center gap-2">
                <span class="text-sm font-medium text-foreground">{{ prov.name }}</span>
                <Badge
                  :variant="
                    !prov.enabled
                      ? 'secondary'
                      : prov.credentials_ready
                        ? 'default'
                        : 'destructive'
                  "
                  class="text-[10px]"
                >
                  {{
                    !prov.enabled
                      ? t('scraper.providerDisabled')
                      : prov.credentials_ready
                        ? t('scraper.providerReady')
                        : t('scraper.providerNeedsKey')
                  }}
                </Badge>
              </span>
              <span class="mt-1 block truncate text-xs text-muted-foreground">{{ prov.description }}</span>
            </button>
            <div class="flex shrink-0 items-center gap-1">
              <template v-if="reordering">
                <Button
                  size="icon-sm"
                  variant="ghost"
                  class="size-10" :aria-label="t('scraper.priorityMoveUp') + ' · ' + prov.name"
                  :disabled="savingOrder || idx === 0"
                  @click="moveProviderPriority(prov.id, -1)"
                >
                  <LuArrowUp class="size-3.5" />
                </Button>
                <Button
                  size="icon-sm"
                  variant="ghost"
                  class="size-10" :aria-label="t('scraper.priorityMoveDown') + ' · ' + prov.name"
                  :disabled="savingOrder || idx === filteredProviders.length - 1"
                  @click="moveProviderPriority(prov.id, 1)"
                >
                  <LuArrowDown class="size-3.5" />
                </Button>
              </template>
              <Switch
                v-else
                :aria-label="prov.name"
                :model-value="prov.enabled"
                @update:model-value="toggleProviderEnabled(prov, Boolean($event))"
              />
            </div>
          </li>
        </ul>
      </Card>
    </template>

    <MediaScrapeModal
      v-if="modalTarget"
      v-model:open="modalOpen"
      :entity-kind="modalTarget.entityKind"
      :entity-id="modalTarget.entityId"
      :initial-title="modalTarget.title"
      :initial-query="modalTarget.query"
      :initial-write-sidecar="modalTarget.writeSidecar"
      @applied="refreshAll"
    />
  </div>
</template>
