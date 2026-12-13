<script setup lang="ts">
import { computed, inject, nextTick, ref, useSlots, type Component } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import {
  LuLayoutGrid,
  LuList,
  LuMoreVertical,
  LuRefreshCw,
  LuSearch,
  LuSlidersHorizontal,
  LuUpload,
  LuX,
} from 'vue-icons-plus/lu'
import {
  Badge,
  Button,
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
  Input,
  EmptyState,
  PullRefreshIndicator,
  Sheet,
  SheetContent,
  SheetFooter,
  SheetHeader,
  SheetTitle,
  Skeleton,
} from '@/components/ui'
import ScrollStrip from '@/components/ui/ScrollStrip.vue'
import { usePullToRefresh } from '@/composables/usePullToRefresh'
import { useDelayedLoading } from '@/composables/useDelayedLoading'
import { WORKSPACE_TOP_BAR_ACTIONS_ID, WORKSPACE_TOP_BAR_HOST_KEY } from '@/layouts/topBarHost'
import { useSourceFilter, type SourceScope } from '@/sources'
import { useAuthStore } from '@/stores/auth'
import { UPLOAD_EXTENSIONS_BY_KIND, useUploadStore } from '@/stores/uploads'
import type { MediaKind } from '@/types/api'
import MediaErrorState from './MediaErrorState.vue'
import {
  aspectClassFor,
  aspectStyleFor,
  mediaGridClassFor,
  resolveDomainAspect,
  resolveDomainIcon,
  useLibraryViewMode,
  type LibraryViewMode,
  type MediaItemCardAspect,
} from './mediaLayout'
import PaginationBar, { type PaginationMode } from './PaginationBar.vue'
import SourceScopeBar from './SourceScopeBar.vue'

const props = withDefaults(
  defineProps<{
    domain: MediaKind
    title?: string
    count?: number | null
    /** Controlled source scope. Omit to let SourceScopeBar sync URL (`scope=online`) automatically. */
    scope?: SourceScope
    syncScopeUrl?: boolean
    /** Always visible by default in both local and online scopes (E2E §2.2). */
    showScopeBar?: boolean
    showRemoteScope?: boolean
    /** Whether the current user can upload files in local scope (defaults to `authStore.isAdmin`). */
    canUpload?: boolean
    /** Show the built-in local-scope upload button. Defaults to `true`. */
    showUpload?: boolean
    offerUploadWhenEmpty?: boolean
    /** Show refresh action inside the unified actions menu. */
    showRefresh?: boolean
    refreshing?: boolean
    /** Show grid/list view switcher inside the unified actions menu. Defaults to `true`. */
    showViewMode?: boolean
    /** Controlled view mode; omit to sync automatically via `useLibraryViewMode(domain)`. */
    viewMode?: LibraryViewMode
    /** Single `main input[type="search"]` query value. */
    searchQuery?: string
    searchPlaceholder?: string
    showSearch?: boolean
    loading?: boolean
    skeletonCount?: number
    skeletonAspect?: MediaItemCardAspect
    skeletonMode?: 'grid' | 'list'
    /** Explicit error state (hides empty state when set). */
    error?: string | null
    empty?: boolean
    emptyTitle?: string
    emptyDescription?: string
    emptyIcon?: Component
    page?: number
    pageSize?: number
    total?: number | null
    totalPages?: number | null
    hasMore?: boolean
    paginationMode?: PaginationMode
    loadingMore?: boolean
    filterSheetOpen?: boolean
    filterSheetTitle?: string
    activeFilterCount?: number
    maxWidthClass?: string
  }>(),
  {
    title: '',
    count: null,
    scope: undefined,
    syncScopeUrl: undefined,
    showScopeBar: false,
    showRemoteScope: undefined,
    canUpload: undefined,
    showUpload: true,
    showRefresh: false,
    refreshing: false,
    showViewMode: true,
    viewMode: undefined,
    searchQuery: '',
    searchPlaceholder: '',
    showSearch: true,
    loading: false,
    skeletonCount: 12,
    skeletonAspect: undefined,
    skeletonMode: undefined,
    error: null,
    empty: false,
    emptyTitle: '',
    emptyDescription: '',
    emptyIcon: undefined,
    page: 1,
    pageSize: 24,
    total: null,
    totalPages: null,
    hasMore: false,
    paginationMode: 'pages',
    loadingMore: false,
    filterSheetOpen: false,
    filterSheetTitle: '',
    activeFilterCount: 0,
    maxWidthClass: 'max-w-7xl',
  },
)

const emit = defineEmits<{
  'update:scope': [scope: SourceScope]
  'scope-change': [scope: SourceScope]
  'update:searchQuery': [query: string]
  'search-submit': [query: string]
  'search-clear': []
  'update:page': [page: number]
  'load-more': []
  retry: []
  refresh: []
  'update:filterSheetOpen': [open: boolean]
  'update:viewMode': [mode: LibraryViewMode]
  'reset-filters': []
  upload: []
}>()

const slots = useSlots()
const { t } = useI18n()
const router = useRouter()
const hasTopBarHost = inject(WORKSPACE_TOP_BAR_HOST_KEY, false)
const authStore = useAuthStore()
const uploadStore = useUploadStore()
const fallbackSourceFilter = useSourceFilter(() => props.domain, { autoLoad: false })
const storedViewMode = useLibraryViewMode(() => props.domain)
const uploadInputRef = ref<HTMLInputElement | null>(null)

const effectiveViewMode = computed<LibraryViewMode>(() => props.viewMode ?? storedViewMode.value)
const effectiveSkeletonMode = computed<'grid' | 'list'>(
  () => props.skeletonMode ?? (effectiveViewMode.value === 'list' ? 'list' : 'grid'),
)

function selectViewMode(mode: LibraryViewMode): void {
  storedViewMode.value = mode
  emit('update:viewMode', mode)
}

const resolvedCanUpload = computed(() => props.canUpload ?? authStore.isAdmin)
const resolvedScope = computed<SourceScope>(
  () => props.scope ?? fallbackSourceFilter.filter.value.scope,
)
const showLocalUploadBtn = computed(
  () => props.showUpload && resolvedCanUpload.value && resolvedScope.value === 'local',
)
const acceptedUploadExts = computed(() =>
  UPLOAD_EXTENSIONS_BY_KIND[props.domain].map((ext) => `.${ext}`).join(','),
)

const resolvedAspect = computed<MediaItemCardAspect>(() =>
  resolveDomainAspect(props.domain, props.skeletonAspect),
)

const domainIcon = computed<Component>(() => resolveDomainIcon(props.domain, props.emptyIcon))

const resolvedTitle = computed(() => {
  if (props.title) return props.title
  return t('domainUi.domainResourcesTitle', { domain: t(`app.domains.${props.domain}`) })
})

const resolvedSearchPlaceholder = computed(() => {
  if (props.searchPlaceholder) return props.searchPlaceholder
  switch (props.domain) {
    case 'comic':
      return t('common.searchComic')
    case 'music':
      return t('common.searchMusic')
    case 'video':
      return t('common.searchVideo')
    case 'book':
    default:
      return t('common.searchBook')
  }
})

const resolvedEmptyTitle = computed(() => props.emptyTitle || t('common.noResults'))

const resolvedFilterSheetTitle = computed(
  () => props.filterSheetTitle || t('common.filters'),
)

const resetLabel = computed(() => t('common.reset'))
const doneLabel = computed(() => t('common.done'))

const hasFilterSheet = computed(() => Boolean(slots['filter-sheet']))
const hasActionsMenuExtra = computed(() => Boolean(slots['actions-menu-extra']))
const hasActionsMenu = computed(
  () =>
    hasFilterSheet.value ||
    hasActionsMenuExtra.value ||
    props.showRefresh ||
    showLocalUploadBtn.value ||
    props.showViewMode,
)

const skeletonGridClass = computed(() => mediaGridClassFor(resolvedAspect.value))

const rootRef = ref<HTMLElement | null>(null)
const showSkeleton = useDelayedLoading(() => props.loading)
const searchOpen = ref(false)
const searchFieldRef = ref<InstanceType<typeof Input> | null>(null)

const ptrEnabled = computed(() => props.showRefresh && resolvedScope.value !== 'online')
const ptrRefreshing = computed(() => props.refreshing)
const ptr = usePullToRefresh(
  rootRef,
  ptrRefreshing,
  () => emit('refresh'),
  { enabled: ptrEnabled },
)
const isSearchExpanded = computed(
  () => searchOpen.value || props.searchQuery.trim().length > 0,
)

function openSearch(): void {
  searchOpen.value = true
  void nextTick(() => {
    searchFieldRef.value?.focus()
  })
}

function closeSearch(): void {
  searchOpen.value = false
}

function toggleSearch(): void {
  if (resolvedScope.value === 'local') {
    const q = props.searchQuery.trim()
    void router.push({
      path: `/${props.domain}/search`,
      query: q ? { q } : {},
    })
    return
  }
  if (isSearchExpanded.value && !props.searchQuery.trim()) {
    searchOpen.value = false
  } else {
    openSearch()
  }
}

function handleScopeUpdate(next: SourceScope): void {
  if (!props.searchQuery.trim()) {
    searchOpen.value = false
  }
  emit('update:scope', next)
  emit('scope-change', next)
}

function handleSearchSubmit(): void {
  emit('search-submit', props.searchQuery)
}

function handleSearchClear(): void {
  searchOpen.value = false
  emit('update:searchQuery', '')
  emit('search-clear')
  emit('search-submit', '')
}

function triggerUpload(): void {
  if (!resolvedCanUpload.value) return
  uploadInputRef.value?.click()
}

function onUploadFilesChange(ev: Event): void {
  const input = ev.target
  if (!(input instanceof HTMLInputElement)) return
  if (input.files && input.files.length > 0) {
    uploadStore.enqueueFiles(input.files)
    emit('upload')
  }
  input.value = ''
}

defineExpose({
  triggerUpload,
})
</script>

<template>
  <div
    ref="rootRef"
    class="mx-auto w-full"
    :class="maxWidthClass"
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
    <div class="flex flex-col gap-3 sm:gap-3.5">
    <!-- Top Header Actions -->
    <Teleport v-if="hasTopBarHost" :to="`#${WORKSPACE_TOP_BAR_ACTIONS_ID}`" defer>
      <Button
        v-if="showSearch && resolvedScope !== 'online'"
        size="icon-sm"
        :variant="isSearchExpanded ? 'secondary' : 'ghost'"
        :aria-label="resolvedSearchPlaceholder"
        :title="resolvedSearchPlaceholder"
        @click="toggleSearch"
      >
        <LuSearch class="size-4" />
      </Button>
      <Button
        v-else-if="showSearch"
        class="sm:hidden"
        size="icon-sm"
        :variant="isSearchExpanded ? 'secondary' : 'ghost'"
        :aria-label="resolvedSearchPlaceholder"
        @click="toggleSearch"
      >
        <LuSearch class="size-4" />
      </Button>

      <slot name="toolbar-trailing" />

      <span v-if="hasActionsMenu" class="relative inline-flex">
        <DropdownMenu>
          <DropdownMenuTrigger as-child>
            <Button
              size="icon-sm"
              :variant="activeFilterCount > 0 ? 'secondary' : 'ghost'"
              :loading="refreshing"
              :aria-label="t('common.moreActions')"
              :title="t('common.moreActions')"
            >
              <LuMoreVertical v-if="!refreshing" class="size-4" />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" class="w-auto min-w-36">
            <slot name="actions-menu-extra" />
            <DropdownMenuSeparator v-if="hasActionsMenuExtra && (hasFilterSheet || showRefresh || showLocalUploadBtn)" />
            <DropdownMenuItem
              v-if="hasFilterSheet"
              @select="emit('update:filterSheetOpen', !filterSheetOpen)"
            >
              <LuSlidersHorizontal class="size-4 text-muted-foreground" />
              <span class="flex-1">{{ t('common.filter') }}</span>
              <Badge v-if="activeFilterCount > 0" variant="secondary" class="px-1.5 py-0 text-[10px]">
                {{ activeFilterCount }}
              </Badge>
            </DropdownMenuItem>
            <DropdownMenuItem
              v-if="showRefresh"
              :disabled="refreshing"
              @select="emit('refresh')"
            >
              <LuRefreshCw class="size-4 text-muted-foreground" />
              <span>{{ t('common.refresh') }}</span>
            </DropdownMenuItem>
            <DropdownMenuItem
              v-if="showLocalUploadBtn"
              @select="triggerUpload"
            >
              <LuUpload class="size-4 text-muted-foreground" />
              <span>{{ t('common.upload') }}</span>
            </DropdownMenuItem>

            <template v-if="showViewMode">
              <DropdownMenuSeparator v-if="hasFilterSheet || showRefresh || showLocalUploadBtn" />
              <DropdownMenuLabel>{{ t('domainUi.viewMode') }}</DropdownMenuLabel>
              <DropdownMenuCheckboxItem
                :model-value="effectiveViewMode === 'grid'"
                @update:model-value="selectViewMode('grid')"
              >
                <LuLayoutGrid class="size-4 text-muted-foreground" />
                <span>{{ t('domainUi.viewGrid') }}</span>
              </DropdownMenuCheckboxItem>
              <DropdownMenuCheckboxItem
                :model-value="effectiveViewMode === 'list'"
                @update:model-value="selectViewMode('list')"
              >
                <LuList class="size-4 text-muted-foreground" />
                <span>{{ t('domainUi.viewList') }}</span>
              </DropdownMenuCheckboxItem>
            </template>
          </DropdownMenuContent>
        </DropdownMenu>
        <span
          v-if="activeFilterCount > 0"
          class="pointer-events-none absolute -top-0.5 -right-0.5 flex size-4 items-center justify-center rounded-full bg-primary text-[10px] font-medium text-primary-foreground"
        >
          {{ activeFilterCount > 9 ? '9+' : activeFilterCount }}
        </span>
      </span>
    </Teleport>

    <!-- Fallback Header when rendered standalone outside WorkspaceLayout -->
    <header
      v-if="!hasTopBarHost"
      class="flex flex-wrap items-center justify-between gap-2"
    >
      <div class="flex min-w-0 items-baseline gap-2">
        <h1 class="truncate text-lg font-semibold text-foreground">
          {{ resolvedTitle }}
        </h1>
        <span
          v-if="count !== null && count !== undefined"
          class="shrink-0 text-xs tabular-nums text-muted-foreground"
        >
          {{ count }}
        </span>
      </div>
      <div class="flex items-center gap-1.5">
        <slot name="header-leading" />
        <Button
          v-if="showSearch"
          variant="ghost"
          size="icon-sm"
          :aria-label="resolvedSearchPlaceholder"
          @click="toggleSearch"
        >
          <LuSearch class="size-4" />
        </Button>
        <slot name="toolbar-trailing" />
        <span v-if="hasActionsMenu" class="relative inline-flex">
          <DropdownMenu>
            <DropdownMenuTrigger as-child>
              <Button
                size="icon-sm"
                :variant="activeFilterCount > 0 ? 'secondary' : 'ghost'"
                :loading="refreshing"
                :aria-label="t('common.moreActions')"
              >
                <LuMoreVertical v-if="!refreshing" class="size-4" />
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" class="w-auto min-w-36">
              <slot name="actions-menu-extra" />
              <DropdownMenuSeparator v-if="hasActionsMenuExtra && (hasFilterSheet || showRefresh || showLocalUploadBtn)" />
              <DropdownMenuItem
                v-if="hasFilterSheet"
                @select="emit('update:filterSheetOpen', !filterSheetOpen)"
              >
                <LuSlidersHorizontal class="size-4 text-muted-foreground" />
                <span class="flex-1">{{ t('common.filter') }}</span>
                <Badge v-if="activeFilterCount > 0" variant="secondary" class="px-1.5 py-0 text-[10px]">
                  {{ activeFilterCount }}
                </Badge>
              </DropdownMenuItem>
              <DropdownMenuItem v-if="showRefresh" :disabled="refreshing" @select="emit('refresh')">
                <LuRefreshCw class="size-4 text-muted-foreground" />
                <span>{{ t('common.refresh') }}</span>
              </DropdownMenuItem>
              <DropdownMenuItem v-if="showLocalUploadBtn" @select="triggerUpload">
                <LuUpload class="size-4 text-muted-foreground" />
                <span>{{ t('common.upload') }}</span>
              </DropdownMenuItem>
              <template v-if="showViewMode">
                <DropdownMenuSeparator v-if="hasFilterSheet || showRefresh || showLocalUploadBtn" />
                <DropdownMenuLabel>{{ t('domainUi.viewMode') }}</DropdownMenuLabel>
                <DropdownMenuCheckboxItem
                  :model-value="effectiveViewMode === 'grid'"
                  @update:model-value="selectViewMode('grid')"
                >
                  <LuLayoutGrid class="size-4 text-muted-foreground" />
                  <span>{{ t('domainUi.viewGrid') }}</span>
                </DropdownMenuCheckboxItem>
                <DropdownMenuCheckboxItem
                  :model-value="effectiveViewMode === 'list'"
                  @update:model-value="selectViewMode('list')"
                >
                  <LuList class="size-4 text-muted-foreground" />
                  <span>{{ t('domainUi.viewList') }}</span>
                </DropdownMenuCheckboxItem>
              </template>
            </DropdownMenuContent>
          </DropdownMenu>
          <span
            v-if="activeFilterCount > 0"
            class="pointer-events-none absolute -top-0.5 -right-0.5 flex size-4 items-center justify-center rounded-full bg-primary text-[10px] font-medium text-primary-foreground"
          >
            {{ activeFilterCount > 9 ? '9+' : activeFilterCount }}
          </span>
        </span>
        <slot name="header-trailing" />
      </div>
    </header>

    <!-- Primary Scope Tabs + Online Search -->
    <div
      v-if="showScopeBar || (showSearch && resolvedScope === 'online')"
      class="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between sm:gap-4 sm:border-b sm:border-border"
    >
      <SourceScopeBar
        v-if="showScopeBar"
        mode="tabs"
        class="w-full sm:w-auto sm:[&>[role=tablist]]:border-b-0"
        :model-value="scope"
        :domain="domain"
        :sync-url="syncScopeUrl"
        :show-remote="showRemoteScope"
        @update:model-value="handleScopeUpdate"
      />

      <form
        v-if="showSearch && resolvedScope === 'online'"
        class="items-center gap-1.5 sm:ml-auto sm:block sm:w-64 sm:pb-1.5 md:w-72 lg:w-80"
        :class="isSearchExpanded ? 'flex w-full' : 'hidden sm:block'"
        @submit.prevent="handleSearchSubmit"
        @keydown.esc="!searchQuery.trim() && isSearchExpanded ? closeSearch() : undefined"
      >
        <div class="relative min-w-0 flex-1">
          <Input
            ref="searchFieldRef"
            :model-value="searchQuery"
            type="search"
            class="h-8 pr-8"
            :placeholder="resolvedSearchPlaceholder"
            @update:model-value="emit('update:searchQuery', $event)"
          />
          <button
            v-if="searchQuery"
            type="button"
            class="absolute top-1/2 right-2 -translate-y-1/2 rounded-sm p-0.5 text-muted-foreground hover:text-foreground cursor-pointer"
            :aria-label="t('common.clear')"
            @click="handleSearchClear"
          >
            <LuX class="size-3.5" />
          </button>
        </div>
        <Button
          v-if="isSearchExpanded && !searchQuery.trim()"
          variant="ghost"
          size="icon-sm"
          class="shrink-0 sm:hidden"
          :aria-label="t('common.close')"
          @click="closeSearch"
        >
          <LuX class="size-4" />
        </Button>
      </form>
    </div>

    <!-- Active Filter Chips -->
    <ScrollStrip v-if="$slots['toolbar-chips']" class="items-center gap-1.5 empty:hidden">
      <slot name="toolbar-chips" />
    </ScrollStrip>

    <!-- On-Demand Collapsible Search Bar for Personal Scope -->
    <form
      v-if="showSearch && resolvedScope !== 'online' && isSearchExpanded"
      class="flex items-center gap-1.5 sm:max-w-md"
      @submit.prevent="handleSearchSubmit"
      @keydown.esc="!searchQuery.trim() ? closeSearch() : undefined"
    >
      <div class="relative min-w-0 flex-1">
        <Input
          ref="searchFieldRef"
          :model-value="searchQuery"
          type="search"
          enterkeyhint="search"
          class="h-11 pr-10 text-base sm:h-9 sm:text-sm [&::-webkit-search-cancel-button]:hidden"
          :placeholder="resolvedSearchPlaceholder"
          @update:model-value="emit('update:searchQuery', $event)"
        />
        <button
          v-if="searchQuery"
          type="button"
          class="absolute top-1/2 right-1 flex size-9 -translate-y-1/2 cursor-pointer items-center justify-center rounded-sm text-muted-foreground hover:text-foreground"
          :aria-label="t('common.clear')"
          @click="handleSearchClear"
        >
          <LuX class="size-3.5" />
        </button>
      </div>
      <Button
        v-if="!searchQuery.trim()"
        variant="ghost"
        size="icon-sm"
        class="shrink-0"
        :aria-label="t('common.close')"
        @click="closeSearch"
      >
        <LuX class="size-4" />
      </Button>
    </form>

    <slot name="selection-bar" />
    <slot name="subheader" />

    <MediaErrorState
      v-if="error"
      :message="error"
      :retrying="loading"
      @retry="emit('retry')"
    />

    <div v-else-if="loading" aria-busy="true">
      <template v-if="showSkeleton">
        <div v-if="effectiveSkeletonMode === 'list'" class="flex flex-col gap-2.5">
          <Skeleton
            v-for="idx in Math.min(skeletonCount, 10)"
            :key="`list-sk-${idx}`"
            class="h-14 w-full rounded-lg"
          />
        </div>
        <div v-else :class="skeletonGridClass">
          <div
            v-for="idx in skeletonCount"
            :key="`grid-sk-${idx}`"
            class="flex flex-col gap-2"
          >
            <Skeleton
              class="w-full rounded-lg"
              :class="aspectClassFor(resolvedAspect)"
              :style="aspectStyleFor(resolvedAspect)"
            />
            <Skeleton class="h-4 w-3/4" />
          </div>
        </div>
      </template>
    </div>

    <EmptyState
      v-else-if="empty"
      :icon="domainIcon"
      :title="resolvedEmptyTitle"
      :description="emptyDescription"
    >
      <template v-if="$slots['empty-actions'] || (offerUploadWhenEmpty && showLocalUploadBtn)" #action>
        <Button v-if="offerUploadWhenEmpty && showLocalUploadBtn" @click="triggerUpload">
          <LuUpload class="size-4" aria-hidden="true" />
          {{ t('common.upload') }}
        </Button>
        <slot name="empty-actions" />
      </template>
    </EmptyState>

    <template v-else>
      <slot />

      <PaginationBar
        :page="page"
        :page-size="pageSize"
        :total="total"
        :total-pages="totalPages"
        :has-more="hasMore"
        :mode="paginationMode"
        :loading="loadingMore"
        @update:page="emit('update:page', $event)"
        @load-more="emit('load-more')"
      />
    </template>

    </div>

    <!-- Responsive Filter Sheet -->
    <Sheet
      v-if="hasFilterSheet"
      :open="filterSheetOpen"
      @update:open="(val) => emit('update:filterSheetOpen', val)"
    >
      <SheetContent side="responsive" class="sm:max-w-sm p-0">
        <SheetHeader>
          <SheetTitle>{{ resolvedFilterSheetTitle }}</SheetTitle>
        </SheetHeader>
        <div class="flex-1 overflow-y-auto p-5">
          <slot name="filter-sheet" />
        </div>
        <SheetFooter>
          <slot name="filter-sheet-footer">
            <Button
              v-if="activeFilterCount > 0"
              variant="ghost"
              size="sm"
              @click="emit('reset-filters')"
            >
              {{ resetLabel }}
            </Button>
            <Button size="sm" @click="emit('update:filterSheetOpen', false)">
              {{ doneLabel }}
            </Button>
          </slot>
        </SheetFooter>
      </SheetContent>
    </Sheet>

    <input
      v-if="showLocalUploadBtn"
      ref="uploadInputRef"
      type="file"
      multiple
      :accept="acceptedUploadExts"
      class="hidden"
      @change="onUploadFilesChange"
    />
  </div>
</template>
