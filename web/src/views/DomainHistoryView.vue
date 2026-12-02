<script setup lang="ts">
import { computed, inject, nextTick, ref, watch, type Component } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import {
  LuBookOpen,
  LuCalendar,
  LuChevronRight,
  LuClapperboard,
  LuCompass,
  LuDisc3,
  LuLayers,
  LuLibrary,
  LuPlay,
  LuRefreshCw,
  LuSearch,
  LuX,
} from 'vue-icons-plus/lu'
import {
  activityApi,
  formatActivityDuration,
  formatLocalDate,
  type ActivityHeatmapDto,
} from '@/api/activity'
import ActivityHeatmapCard from '@/components/domain/ActivityHeatmapCard.vue'
import MediaErrorState from '@/components/domain/MediaErrorState.vue'
import {
  MdButton,
  MdChip,
  MdEmptyState,
  MdIconButton,
  MdSheet,
  MdSkeleton,
  MdTextField,
  MediaCoverImage,
  PullRefreshIndicator,
} from '@/components/ui'
import { activityFlushRevision, livePendingSeconds } from '@/composables/useActivityTracker'
import { useDelayedLoading } from '@/composables/useDelayedLoading'
import { usePullToRefresh } from '@/composables/usePullToRefresh'
import { WORKSPACE_TOP_BAR_ACTIONS_ID, WORKSPACE_TOP_BAR_HOST_KEY } from '@/layouts/topBarHost'
import {
  snapshotToOnlineMusicTrack,
  snapshotToRemoteSubsonicSong,
} from '@/domains/music/onlineTrackRef'
import { usePlayerStore } from '@/domains/music/player'
import { libraryRoute, useMergedShelf, type MediaItemVM } from '@/sources'
import { getCachedOnlineItemSnapshot } from '@/sources/useOnlineItemState'
import { useDomainStore } from '@/stores/domain'
import type { MediaKind } from '@/types/api'

defineOptions({ name: 'DomainHistoryView' })

const props = withDefaults(
  defineProps<{
    embedded?: boolean
  }>(),
  {
    embedded: false,
  },
)

interface HistoryTimelineGroup {
  key: string
  label: string
  isToday: boolean
  durationSecs: number
  items: MediaItemVM[]
}

const WEEKDAY_ZH = ['日', '一', '二', '三', '四', '五', '六']
const WEEKDAY_EN = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat']
const MONTH_EN = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec']

const { t, locale } = useI18n()
const route = useRoute()
const router = useRouter()
const domainStore = useDomainStore()
const hasTopBarHost = inject(WORKSPACE_TOP_BAR_HOST_KEY, false)

const isZh = computed(() => String(locale.value).startsWith('zh'))

const domain = computed<MediaKind>(() => {
  const metaDomain = route.meta.domain
  if (
    metaDomain === 'book' ||
    metaDomain === 'comic' ||
    metaDomain === 'music' ||
    metaDomain === 'video'
  ) {
    return metaDomain
  }
  return domainStore.activeDomain
})

const selectedYear = ref<number | null>(null)
const heatmap = ref<ActivityHeatmapDto | null>(null)
const loading = ref(true)
const manualRefreshing = ref(false)
const error = ref<string | null>(null)
const calendarOpen = ref(false)
const searchOpen = ref(false)
const searchQuery = ref('')
const searchFieldRef = ref<InstanceType<typeof MdTextField> | null>(null)
let fetchSeq = 0

const showSkeleton = useDelayedLoading(
  () => (loading.value && !heatmap.value) || (recentShelf.loading.value && recentShelf.items.value.length === 0),
)

const recentShelf = useMergedShelf(domain, 'continue', { limit: 48, includeOnline: true })

const DOMAIN_ICONS: Record<MediaKind, Component> = {
  book: LuBookOpen,
  comic: LuLayers,
  music: LuDisc3,
  video: LuClapperboard,
}

const domainIcon = computed(() => DOMAIN_ICONS[domain.value])
const pageTitle = computed(() => t(`history.domainTitle.${domain.value}`))
const todayStr = computed(() => heatmap.value?.today || formatLocalDate())

const yesterdayStr = computed(() => {
  const parts = todayStr.value.split('-').map(Number)
  if (parts.length !== 3 || parts.some((n) => Number.isNaN(n))) return ''
  const d = new Date(parts[0]!, parts[1]! - 1, parts[2]! - 1)
  return formatLocalDate(d)
})

const includesTodayInRange = computed(() => {
  if (!heatmap.value) return true
  return todayStr.value >= heatmap.value.start_date && todayStr.value <= heatmap.value.end_date
})

const liveTodayDelta = computed(() =>
  includesTodayInRange.value ? Math.max(0, Math.floor(livePendingSeconds[domain.value])) : 0,
)

const effectiveTotalSecs = computed(
  () => (heatmap.value?.summary.total_secs ?? 0) + liveTodayDelta.value,
)

const effectiveTodaySecs = computed(
  () =>
    (heatmap.value?.summary.today_secs ?? 0) +
    Math.max(0, Math.floor(livePendingSeconds[domain.value])),
)

const hasTodayInPersisted = computed(() => {
  if (!heatmap.value) return false
  return heatmap.value.days.some((d) => d.date === todayStr.value && d.duration_secs > 0)
})

const effectiveActiveDays = computed(() => {
  const base = heatmap.value?.summary.active_days ?? 0
  if (includesTodayInRange.value && liveTodayDelta.value > 0 && !hasTodayInPersisted.value) {
    return base + 1
  }
  return base
})

const effectiveCurrentStreak = computed(() => {
  const base = heatmap.value?.summary.current_streak ?? 0
  if (livePendingSeconds[domain.value] > 0 && !hasTodayInPersisted.value) {
    return base + 1
  }
  return base
})

const availableYears = computed<number[]>(() => {
  const currentYear = new Date().getFullYear()
  const years = heatmap.value?.summary.available_years ?? [currentYear]
  return years.length > 0 ? years : [currentYear]
})

const dayDurationMap = computed<Map<string, number>>(() => {
  const map = new Map<string, number>()
  if (heatmap.value) {
    for (const d of heatmap.value.days) {
      map.set(d.date, d.duration_secs)
    }
  }
  const todayLive = Math.max(0, Math.floor(livePendingSeconds[domain.value]))
  if (todayLive > 0) {
    map.set(todayStr.value, (map.get(todayStr.value) ?? 0) + todayLive)
  }
  return map
})

const summaryCoverItems = computed<MediaItemVM[]>(() =>
  recentShelf.items.value.slice(0, 3),
)

const isSearchExpanded = computed(() => searchOpen.value || searchQuery.value.trim().length > 0)

const filteredRecentItems = computed<MediaItemVM[]>(() => {
  const q = searchQuery.value.trim().toLowerCase()
  if (!q) return recentShelf.items.value
  return recentShelf.items.value.filter(
    (item) =>
      item.title.toLowerCase().includes(q) ||
      Boolean(item.subtitle && item.subtitle.toLowerCase().includes(q)) ||
      Boolean(item.badge?.source && item.badge.source.toLowerCase().includes(q)),
  )
})

function formatGroupDateLabel(ymd: string): string {
  if (ymd === todayStr.value) return t('history.todayLabel')
  if (ymd === yesterdayStr.value) return t('history.yesterdayLabel')

  const parts = ymd.split('-').map(Number)
  if (parts.length !== 3 || parts.some((n) => Number.isNaN(n))) return ymd
  const d = new Date(parts[0]!, parts[1]! - 1, parts[2]!)
  const nowYear = new Date().getFullYear()
  const wd = d.getDay()

  if (isZh.value) {
    if (d.getFullYear() === nowYear) {
      return `${d.getMonth() + 1}月${d.getDate()}日 · 周${WEEKDAY_ZH[wd]}`
    }
    return `${d.getFullYear()}年${d.getMonth() + 1}月${d.getDate()}日`
  }

  const m = MONTH_EN[d.getMonth()] ?? ''
  if (d.getFullYear() === nowYear) {
    return `${WEEKDAY_EN[wd]}, ${m} ${d.getDate()}`
  }
  return `${m} ${d.getDate()}, ${d.getFullYear()}`
}

const timelineGroups = computed<HistoryTimelineGroup[]>(() => {
  const groups = new Map<string, MediaItemVM[]>()
  for (const item of filteredRecentItems.value) {
    const ts = item.sortTimestamp
    const key = ts && ts > 0 ? formatLocalDate(new Date(ts)) : '__recent__'
    const bucket = groups.get(key)
    if (bucket) {
      bucket.push(item)
    } else {
      groups.set(key, [item])
    }
  }

  const out: HistoryTimelineGroup[] = []
  for (const [key, items] of groups.entries()) {
    const isRecentFallback = key === '__recent__'
    out.push({
      key,
      label: isRecentFallback ? t('history.recentGroupLabel') : formatGroupDateLabel(key),
      isToday: key === todayStr.value,
      durationSecs: isRecentFallback ? 0 : (dayDurationMap.value.get(key) ?? 0),
      items,
    })
  }
  return out
})

function formatHeroDuration(secs: number): string {
  return formatActivityDuration(secs, isZh.value)
}

function formatItemTimestamp(tsMs: number | undefined, groupKey: string): string {
  if (!tsMs || tsMs <= 0) return ''
  const diffSec = Math.max(0, Math.floor((Date.now() - tsMs) / 1000))
  if (diffSec < 60) return t('history.justNow')
  if (groupKey === todayStr.value && diffSec < 3600) {
    return t('history.minutesAgo', { count: Math.floor(diffSec / 60) })
  }
  const d = new Date(tsMs)
  const hh = String(d.getHours()).padStart(2, '0')
  const mm = String(d.getMinutes()).padStart(2, '0')
  return `${hh}:${mm}`
}

function toggleSearch(): void {
  if (isSearchExpanded.value && !searchQuery.value.trim()) {
    searchOpen.value = false
  } else {
    searchOpen.value = true
    void nextTick(() => {
      searchFieldRef.value?.focus()
    })
  }
}

function clearSearch(): void {
  searchQuery.value = ''
  searchOpen.value = false
}

async function fetchHeatmap(silent = false): Promise<void> {
  const seq = ++fetchSeq
  if (!silent && !heatmap.value) {
    loading.value = true
  }
  error.value = null
  try {
    const res = await activityApi.getHeatmap(domain.value, {
      year: selectedYear.value,
      today: formatLocalDate(),
    })
    if (seq !== fetchSeq) return
    heatmap.value = res
  } catch (err) {
    if (seq !== fetchSeq) return
    error.value = err instanceof Error ? err.message : String(err)
  } finally {
    if (seq === fetchSeq) {
      loading.value = false
    }
  }
}

async function handleManualRefresh(): Promise<void> {
  if (manualRefreshing.value) return
  manualRefreshing.value = true
  try {
    await Promise.allSettled([fetchHeatmap(true), recentShelf.refresh(true)])
  } finally {
    manualRefreshing.value = false
  }
}

function selectPeriod(year: number | null): void {
  if (selectedYear.value === year) return
  selectedYear.value = year
  void fetchHeatmap(true)
}

function openRecentItem(item: MediaItemVM): void {
  if (item.ref.domain === 'music' && item.ref.scope !== 'local') {
    const snap = getCachedOnlineItemSnapshot(item.ref)
    if (snap) {
      const playerStore = usePlayerStore()
      const startAt =
        snap.progress && !snap.progress.completed ? Math.max(0, snap.progress.position) : 0
      if (snap.sourceKind === 'online') {
        playerStore.playOnlineTrackAt(snapshotToOnlineMusicTrack(snap), startAt)
        return
      }
      if (snap.sourceKind === 'remote') {
        playerStore.playRemoteSongAt(
          snap.sourceId,
          snap.sourceName || snap.sourceId,
          snapshotToRemoteSubsonicSong(snap),
          startAt,
        )
        return
      }
    }
  }
  const target = item.playTo ?? item.to
  if (target) {
    void router.push(target)
  }
}

function itemAspectClass(): string {
  if (domain.value === 'video') return 'aspect-video w-12'
  if (domain.value === 'music') return 'aspect-square w-8'
  return 'aspect-[2/3] w-7'
}

function itemAspectValue(): string {
  if (domain.value === 'video') return 'aspect-video'
  if (domain.value === 'music') return 'aspect-square'
  return 'aspect-[2/3]'
}

watch(
  domain,
  () => {
    selectedYear.value = null
    heatmap.value = null
    searchQuery.value = ''
    searchOpen.value = false
    void fetchHeatmap(false)
  },
  { immediate: true },
)

const historyRootRef = ref<HTMLElement | null>(null)
const ptrEnabled = computed(() => !props.embedded)
const ptr = usePullToRefresh(historyRootRef, manualRefreshing, () => handleManualRefresh(), {
  enabled: ptrEnabled,
})

watch(activityFlushRevision, () => {
  void fetchHeatmap(true)
})
</script>

<template>
  <div
    ref="historyRootRef"
    :class="embedded ? '' : 'px-4 pt-1 pb-6 sm:px-6 sm:pt-3 sm:pb-8 lg:px-8'"
    @touchstart.passive="ptr.onTouchStart"
    @touchmove="ptr.onTouchMove"
    @touchend="ptr.onTouchEnd"
    @touchcancel="ptr.onTouchEnd"
  >
    <div :class="embedded ? 'w-full space-y-4 sm:space-y-5' : 'mx-auto w-full max-w-4xl space-y-4 sm:space-y-5'">
      <PullRefreshIndicator
        v-if="ptrEnabled"
        :pull-distance="ptr.pullDistance.value"
        :progress="ptr.progress.value"
        :ready="ptr.readyToRelease.value"
        :refreshing="manualRefreshing"
      />
      <!-- Contribute Search / Calendar Heatmap / Refresh actions to single TopAppBar -->
      <Teleport v-if="hasTopBarHost" :to="`#${WORKSPACE_TOP_BAR_ACTIONS_ID}`" defer>
        <MdIconButton
          v-if="recentShelf.items.value.length > 0 || isSearchExpanded"
          size="sm"
          :variant="isSearchExpanded ? 'tonal' : 'standard'"
          :icon="LuSearch"
          :aria-label="t('history.searchPlaceholder')"
          @click="toggleSearch"
        />

        <MdIconButton
          size="sm"
          :variant="calendarOpen ? 'tonal' : 'standard'"
          :icon="LuCalendar"
          :aria-label="t('history.heatmapTitle')"
          :tooltip="t('history.heatmapTitle')"
          @click="calendarOpen = true"
        />

        <MdIconButton
          variant="standard"
          size="sm"
          :icon="LuRefreshCw"
          :loading="manualRefreshing"
          :aria-label="t('common.refresh')"
          :tooltip="t('common.refresh')"
          @click="handleManualRefresh"
        />
      </Teleport>

      <!-- Standalone Fallback Header (only when rendered outside WorkspaceLayout) -->
      <header v-if="!hasTopBarHost" class="flex items-center justify-between gap-3">
        <h1 class="text-title-large truncate text-on-surface">
          {{ pageTitle }}
        </h1>
        <div class="flex items-center gap-1">
          <MdIconButton
            size="sm"
            :icon="LuSearch"
            :aria-label="t('history.searchPlaceholder')"
            @click="toggleSearch"
          />
          <MdIconButton
            size="sm"
            :icon="LuCalendar"
            :aria-label="t('history.heatmapTitle')"
            @click="calendarOpen = true"
          />
          <MdIconButton
            size="sm"
            :icon="LuRefreshCw"
            :loading="manualRefreshing"
            :aria-label="t('common.refresh')"
            @click="handleManualRefresh"
          />
        </div>
      </header>

      <!-- Collapsible Capsule Search Bar -->
      <div v-if="isSearchExpanded" class="flex items-center gap-1.5">
        <div class="min-w-0 flex-1">
          <MdTextField
            ref="searchFieldRef"
            v-model="searchQuery"
            type="search"
            size="sm"
            clearable
            :placeholder="t('history.searchPlaceholder')"
            @clear="clearSearch"
          />
        </div>
        <MdIconButton
          v-if="!searchQuery.trim()"
          size="sm"
          :icon="LuX"
          :aria-label="t('common.close')"
          @click="clearSearch"
        />
      </div>

      <!-- Error State -->
      <MediaErrorState
        v-if="error && !heatmap && recentShelf.items.value.length === 0"
        :message="error"
        :retrying="loading"
        @retry="fetchHeatmap(false)"
      />

      <!-- Delayed Initial Skeleton -->
      <div
        v-else-if="(loading && !heatmap) && recentShelf.items.value.length === 0"
        class="space-y-4"
        aria-busy="true"
      >
        <template v-if="showSkeleton">
          <MdSkeleton variant="rect" height="5.25rem" class="rounded-corner-xl" />
          <MdSkeleton variant="rect" height="16rem" class="rounded-corner-lg" />
        </template>
      </div>

      <template v-else>
        <!-- Legado-with-MD3 Compact Summary Banner (tapping opens Calendar Heatmap Sheet) -->
        <button
          type="button"
          class="md-state group flex w-full cursor-pointer items-center justify-between gap-4 rounded-corner-xl bg-surface-container-low px-4 py-3.5 text-left transition-colors duration-150 ease-standard hover:bg-surface-container sm:px-5 sm:py-4"
          :aria-label="`${t('history.summaryTitle')} · ${t('history.heatmapTitle')}`"
          @click="calendarOpen = true"
        >
          <div class="min-w-0 flex-1">
            <p class="text-label-medium text-on-surface-variant">
              {{
                selectedYear === null
                  ? t('history.kpiTotalRolling')
                  : t('history.kpiTotalYear', { year: selectedYear })
              }}
            </p>
            <p class="text-headline-small mt-0.5 truncate font-semibold tabular-nums text-primary">
              {{ formatHeroDuration(effectiveTotalSecs) }}
            </p>
            <p class="text-body-small mt-1 flex flex-wrap items-center gap-x-2 gap-y-0.5 tabular-nums text-on-surface-variant">
              <span>{{ t('history.kpiToday') }} {{ formatHeroDuration(effectiveTodaySecs) }}</span>
              <span aria-hidden="true">·</span>
              <span>{{ t('history.kpiStreak') }} {{ t('history.daysUnit', { count: effectiveCurrentStreak }) }}</span>
              <span aria-hidden="true">·</span>
              <span>{{ t('history.kpiActiveDays') }} {{ t('history.daysUnit', { count: effectiveActiveDays }) }}</span>
            </p>
          </div>

          <div class="flex shrink-0 items-center gap-2.5">
            <!-- Stacked miniature covers of up to 3 recent items -->
            <div v-if="summaryCoverItems.length > 0" class="hidden items-center -space-x-2.5 xs:flex sm:flex">
              <div
                v-for="(item, cIdx) in summaryCoverItems"
                :key="`sum-cov-${cIdx}-${item.title}`"
                class="w-9 overflow-hidden rounded-corner-xs ring-2 ring-surface-container-low transition-transform duration-150 group-hover:translate-x-0"
                :style="{ zIndex: 3 - cIdx }"
              >
                <MediaCoverImage
                  :src="item.cover ?? null"
                  :alt="item.title"
                  aspect-class="aspect-[2/3]"
                  rounded="rounded-corner-xs"
                  bg-class="bg-surface-container-high"
                  :fallback-icon="domainIcon"
                  fallback-icon-class="h-3.5 w-3.5 text-on-surface-variant/60"
                />
              </div>
            </div>

            <span
              class="inline-flex h-9 w-9 items-center justify-center rounded-corner-full bg-surface-container text-on-surface-variant transition-colors duration-150 group-hover:bg-secondary-container group-hover:text-on-secondary-container"
            >
              <LuCalendar v-if="summaryCoverItems.length === 0" class="h-4 w-4" aria-hidden="true" />
              <LuChevronRight v-else class="h-4 w-4" aria-hidden="true" />
            </span>
          </div>
        </button>

        <!-- Chronological Date-Grouped Timeline (Seamless Sticky Date Headers) -->
        <div v-if="timelineGroups.length > 0">
          <section
            v-for="group in timelineGroups"
            :key="group.key"
            class="pb-4 last:pb-0"
            :aria-label="group.label"
          >
            <!-- Opaque sticky date heading (internal pb-4 eliminates gap on date handoff) -->
            <div class="sticky top-0 z-10 -mx-1 flex items-center justify-between gap-2 bg-surface px-2 py-2">
              <div class="flex items-center gap-2">
                <span
                  class="h-1.5 w-1.5 rounded-corner-full"
                  :class="group.isToday ? 'bg-primary' : 'bg-outline-variant'"
                  aria-hidden="true"
                />
                <h2
                  class="text-label-large"
                  :class="group.isToday ? 'font-semibold text-primary' : 'text-on-surface-variant'"
                >
                  {{ group.label }}
                </h2>
              </div>

              <span
                v-if="group.durationSecs > 0"
                class="text-label-small tabular-nums text-on-surface-variant"
              >
                {{ formatHeroDuration(group.durationSecs) }}
              </span>
            </div>

            <!-- Spliced Column Group of single-line items for this date -->
            <div class="divide-y divide-outline-variant/25 overflow-hidden rounded-corner-lg bg-surface-container-low">
              <button
                v-for="(item, idx) in group.items"
                :key="`${group.key}-${idx}-${item.title}`"
                type="button"
                class="md-state group flex h-12 w-full cursor-pointer items-center gap-2.5 px-3.5 text-left transition-colors duration-150 ease-standard hover:bg-surface-container"
                @click="openRecentItem(item)"
              >
                <div class="shrink-0 overflow-hidden rounded-corner-xs" :class="itemAspectClass()">
                  <MediaCoverImage
                    :src="item.cover ?? null"
                    :alt="item.title"
                    :aspect-class="itemAspectValue()"
                    rounded="rounded-corner-xs"
                    bg-class="bg-surface-container-high"
                    :fallback-icon="domainIcon"
                    fallback-icon-class="h-3.5 w-3.5 text-on-surface-variant/60"
                  />
                </div>

                <span class="text-body-medium min-w-0 flex-1 truncate font-medium text-on-surface group-hover:text-primary">
                  {{ item.title }}
                </span>

                <span
                  v-if="item.badge?.progressPercent !== undefined"
                  class="text-label-small shrink-0 tabular-nums text-primary"
                >
                  {{ Math.round(item.badge.progressPercent) }}%
                </span>

                <span
                  v-if="item.sortTimestamp"
                  class="text-label-small shrink-0 tabular-nums text-on-surface-variant"
                >
                  {{ formatItemTimestamp(item.sortTimestamp, group.key) }}
                </span>

                <span
                  class="flex h-7 w-7 shrink-0 items-center justify-center rounded-corner-full bg-surface-container text-on-surface-variant transition-colors duration-150 group-hover:bg-primary group-hover:text-on-primary"
                >
                  <LuPlay class="h-3.5 w-3.5" aria-hidden="true" />
                </span>
              </button>
            </div>
          </section>
        </div>

        <!-- Empty Search Filter Match -->
        <MdEmptyState
          v-else-if="searchQuery.trim() && recentShelf.items.value.length > 0"
          compact
          :icon="LuSearch"
          :title="t('history.noSearchMatch')"
          class="py-10"
        >
          <template #action>
            <MdButton variant="tonal" @click="clearSearch">
              {{ t('common.reset') }}
            </MdButton>
          </template>
        </MdEmptyState>

        <!-- Empty Domain History State -->
        <MdEmptyState
          v-else-if="!recentShelf.loading.value"
          compact
          :icon="domainIcon"
          :title="t('history.emptyRecentTitle')"
          :description="t('history.emptyRecentDesc')"
          class="py-12"
        >
          <template #action>
            <MdButton variant="tonal" :icon="LuLibrary" :to="`/${domain}/library`">
              {{ t('nav.library') }}
            </MdButton>
            <MdButton
              variant="text"
              :icon="LuCompass"
              :to="libraryRoute(domain, { scope: 'online' })"
            >
              {{ t('domainUi.exploreOnlineBtn') }}
            </MdButton>
          </template>
        </MdEmptyState>
      </template>
    </div>

    <!-- On-Demand Activity Heatmap Calendar Sheet (aligned with legado-with-MD3 ReadRecordScreen) -->
    <MdSheet
      :open="calendarOpen"
      :title="t('history.heatmapTitle')"
      size="lg"
      @close="calendarOpen = false"
    >
      <div class="space-y-4">
        <div
          role="group"
          :aria-label="t('history.periodSelector')"
          class="no-scrollbar flex flex-nowrap items-center gap-1.5 overflow-x-auto overflow-y-hidden py-0.5"
        >
          <MdChip
            variant="filter"
            :label="t('history.periodRolling')"
            :selected="selectedYear === null"
            hide-check
            @click="selectPeriod(null)"
          />
          <MdChip
            v-for="yr in availableYears"
            :key="yr"
            variant="filter"
            :label="String(yr)"
            :selected="selectedYear === yr"
            hide-check
            @click="selectPeriod(yr)"
          />
        </div>

        <ActivityHeatmapCard
          v-if="heatmap"
          :start-date="heatmap.start_date"
          :end-date="heatmap.end_date"
          :today="heatmap.today"
          :days="heatmap.days"
          :live-today-delta-secs="liveTodayDelta"
          :peak-day="heatmap.summary.peak_day"
        />

        <MdSkeleton
          v-else-if="loading"
          variant="rect"
          height="13rem"
          class="rounded-corner-lg"
        />
      </div>
    </MdSheet>
  </div>
</template>
