<script setup lang="ts">
import { computed, ref, useSlots, type Component } from 'vue'
import { useI18n } from 'vue-i18n'
import { RouterLink, type RouteLocationRaw } from 'vue-router'
import {
  LuAlertCircle,
  LuArrowDownWideNarrow,
  LuArrowLeft,
  LuArrowUpNarrowWide,
  LuCheck,
  LuChevronDown,
  LuChevronRight,
  LuCompass,
  LuGlobe,
  LuKeyRound,
  LuRefreshCw,
  LuSearch,
  LuSettings2,
  LuSlidersHorizontal,
  LuSparkles,
  LuX,
} from 'vue-icons-plus/lu'
import {
  MediaErrorState,
  MediaItemCard,
  PaginationBar,
  mediaGridClassFor,
  resolveDomainAspect,
  resolveDomainCoverStyle,
  resolveDomainIcon,
  type MediaItemCardAspect,
  type MediaItemCoverStyle,
} from '@/components/domain'
import {
  MdButton,
  MdChip,
  MdEmptyState,
  MdMenu,
  MdMenuItem,
  MdSelect,
  MdSkeleton,
  MdTextField,
  type SelectOption,
} from '@/components/ui'
import { useDelayedLoading } from '@/composables/useDelayedLoading'
import { usePullToRefresh } from '@/composables/usePullToRefresh'
import { PullRefreshIndicator } from '@/components/ui'
import {
  useOnlineItemStates,
  type MediaItemVM,
  type TrackedItemRef,
  type UseOnlineItemStatesReturn,
} from '@/sources'
import { useAuthStore } from '@/stores/auth'
import { createDomainSourceApi } from './createDomainSourceApi'
import OnlineSourceLoginModal from './OnlineSourceLoginModal.vue'
import type { OnlineDomain, OnlineSourceSummaryDto, PluginFilterFieldDto } from './types'
import type {
  OnlineBrowseCategory,
  OnlineHomeSectionVM,
  OnlineSearchErrorItem,
} from './useOnlineSearchBrowse'

const props = withDefaults(
  defineProps<{
    domain: OnlineDomain
    keyword: string
    /** Set to `false` inside DomainLibraryTemplate to prevent duplicate search boxes. */
    showSearchInput?: boolean
    /** Hide built-in source selector menu when hosted inside DomainExploreView's unified dropdown. */
    hideSourceSelector?: boolean
    searchPlaceholder?: string
    loadingInit?: boolean
    sourcesLoadError?: string | null
    enabledSources: readonly OnlineSourceSummaryDto[]
    selectedSourceIds: readonly string[]
    /** Max source chips shown before folding behind "+N" toggle. */
    sourceCollapseLimit?: number
    searching?: boolean
    browsing?: boolean
    hasSearched?: boolean
    lastSearchKeyword?: string
    searchErrors?: readonly OnlineSearchErrorItem[]
    searchToasts?: readonly string[]
    showBrowseView?: boolean
    showHomeView?: boolean
    homeSections?: readonly OnlineHomeSectionVM[]
    filtersSchema?: readonly PluginFilterFieldDto[]
    filterValues?: Readonly<Record<string, unknown>>
    activeFilterCount?: number
    browseCategories?: readonly OnlineBrowseCategory[]
    activeCategoryId?: string | null
    /** Max category chips shown before folding behind "+N" toggle. */
    categoryCollapseLimit?: number
    browseError?: string | null
    /** Unified MediaItemVM list rendered with MediaItemCard when `#results` slot is omitted. */
    items?: readonly MediaItemVM[]
    /** Explicit item count when caller renders custom `#results` slot. */
    itemCount?: number
    itemAspect?: MediaItemCardAspect
    itemCoverStyle?: MediaItemCoverStyle
    /** Optional externally managed `useOnlineItemStates` (falls back to built-in lookup over `items`). */
    itemStates?: UseOnlineItemStatesReturn
    hasMore?: boolean
    loadingMore?: boolean
    isAdmin?: boolean
    settingsTo?: RouteLocationRaw
    idleHint?: string
  }>(),
  {
    showSearchInput: true,
    hideSourceSelector: false,
    searchPlaceholder: '',
    loadingInit: false,
    sourcesLoadError: null,
    sourceCollapseLimit: 6,
    searching: false,
    browsing: false,
    hasSearched: false,
    lastSearchKeyword: '',
    searchErrors: () => [],
    searchToasts: () => [],
    showBrowseView: false,
    showHomeView: false,
    homeSections: () => [],
    filtersSchema: () => [],
    filterValues: () => ({}),
    activeFilterCount: 0,
    browseCategories: () => [],
    activeCategoryId: null,
    categoryCollapseLimit: 10,
    browseError: null,
    items: () => [],
    itemCount: undefined,
    itemAspect: undefined,
    itemCoverStyle: undefined,
    itemStates: undefined,
    hasMore: false,
    loadingMore: false,
    isAdmin: undefined,
    settingsTo: undefined,
    idleHint: '',
  },
)

const emit = defineEmits<{
  'update:keyword': [value: string]
  'search-submit': []
  'search-clear': []
  'toggle-source': [sourceId: string]
  'clear-sources': []
  'select-category': [categoryId: string | null]
  'retry-init': []
  'retry-browse': []
  'retry-search': []
  'load-more': []
  'select-item': [item: MediaItemVM]
  'update-filter': [key: string, value: unknown]
  'reset-filters': []
  'apply-filters': []
}>()

const slots = useSlots()
const { t } = useI18n()
const authStore = useAuthStore()

const filtersPanelOpen = ref(false)
const loginTargetSource = ref<OnlineSourceSummaryDto | null>(null)

const domainCrudApi = computed(() => createDomainSourceApi(props.domain))

const authCapableActiveSources = computed<OnlineSourceSummaryDto[]>(() => {
  const candidates =
    props.selectedSourceIds.length > 0
      ? props.enabledSources.filter((s) => props.selectedSourceIds.includes(s.id))
      : props.enabledSources
  return candidates.filter((s) => Boolean(s.auth))
})

const primaryAuthSource = computed<OnlineSourceSummaryDto | null>(
  () => authCapableActiveSources.value[0] ?? null,
)

function openSourceLogin(src?: OnlineSourceSummaryDto | null): void {
  const target = src ?? primaryAuthSource.value
  if (!target) return
  loginTargetSource.value = target
}

function findSourceById(sourceId: string): OnlineSourceSummaryDto | null {
  return props.enabledSources.find((s) => s.id === sourceId && Boolean(s.auth)) ?? null
}

function handleLoginModalUpdated(updated: OnlineSourceSummaryDto): void {
  loginTargetSource.value = updated
  emit('retry-init')
  if (props.hasSearched) {
    emit('retry-search')
  } else if (props.showBrowseView) {
    emit('retry-browse')
  }
}

function filterSelectOptions(field: PluginFilterFieldDto): SelectOption[] {
  return [
    { label: t('common.viewAll'), value: '' },
    ...(field.options ?? []).map((opt) => ({ label: opt.label, value: opt.value })),
  ]
}

function getSortState(field: PluginFilterFieldDto): { value: string; ascending: boolean } {
  const raw = props.filterValues[field.key]
  if (typeof raw === 'string') {
    return { value: raw, ascending: false }
  }
  if (raw && typeof raw === 'object') {
    const rec = raw as Record<string, unknown>
    return {
      value: typeof rec.value === 'string' ? rec.value : '',
      ascending: Boolean(rec.ascending || rec.order === 'asc'),
    }
  }
  return { value: '', ascending: false }
}

function handleSortOptionSelect(field: PluginFilterFieldDto, nextVal: string): void {
  if (!nextVal) {
    emit('update-filter', field.key, '')
    return
  }
  const cur = getSortState(field)
  if (field.can_ascend) {
    emit('update-filter', field.key, {
      value: nextVal,
      ascending: cur.ascending,
      order: cur.ascending ? 'asc' : 'desc',
    })
  } else {
    emit('update-filter', field.key, nextVal)
  }
}

function handleToggleSortAscend(field: PluginFilterFieldDto): void {
  const cur = getSortState(field)
  const fallbackVal =
    cur.value ||
    (typeof field.default_value === 'string' && field.default_value) ||
    field.options?.[0]?.value ||
    ''
  if (!fallbackVal) return
  const nextAsc = !cur.ascending
  emit('update-filter', field.key, {
    value: fallbackVal,
    ascending: nextAsc,
    order: nextAsc ? 'asc' : 'desc',
  })
}

function getCheckOptionState(
  field: PluginFilterFieldDto,
  optValue: string,
): 'none' | 'include' | 'exclude' {
  const raw = props.filterValues[field.key]
  if (!raw || typeof raw !== 'object') return 'none'
  const rec = raw as { included?: string[]; excluded?: string[] }
  if (Array.isArray(rec.included) && rec.included.includes(optValue)) return 'include'
  if (Array.isArray(rec.excluded) && rec.excluded.includes(optValue)) return 'exclude'
  return 'none'
}

function cycleCheckOption(field: PluginFilterFieldDto, optValue: string): void {
  const raw = props.filterValues[field.key]
  const rec =
    raw && typeof raw === 'object'
      ? (raw as { included?: string[]; excluded?: string[] })
      : {}
  const included = new Set(Array.isArray(rec.included) ? rec.included : [])
  const excluded = new Set(Array.isArray(rec.excluded) ? rec.excluded : [])
  const state = getCheckOptionState(field, optValue)

  if (state === 'none') {
    included.add(optValue)
    excluded.delete(optValue)
  } else if (state === 'include') {
    included.delete(optValue)
    if (field.can_exclude) {
      excluded.add(optValue)
    }
  } else {
    included.delete(optValue)
    excluded.delete(optValue)
  }

  if (included.size === 0 && excluded.size === 0) {
    emit('update-filter', field.key, null)
  } else {
    emit('update-filter', field.key, {
      included: Array.from(included),
      excluded: Array.from(excluded),
    })
  }
}

function getSingleCheckState(field: PluginFilterFieldDto): 'none' | 'include' | 'exclude' {
  const raw = props.filterValues[field.key]
  if (raw === true || raw === 'include') return 'include'
  if (raw === 'exclude') return 'exclude'
  return 'none'
}

function cycleSingleCheck(field: PluginFilterFieldDto): void {
  const st = getSingleCheckState(field)
  if (st === 'none') {
    emit('update-filter', field.key, true)
  } else if (st === 'include') {
    emit('update-filter', field.key, field.can_exclude ? 'exclude' : null)
  } else {
    emit('update-filter', field.key, null)
  }
}

const resolvedIsAdmin = computed(() =>
  props.isAdmin !== undefined ? props.isAdmin : authStore.isAdmin,
)

const resolvedSettingsTo = computed<RouteLocationRaw>(
  () => props.settingsTo ?? { path: `/${props.domain}/settings/sources` },
)

const resolvedAspect = computed<MediaItemCardAspect>(() =>
  resolveDomainAspect(props.domain, props.itemAspect),
)

const resolvedCoverStyle = computed<MediaItemCoverStyle>(() =>
  resolveDomainCoverStyle(props.domain, props.itemCoverStyle),
)

const domainLabel = computed(() => t(`onlineSources.domainLabel.${props.domain}`))

const domainIcon = computed<Component>(() => resolveDomainIcon(props.domain))

const resolvedSearchPlaceholder = computed(() => {
  if (props.searchPlaceholder) return props.searchPlaceholder
  return t('onlineSearch.placeholder', { domain: domainLabel.value })
})

// Built-in batch online item state lookup when caller passes `items` without external `itemStates`
const internalTrackedRefs = computed<TrackedItemRef[]>(() => {
  if (props.itemStates) return []
  const refs: TrackedItemRef[] = []
  for (const item of props.items) {
    if (item.ref.scope === 'online' || item.ref.scope === 'remote') {
      refs.push(item.ref)
    }
  }
  return refs
})

const internalItemStates = useOnlineItemStates(internalTrackedRefs, {
  autoLoad: false,
})

const resolvedItemStates = computed(() => props.itemStates ?? internalItemStates)

const resolvedItems = computed<MediaItemVM[]>(() =>
  props.items.map((item) => {
    if (item.ref.scope === 'local') return item
    const snap = resolvedItemStates.value.getState(item.ref)
    if (!snap) return item
    const ratioPct =
      snap.progressRatio !== null && Number.isFinite(snap.progressRatio)
        ? Math.round(snap.progressRatio * 100)
        : undefined
    return {
      ...item,
      badge: {
        ...item.badge,
        source: item.badge?.source || snap.sourceName || undefined,
        sourceKind: item.badge?.sourceKind ?? snap.sourceKind,
        progressPercent: item.badge?.progressPercent ?? ratioPct,
        availability: item.badge?.availability ?? snap.availability,
        blocked: item.badge?.blocked ?? snap.blocked,
      },
    }
  }),
)

const resolvedItemCount = computed(() => props.itemCount ?? resolvedItems.value.length)

const selectedSourceTriggerLabel = computed(() => {
  if (props.selectedSourceIds.length === 0) {
    return allSourcesLabel.value
  }
  const firstId = props.selectedSourceIds[0]
  const firstSrc = props.enabledSources.find((s) => s.id === firstId)
  if (props.selectedSourceIds.length === 1 && firstSrc) {
    return firstSrc.name
  }
  if (firstSrc) {
    return `${firstSrc.name} +${props.selectedSourceIds.length - 1}`
  }
  return allSourcesLabel.value
})

const isLoadingContent = computed(
  () => props.loadingInit || props.searching || (props.browsing && resolvedItemCount.value === 0),
)

const hasNoEnabledSources = computed(
  () => !props.loadingInit && !props.sourcesLoadError && props.enabledSources.length === 0,
)

const hasFatalBrowseError = computed(
  () => !props.hasSearched && Boolean(props.browseError) && resolvedItemCount.value === 0,
)

const hasFatalSearchError = computed(
  () => props.hasSearched && !props.searching && resolvedItemCount.value === 0 && props.searchErrors.length > 0,
)

const showEmptySearch = computed(
  () =>
    props.hasSearched &&
    !props.searching &&
    resolvedItemCount.value === 0 &&
    props.searchErrors.length === 0,
)

const showIdleState = computed(
  () =>
    !props.hasSearched &&
    !isLoadingContent.value &&
    !props.sourcesLoadError &&
    !props.browseError &&
    props.enabledSources.length > 0 &&
    resolvedItemCount.value === 0,
)

const gridClass = computed(() => mediaGridClassFor(resolvedAspect.value))

const skeletonCount = computed(() => (resolvedAspect.value === 'video' ? 8 : 12))

// Localized labels meeting E2E §2.2 regexes (T2-F13-01, T2-F13-05, T2-F13-06)
const allSourcesLabel = computed(() =>
  t('onlineSearch.allSources', { count: props.enabledSources.length }),
)
const allCategoriesLabel = computed(() => t('onlineSearch.homeDiscoveryChip'))
const categoriesAriaLabel = computed(() => t('onlineSearch.categoriesAriaLabel'))
const noSourcesTitle = computed(() =>
  t('onlineSearch.noSourcesTitle', { domain: domainLabel.value }),
)
const noSourcesDescription = computed(() =>
  resolvedIsAdmin.value
    ? t('onlineSearch.noSourcesAdminDesc')
    : t('onlineSearch.noSourcesMemberDesc'),
)
const manageSourcesLabel = computed(() => t('onlineSearch.manageSourcesBtn'))
const searchBtnLabel = computed(() => t('common.search'))
const noSearchResultsTitle = computed(() => {
  const kw = props.lastSearchKeyword || props.keyword
  return t('onlineSearch.noResultsForKeyword', { keyword: kw })
})
const resolvedIdleHint = computed(() => {
  if (props.idleHint) return props.idleHint
  return t('onlineSearch.idleHint')
})
const resultsSummaryText = computed(() =>
  props.hasSearched
    ? t('onlineSearch.resultsCount', { count: resolvedItemCount.value })
    : t('onlineSearch.itemsCount', { count: resolvedItemCount.value }),
)

function formatSourceSearchError(err: OnlineSearchErrorItem): string {
  return t('onlineSearch.sourceError', { source: err.source_name, error: err.error })
}

function itemKey(item: MediaItemVM, idx: number): string {
  if (item.ref.scope === 'local') return `local:${item.ref.id}:${idx}`
  return `${item.ref.scope}:${item.ref.sourceId}:${item.ref.ref}:${idx}`
}

const shellRootRef = ref<HTMLElement | null>(null)
const showSkeleton = useDelayedLoading(isLoadingContent)

const ptrEnabled = computed(() => props.enabledSources.length > 0 && !props.loadingInit)
const ptrRefreshing = computed(() => Boolean(props.searching || props.browsing))
const ptr = usePullToRefresh(
  shellRootRef,
  ptrRefreshing,
  () => {
    if (props.showBrowseView) {
      emit('retry-browse')
    } else if (props.keyword.trim().length > 0) {
      emit('retry-search')
    } else {
      emit('retry-browse')
    }
  },
  { enabled: ptrEnabled },
)

function handleKeywordClear(): void {
  emit('update:keyword', '')
  emit('search-clear')
}
</script>

<template>
  <div
    ref="shellRootRef"
    class="space-y-4"
    @touchstart.passive="ptr.onTouchStart"
    @touchmove="ptr.onTouchMove"
    @touchend="ptr.onTouchEnd"
    @touchcancel="ptr.onTouchEnd"
  >
    <PullRefreshIndicator
      v-if="ptrEnabled"
      :pull-distance="ptr.pullDistance.value"
      :progress="ptr.progress.value"
      :ready="ptr.readyToRelease.value"
      :refreshing="ptrRefreshing"
    />
    <!-- Optional Single Search Bar (omitted when nested inside DomainLibraryTemplate) -->
    <form
      v-if="showSearchInput"
      class="flex items-center gap-2"
      @submit.prevent="emit('search-submit')"
    >
      <div class="min-w-0 flex-1">
        <MdTextField
          :model-value="keyword"
          type="search"
          size="sm"
          clearable
          :placeholder="resolvedSearchPlaceholder"
          :disabled="enabledSources.length === 0 && !loadingInit"
          @update:model-value="emit('update:keyword', $event)"
          @clear="handleKeywordClear"
        />
      </div>
      <MdButton
        type="submit"
        variant="filled"
        :icon="LuSearch"
        :loading="searching"
        :disabled="(!keyword.trim() && activeFilterCount === 0) || enabledSources.length === 0"
      >
        {{ searchBtnLabel }}
      </MdButton>
    </form>

    <!-- Sources Load Error (T2-F13-06: explicit [role="alert"] + Retry, hides empty-sources CTA) -->
    <MediaErrorState
      v-if="!loadingInit && sourcesLoadError"
      compact
      :message="sourcesLoadError"
      @retry="emit('retry-init')"
    />

    <!-- Single-Line Source Selector + Explore Category Strip + Filter Toggle -->
    <div
      v-else-if="
        enabledSources.length > 0 &&
        (!hideSourceSelector ||
          (showBrowseView && (browseCategories.length > 0 || activeCategoryId !== null)) ||
          filtersSchema.length > 0)
      "
      class="flex min-w-0 items-center gap-2"
    >
      <!-- Compact Source Scope Selector Menu (replaces multi-row source chip wall) -->
      <MdMenu
        v-if="!hideSourceSelector"
        placement="bottom-start"
        :min-width="216"
        :max-width="300"
        :aria-label="allSourcesLabel"
      >
        <template #trigger="{ open, toggle, triggerAttrs }">
          <button
            type="button"
            v-bind="triggerAttrs"
            class="md-state md-touch-target text-label-large inline-flex h-8 max-w-48 shrink-0 cursor-pointer items-center gap-1.5 rounded-corner-md px-3 transition-colors duration-150 ease-standard sm:max-w-56"
            :class="
              selectedSourceIds.length > 0
                ? 'bg-secondary-container text-on-secondary-container'
                : 'bg-surface-container-high text-on-surface hover:bg-surface-container-highest'
            "
            @click="toggle"
          >
            <LuGlobe class="h-3.5 w-3.5 shrink-0 text-primary" aria-hidden="true" />
            <span class="truncate">{{ selectedSourceTriggerLabel }}</span>
            <LuChevronDown
              class="h-3.5 w-3.5 shrink-0 opacity-75 transition-transform duration-150"
              :class="open ? 'rotate-180' : ''"
              aria-hidden="true"
            />
          </button>
        </template>

        <MdMenuItem
          :icon="LuGlobe"
          :label="allSourcesLabel"
          :selected="selectedSourceIds.length === 0"
          @select="emit('clear-sources')"
        />
        <hr class="mx-2 my-1 border-outline-variant/40" />
        <MdMenuItem
          v-for="src in enabledSources"
          :key="src.id"
          :label="src.name"
          :selected="selectedSourceIds.includes(src.id)"
          keep-open
          @select="emit('toggle-source', src.id)"
        />
      </MdMenu>

      <span
        v-if="!hideSourceSelector && showBrowseView && browseCategories.length > 0"
        class="h-4 w-px shrink-0 bg-outline-variant/45"
        aria-hidden="true"
      />

      <!-- Back to Home when drilled into a home section with no category bar -->
      <MdButton
        v-if="showBrowseView && browseCategories.length === 0 && activeCategoryId !== null"
        variant="text"
        size="sm"
        :icon="LuArrowLeft"
        @click="emit('select-category', null)"
      >
        {{ t('common.back') }}
      </MdButton>

      <!-- Single-row Horizontally Scrollable Explore Categories -->
      <div
        v-if="showBrowseView && browseCategories.length > 0"
        role="group"
        :aria-label="categoriesAriaLabel"
        class="no-scrollbar flex min-w-0 flex-1 flex-nowrap items-center gap-1.5 overflow-x-auto overflow-y-hidden py-0.5"
      >
        <MdChip
          class="shrink-0"
          variant="filter"
          :icon="homeSections.length > 0 || showHomeView ? LuSparkles : LuCompass"
          :label="allCategoriesLabel"
          :selected="activeCategoryId === null"
          hide-check
          @click="emit('select-category', null)"
        />
        <MdChip
          v-for="cat in browseCategories"
          :key="cat.id"
          class="shrink-0"
          variant="filter"
          :label="cat.name"
          :selected="activeCategoryId === cat.id"
          hide-check
          @click="emit('select-category', cat.id)"
        />
      </div>

      <MdChip
        v-if="filtersSchema.length > 0"
        class="ml-auto shrink-0"
        variant="filter"
        :icon="LuSlidersHorizontal"
        :label="
          activeFilterCount > 0
            ? t('onlineSearch.filtersActiveCount', { count: activeFilterCount })
            : t('onlineSearch.filtersBtn')
        "
        :selected="filtersPanelOpen || activeFilterCount > 0"
        hide-check
        @click="filtersPanelOpen = !filtersPanelOpen"
      />
    </div>

    <!-- Declarative Search Filters Drawer (`select` / `sort` / tri-state `check`) -->
    <div
      v-if="filtersSchema.length > 0 && filtersPanelOpen"
      data-plugin-filters-panel
      class="flex flex-col gap-3 rounded-corner-lg bg-surface-container px-4 py-3.5"
    >
      <div class="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
        <div
          v-for="field in filtersSchema"
          :key="field.key"
          class="flex flex-col gap-1.5"
        >
          <span class="text-label-medium text-on-surface-variant">{{ field.label }}</span>

          <!-- Select Filter -->
          <MdSelect
            v-if="field.type === 'select'"
            :model-value="String(filterValues[field.key] ?? '')"
            :options="filterSelectOptions(field)"
            size="sm"
            @update:model-value="emit('update-filter', field.key, $event)"
          />

          <!-- Sort Filter (+ optional ascending/descending toggle) -->
          <div v-else-if="field.type === 'sort'" class="flex items-center gap-1.5">
            <div class="min-w-0 flex-1">
              <MdSelect
                :model-value="getSortState(field).value"
                :options="filterSelectOptions(field)"
                size="sm"
                @update:model-value="handleSortOptionSelect(field, String($event))"
              />
            </div>
            <MdButton
              v-if="field.can_ascend"
              size="sm"
              variant="tonal"
              :icon="getSortState(field).ascending ? LuArrowUpNarrowWide : LuArrowDownWideNarrow"
              @click="handleToggleSortAscend(field)"
            >
              {{
                getSortState(field).ascending
                  ? t('onlineSearch.sortAsc')
                  : t('onlineSearch.sortDesc')
              }}
            </MdButton>
          </div>

          <!-- Tri-state Check Filter (multi-option or single toggle) -->
          <div
            v-else-if="field.type === 'check' && field.options && field.options.length > 0"
            class="flex flex-wrap items-center gap-1.5"
          >
            <button
              v-for="opt in field.options"
              :key="opt.value"
              type="button"
              class="md-chip md-state text-xs"
              :class="
                getCheckOptionState(field, opt.value) === 'include'
                  ? 'md-chip-selected'
                  : getCheckOptionState(field, opt.value) === 'exclude'
                    ? 'bg-error-container text-on-error-container'
                    : 'border-transparent bg-surface-container-high text-on-surface-variant'
              "
              @click="cycleCheckOption(field, opt.value)"
            >
              <LuCheck
                v-if="getCheckOptionState(field, opt.value) === 'include'"
                class="h-3.5 w-3.5"
              />
              <LuX
                v-else-if="getCheckOptionState(field, opt.value) === 'exclude'"
                class="h-3.5 w-3.5"
              />
              <span>{{ opt.label }}</span>
            </button>
          </div>

          <div v-else-if="field.type === 'check'" class="flex items-center">
            <button
              type="button"
              class="md-chip md-state text-xs"
              :class="
                getSingleCheckState(field) === 'include'
                  ? 'md-chip-selected'
                  : getSingleCheckState(field) === 'exclude'
                    ? 'bg-error-container text-on-error-container'
                    : 'border-transparent bg-surface-container-high text-on-surface-variant'
              "
              @click="cycleSingleCheck(field)"
            >
              <LuCheck v-if="getSingleCheckState(field) === 'include'" class="h-3.5 w-3.5" />
              <LuX v-else-if="getSingleCheckState(field) === 'exclude'" class="h-3.5 w-3.5" />
              <span>{{ field.label }}</span>
            </button>
          </div>
        </div>
      </div>

      <div class="flex items-center justify-end gap-2">
        <MdButton
          v-if="activeFilterCount > 0"
          size="sm"
          variant="text"
          @click="emit('reset-filters')"
        >
          {{ t('onlineSearch.resetFiltersBtn') }}
        </MdButton>
        <MdButton
          size="sm"
          variant="filled"
          :icon="LuSearch"
          :loading="searching"
          @click="emit('apply-filters')"
        >
          {{ t('onlineSearch.applyFiltersBtn') }}
        </MdButton>
      </div>
    </div>

    <!-- Search Toasts & Per-Source Search Errors (T2-F13-05: partial results + error notice) -->
    <div v-if="searchToasts.length > 0 || searchErrors.length > 0" class="space-y-2">
      <div
        v-for="(toast, idx) in searchToasts"
        :key="`toast-${idx}`"
        class="text-body-small rounded-corner-md bg-surface-container px-3.5 py-2 text-on-surface-variant"
      >
        {{ toast }}
      </div>

      <div
        v-for="err in searchErrors"
        :key="err.source_id"
        role="alert"
        class="flex flex-wrap items-center justify-between gap-2 rounded-corner-md bg-error-container/80 px-3.5 py-2.5 text-on-error-container"
      >
        <div class="flex min-w-0 flex-1 items-start gap-2">
          <LuAlertCircle class="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
          <span class="text-body-small min-w-0 flex-1 break-words">
            {{ formatSourceSearchError(err) }}
          </span>
        </div>
        <div class="flex shrink-0 items-center gap-1.5">
          <MdButton
            v-if="findSourceById(err.source_id)"
            size="sm"
            variant="tonal"
            :icon="LuKeyRound"
            @click="openSourceLogin(findSourceById(err.source_id))"
          >
            {{ t('onlineSearch.loginSourceBtn') }}
          </MdButton>
          <MdButton
            v-if="hasFatalSearchError"
            variant="tonal"
            :icon="LuRefreshCw"
            @click="emit('retry-search')"
          >
            {{ t('remote.retryBtn') }}
          </MdButton>
        </div>
      </div>
    </div>

    <!-- Browse Error Banner (hides empty state) -->
    <div v-if="showBrowseView && browseError" class="space-y-2">
      <MediaErrorState
        compact
        :message="browseError"
        :retrying="browsing"
        @retry="emit('retry-browse')"
      />
      <div v-if="primaryAuthSource" class="flex justify-center">
        <MdButton
          size="sm"
          variant="tonal"
          :icon="LuKeyRound"
          @click="openSourceLogin(primaryAuthSource)"
        >
          {{ t('onlineSearch.loginNamedSourceBtn', { name: primaryAuthSource.name }) }}
        </MdButton>
      </div>
    </div>

    <!-- Empty Enabled Sources Guidance (T2-F13-01: includes 来源/source, hidden on error) -->
    <MdEmptyState
      v-if="hasNoEnabledSources"
      :icon="LuGlobe"
      :title="noSourcesTitle"
      :description="noSourcesDescription"
    >
      <template v-if="resolvedIsAdmin" #action>
        <MdButton variant="tonal" :icon="LuSettings2" :to="resolvedSettingsTo">
          {{ manageSourcesLabel }}
        </MdButton>
      </template>
    </MdEmptyState>

    <!-- Primary Loading Skeleton (delayed to avoid flash on fast navigations) -->
    <div v-else-if="isLoadingContent" :class="gridClass" aria-busy="true">
      <template v-if="showSkeleton">
        <MdSkeleton
          v-for="idx in skeletonCount"
          :key="`online-sk-${idx}`"
          variant="card"
          :aspect="resolvedAspect"
        />
      </template>
    </div>

    <!-- Empty Search Results (only when no search errors) -->
    <MdEmptyState
      v-else-if="showEmptySearch"
      compact
      :icon="LuSearch"
      :title="noSearchResultsTitle"
      :description="primaryAuthSource ? t('onlineSearch.emptyLoginHint') : undefined"
    >
      <template v-if="primaryAuthSource" #action>
        <MdButton
          variant="tonal"
          :icon="LuKeyRound"
          @click="openSourceLogin(primaryAuthSource)"
        >
          {{
            authCapableActiveSources.length === 1
              ? t('onlineSearch.loginNamedSourceBtn', { name: primaryAuthSource.name })
              : t('onlineSearch.loginSourceBtn')
          }}
        </MdButton>
      </template>
    </MdEmptyState>

    <!-- Idle State (when q is empty and source has no explore items) -->
    <template v-else-if="showIdleState">
      <slot name="idle">
        <MdEmptyState
          compact
          :icon="domainIcon"
          :title="resolvedIdleHint"
          :description="
            showBrowseView && primaryAuthSource ? t('onlineSearch.emptyLoginHint') : undefined
          "
        >
          <template v-if="primaryAuthSource" #action>
            <MdButton
              variant="tonal"
              :icon="LuKeyRound"
              @click="openSourceLogin(primaryAuthSource)"
            >
              {{
                authCapableActiveSources.length === 1
                  ? t('onlineSearch.loginNamedSourceBtn', { name: primaryAuthSource.name })
                  : t('onlineSearch.loginSourceBtn')
              }}
            </MdButton>
          </template>
        </MdEmptyState>
      </slot>
    </template>

    <!-- Componentized Multi-Section Discovery Home (`getHome`: banner / scroller / list) -->
    <div
      v-else-if="!hasFatalBrowseError && showHomeView && homeSections.length > 0"
      data-plugin-home-sections
      class="flex flex-col gap-6"
    >
      <section
        v-for="sec in homeSections"
        :key="sec.id"
        class="flex flex-col gap-2.5"
      >
        <div class="flex items-center justify-between gap-2">
          <div class="min-w-0">
            <h3 class="text-title-medium truncate text-on-surface">{{ sec.title }}</h3>
            <p v-if="sec.subtitle" class="text-body-small truncate text-on-surface-variant">
              {{ sec.subtitle }}
            </p>
          </div>
          <MdButton
            v-if="sec.moreCategoryId"
            size="sm"
            variant="text"
            @click="emit('select-category', sec.moreCategoryId)"
          >
            <span>{{ t('onlineSearch.homeMoreBtn') }}</span>
            <LuChevronRight class="h-4 w-4" aria-hidden="true" />
          </MdButton>
        </div>

        <!-- Style 1: Banner Hero Cards (horizontal featured cards for poster/square; bounded landscape for video) -->
        <div
          v-if="sec.style === 'banner'"
          :class="
            resolvedAspect === 'video'
              ? 'no-scrollbar flex flex-nowrap gap-3 overflow-x-auto overflow-y-hidden py-1'
              : 'no-scrollbar grid snap-x snap-mandatory auto-cols-[84%] grid-flow-col gap-3 overflow-x-auto overflow-y-hidden py-1 sm:auto-cols-[46%] lg:auto-cols-[32%]'
          "
        >
          <div
            v-for="(item, idx) in sec.items"
            :key="`banner-${sec.id}-${itemKey(item, idx)}`"
            :class="resolvedAspect === 'video' ? 'w-64 shrink-0 sm:w-72' : 'snap-start'"
          >
            <MediaItemCard
              :item="item"
              :aspect="resolvedAspect"
              :layout="resolvedAspect === 'video' ? 'vertical' : 'horizontal'"
              :cover-style="resolvedCoverStyle"
              :show-source-badge="true"
              @select="emit('select-item', $event)"
            >
              <template v-if="$slots['card-menu']" #menu="{ close }">
                <slot name="card-menu" :item="item" :close="close" />
              </template>
            </MediaItemCard>
          </div>
        </div>

        <!-- Style 2: Compact List (single-column for music so 3-item sections stay strictly 3 rows × 1 track) -->
        <div
          v-else-if="sec.style === 'list'"
          :class="
            domain === 'music'
              ? 'grid grid-cols-1 gap-2'
              : 'grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-3'
          "
        >
          <component
            :is="item.to ? RouterLink : 'button'"
            v-for="(item, idx) in sec.items"
            :key="`list-${sec.id}-${itemKey(item, idx)}`"
            :to="item.to || undefined"
            :type="item.to ? undefined : 'button'"
            class="md-state flex items-center gap-3 rounded-corner-md bg-surface-container-low p-2.5 text-left transition-colors hover:bg-surface-container"
            @click="emit('select-item', item)"
          >
            <img
              v-if="item.cover"
              :src="item.cover"
              alt=""
              loading="lazy"
              :class="[
                'shrink-0 rounded-corner-sm object-cover',
                resolvedAspect === 'square' ? 'h-12 w-12' : 'h-16 w-12',
              ]"
            />
            <div class="min-w-0 flex-1">
              <p class="text-title-small truncate text-on-surface">{{ item.title }}</p>
              <p v-if="item.subtitle" class="text-body-small truncate text-on-surface-variant">
                {{ item.subtitle }}
              </p>
              <p
                v-if="item.badge?.status"
                class="mt-0.5 truncate text-xs text-on-surface-variant/80"
              >
                {{ item.badge.status }}
              </p>
            </div>
          </component>
        </div>

        <!-- Style 3: Horizontal Scroller (default) -->
        <div
          v-else
          class="no-scrollbar flex flex-nowrap gap-3 overflow-x-auto overflow-y-hidden py-1"
        >
          <div
            v-for="(item, idx) in sec.items"
            :key="`scroller-${sec.id}-${itemKey(item, idx)}`"
            class="w-32 shrink-0 sm:w-36 md:w-40"
          >
            <MediaItemCard
              :item="item"
              :aspect="resolvedAspect"
              :cover-style="resolvedCoverStyle"
              :show-source-badge="true"
              @select="emit('select-item', $event)"
            >
              <template v-if="$slots['card-menu']" #menu="{ close }">
                <slot name="card-menu" :item="item" :close="close" />
              </template>
            </MediaItemCard>
          </div>
        </div>
      </section>
    </div>

    <!-- Results Area (hidden when fatal browse error or fatal search error) -->
    <template v-else-if="!hasFatalBrowseError && !hasFatalSearchError && resolvedItemCount > 0">
      <!-- Top Summary & Optional Batch Actions (e.g. Music Play All / Shuffle) -->
      <div
        v-if="slots['summary-actions']"
        class="flex flex-wrap items-center justify-between gap-2"
      >
        <span class="text-body-small tabular-nums text-on-surface-variant">
          {{ resultsSummaryText }}
        </span>
        <div class="flex flex-wrap items-center gap-2">
          <slot name="summary-actions" />
        </div>
      </div>

      <!-- Custom Results Slot or Default Borderless MD3 MediaItemCard Grid -->
      <slot name="results" :items="resolvedItems" :item-states="resolvedItemStates">
        <div :class="gridClass">
          <MediaItemCard
            v-for="(item, idx) in resolvedItems"
            :key="itemKey(item, idx)"
            :item="item"
            :aspect="resolvedAspect"
            :cover-style="resolvedCoverStyle"
            :show-source-badge="true"
            @select="emit('select-item', $event)"
          >
            <template v-if="$slots['card-menu']" #menu="{ close }">
              <slot name="card-menu" :item="item" :close="close" />
            </template>
          </MediaItemCard>
        </div>
      </slot>

      <PaginationBar
        mode="load-more"
        :has-more="hasMore"
        :loading="loadingMore"
        @load-more="emit('load-more')"
      />
    </template>

    <OnlineSourceLoginModal
      :open="loginTargetSource !== null"
      :domain-label="t(`app.domains.${domain}`)"
      :source="loginTargetSource"
      :run-plugin-auth="domainCrudApi.runPluginAuth"
      :update-plugin-settings="domainCrudApi.updatePluginSettings"
      :build-proxy-image-url="domainCrudApi.buildProxyImageUrl"
      @close="loginTargetSource = null"
      @updated="handleLoginModalUpdated"
    />
  </div>
</template>
