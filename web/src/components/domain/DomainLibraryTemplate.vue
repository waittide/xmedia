<script setup lang="ts">
import { computed, inject, nextTick, ref, useSlots, type Component } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuMoreVertical,
  LuRefreshCw,
  LuSearch,
  LuSlidersHorizontal,
  LuUpload,
  LuX,
} from 'vue-icons-plus/lu'
import {
  MdBadge,
  MdButton,
  MdEmptyState,
  MdIconButton,
  MdMenu,
  MdMenuItem,
  MdSheet,
  MdSkeleton,
  MdTextField,
} from '@/components/ui'
import { useDelayedLoading } from '@/composables/useDelayedLoading'
import { WORKSPACE_TOP_BAR_ACTIONS_ID, WORKSPACE_TOP_BAR_HOST_KEY } from '@/layouts/topBarHost'
import { useSourceFilter, type SourceScope } from '@/sources'
import { useAuthStore } from '@/stores/auth'
import { UPLOAD_EXTENSIONS_BY_KIND, useUploadStore } from '@/stores/uploads'
import type { MediaKind } from '@/types/api'
import MediaErrorState from './MediaErrorState.vue'
import {
  mediaGridClassFor,
  resolveDomainAspect,
  resolveDomainIcon,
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
    /** Show refresh action (desktop TopAppBar icon; mobile folded into overflow menu). */
    showRefresh?: boolean
    refreshing?: boolean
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
    showScopeBar: true,
    showRemoteScope: undefined,
    canUpload: undefined,
    showUpload: true,
    showRefresh: false,
    refreshing: false,
    searchQuery: '',
    searchPlaceholder: '',
    showSearch: true,
    loading: false,
    skeletonCount: 12,
    skeletonAspect: undefined,
    skeletonMode: 'grid',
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
  'reset-filters': []
  upload: []
}>()

const slots = useSlots()
const { t } = useI18n()
const hasTopBarHost = inject(WORKSPACE_TOP_BAR_HOST_KEY, false)
const authStore = useAuthStore()
const uploadStore = useUploadStore()
const fallbackSourceFilter = useSourceFilter(() => props.domain, { autoLoad: false })
const uploadInputRef = ref<HTMLInputElement | null>(null)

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

const resolvedFilterLabel = computed(() => {
  const base = t('common.filter')
  return props.activeFilterCount > 0 ? `${base} (${props.activeFilterCount})` : base
})

const resolvedFilterSheetTitle = computed(
  () => props.filterSheetTitle || t('common.filters'),
)

const resetLabel = computed(() => t('common.reset'))
const doneLabel = computed(() => t('common.done'))

const hasFilterSheet = computed(() => Boolean(slots['filter-sheet']))

const skeletonGridClass = computed(() => mediaGridClassFor(resolvedAspect.value))

const showSkeleton = useDelayedLoading(() => props.loading)
const searchOpen = ref(false)
const searchFieldRef = ref<InstanceType<typeof MdTextField> | null>(null)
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
  <div class="mx-auto w-full space-y-3 sm:space-y-3.5" :class="maxWidthClass">
    <!-- Unified TopAppBar Actions across all viewports (Search, Filter/Sort, Trailing, Upload) -->
    <Teleport v-if="hasTopBarHost" :to="`#${WORKSPACE_TOP_BAR_ACTIONS_ID}`" defer>
      <MdIconButton
        v-if="showSearch && resolvedScope !== 'online'"
        size="sm"
        :variant="isSearchExpanded ? 'tonal' : 'standard'"
        :icon="LuSearch"
        :aria-label="resolvedSearchPlaceholder"
        :tooltip="resolvedSearchPlaceholder"
        @click="toggleSearch"
      />
      <MdIconButton
        v-else-if="showSearch"
        class="sm:hidden"
        size="sm"
        :variant="isSearchExpanded ? 'tonal' : 'standard'"
        :icon="LuSearch"
        :aria-label="resolvedSearchPlaceholder"
        @click="toggleSearch"
      />

      <span v-if="hasFilterSheet" class="relative inline-flex">
        <MdIconButton
          size="sm"
          :variant="activeFilterCount > 0 ? 'tonal' : 'standard'"
          :icon="LuSlidersHorizontal"
          :aria-label="resolvedFilterLabel"
          :tooltip="resolvedFilterLabel"
          @click="emit('update:filterSheetOpen', !filterSheetOpen)"
        />
        <MdBadge
          v-if="activeFilterCount > 0"
          :value="activeFilterCount"
          :max="9"
          tone="primary"
          class="pointer-events-none absolute -top-0.5 -right-0.5"
        />
      </span>

      <MdIconButton
        v-if="showRefresh"
        class="hidden sm:inline-flex"
        variant="standard"
        size="sm"
        :icon="LuRefreshCw"
        :loading="refreshing"
        :aria-label="t('common.refresh')"
        :tooltip="t('common.refresh')"
        @click="emit('refresh')"
      />

      <slot name="toolbar-trailing" />

      <MdButton
        v-if="showLocalUploadBtn"
        class="hidden sm:inline-flex"
        size="sm"
        variant="tonal"
        :icon="LuUpload"
        @click="triggerUpload"
      >
        {{ t('common.upload') }}
      </MdButton>

      <!-- Compact (<600px) Overflow Menu folding Refresh & Upload so title never collides -->
      <span v-if="showRefresh || showLocalUploadBtn" class="inline-flex sm:hidden">
        <MdMenu placement="bottom-end" :min-width="160" :aria-label="t('common.moreActions')">
          <template #trigger="{ toggle, triggerAttrs }">
            <MdIconButton
              v-bind="triggerAttrs"
              size="sm"
              variant="standard"
              :icon="LuMoreVertical"
              :loading="refreshing"
              :aria-label="t('common.moreActions')"
              @click="toggle"
            />
          </template>

          <MdMenuItem
            v-if="showRefresh"
            :icon="LuRefreshCw"
            :label="t('common.refresh')"
            :disabled="refreshing"
            @select="emit('refresh')"
          />
          <MdMenuItem
            v-if="showLocalUploadBtn"
            :icon="LuUpload"
            :label="t('common.upload')"
            @select="triggerUpload"
          />
        </MdMenu>
      </span>
    </Teleport>

    <!-- Fallback Header when rendered standalone outside WorkspaceLayout -->
    <header
      v-if="!hasTopBarHost"
      class="flex flex-wrap items-center justify-between gap-2"
    >
      <div class="flex min-w-0 items-baseline gap-2">
        <h1 class="text-title-large truncate text-on-surface">
          {{ resolvedTitle }}
        </h1>
        <span
          v-if="count !== null && count !== undefined"
          class="text-body-small shrink-0 tabular-nums text-on-surface-variant"
        >
          {{ count }}
        </span>
      </div>
      <div class="flex items-center gap-1.5">
        <slot name="header-leading" />
        <MdIconButton
          v-if="showSearch"
          size="sm"
          :icon="LuSearch"
          :aria-label="resolvedSearchPlaceholder"
          @click="toggleSearch"
        />
        <MdIconButton
          v-if="hasFilterSheet"
          size="sm"
          :icon="LuSlidersHorizontal"
          :aria-label="resolvedFilterLabel"
          @click="emit('update:filterSheetOpen', !filterSheetOpen)"
        />
        <slot name="toolbar-trailing" />
        <MdButton
          v-if="showLocalUploadBtn"
          size="sm"
          variant="tonal"
          :icon="LuUpload"
          @click="triggerUpload"
        >
          {{ t('common.upload') }}
        </MdButton>
        <slot name="header-trailing" />
      </div>
    </header>

    <!-- Single-Line Scope + View Chips / Online Search Bar -->
    <div
      v-if="showScopeBar || showSearch || $slots['toolbar-chips']"
      class="flex flex-col gap-2.5"
    >
      <div class="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between sm:gap-3">
        <div class="flex min-w-0 flex-col gap-2 sm:flex-1 sm:flex-row sm:items-center sm:gap-3">
          <SourceScopeBar
            v-if="showScopeBar"
            mode="segmented"
            size="sm"
            class="w-full sm:w-auto"
            full-width
            :model-value="scope"
            :domain="domain"
            :sync-url="syncScopeUrl"
            :show-remote="showRemoteScope"
            @update:model-value="handleScopeUpdate"
          />

          <span
            v-if="showScopeBar && $slots['toolbar-chips']"
            class="hidden h-4 w-px shrink-0 bg-outline-variant/45 sm:block"
            aria-hidden="true"
          />

          <div
            v-if="$slots['toolbar-chips']"
            class="no-scrollbar flex min-w-0 flex-1 flex-nowrap items-center gap-1.5 overflow-x-auto overflow-y-hidden py-0.5 sm:py-0"
          >
            <slot name="toolbar-chips" />
          </div>
        </div>

        <!-- Inline Capsule Search in Online Scope (>=600px always visible, <600px toggled via TopAppBar search icon) -->
        <form
          v-if="showSearch && resolvedScope === 'online'"
          class="items-center gap-1.5 sm:ml-auto sm:block sm:w-64 md:w-72 lg:w-80"
          :class="isSearchExpanded ? 'flex w-full' : 'hidden sm:block'"
          @submit.prevent="handleSearchSubmit"
          @keydown.esc="!searchQuery.trim() && isSearchExpanded ? closeSearch() : undefined"
        >
          <div class="min-w-0 flex-1">
            <MdTextField
              ref="searchFieldRef"
              :model-value="searchQuery"
              type="search"
              size="sm"
              clearable
              :placeholder="resolvedSearchPlaceholder"
              @update:model-value="emit('update:searchQuery', $event)"
              @clear="handleSearchClear"
            />
          </div>
          <MdIconButton
            v-if="isSearchExpanded && !searchQuery.trim()"
            class="shrink-0 sm:hidden"
            size="sm"
            :icon="LuX"
            :aria-label="t('common.close')"
            @click="closeSearch"
          />
        </form>
      </div>

      <!-- On-Demand Collapsible Search Bar for Personal / Remote Scopes -->
      <form
        v-if="showSearch && resolvedScope !== 'online' && isSearchExpanded"
        class="flex items-center gap-1.5 sm:max-w-md"
        @submit.prevent="handleSearchSubmit"
        @keydown.esc="!searchQuery.trim() ? closeSearch() : undefined"
      >
        <div class="min-w-0 flex-1">
          <MdTextField
            ref="searchFieldRef"
            :model-value="searchQuery"
            type="search"
            size="sm"
            clearable
            :placeholder="resolvedSearchPlaceholder"
            @update:model-value="emit('update:searchQuery', $event)"
            @clear="handleSearchClear"
          />
        </div>
        <MdIconButton
          v-if="!searchQuery.trim()"
          class="shrink-0"
          size="sm"
          :icon="LuX"
          :aria-label="t('common.close')"
          @click="closeSearch"
        />
      </form>
    </div>

    <!-- Optional contextual selection bar / subheader (e.g. collection or artist header) -->
    <slot name="selection-bar" />
    <slot name="subheader" />

    <!-- Primary content area (occupies >= 80% of above-the-fold height) -->
    <MediaErrorState
      v-if="error"
      :message="error"
      :retrying="loading"
      @retry="emit('retry')"
    />

    <div v-else-if="loading" aria-busy="true">
      <template v-if="showSkeleton">
        <div v-if="skeletonMode === 'list'" class="space-y-2.5">
          <MdSkeleton
            v-for="idx in Math.min(skeletonCount, 10)"
            :key="`list-sk-${idx}`"
            variant="rect"
            height="3.5rem"
          />
        </div>
        <div v-else :class="skeletonGridClass">
          <MdSkeleton
            v-for="idx in skeletonCount"
            :key="`grid-sk-${idx}`"
            variant="card"
            :aspect="resolvedAspect"
          />
        </div>
      </template>
    </div>

    <MdEmptyState
      v-else-if="empty"
      :icon="domainIcon"
      :title="resolvedEmptyTitle"
      :description="emptyDescription"
    >
      <template v-if="$slots['empty-actions']" #action>
        <slot name="empty-actions" />
      </template>
    </MdEmptyState>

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

    <!-- Responsive MD3 Filter Sheet (Side sheet >=600px / Bottom sheet <600px) -->
    <MdSheet
      v-if="hasFilterSheet"
      :open="filterSheetOpen"
      :title="resolvedFilterSheetTitle"
      size="sm"
      @close="emit('update:filterSheetOpen', false)"
    >
      <slot name="filter-sheet" />

      <template #footer>
        <slot name="filter-sheet-footer">
          <MdButton
            v-if="activeFilterCount > 0"
            variant="text"
            @click="emit('reset-filters')"
          >
            {{ resetLabel }}
          </MdButton>
          <MdButton variant="filled" @click="emit('update:filterSheetOpen', false)">
            {{ doneLabel }}
          </MdButton>
        </slot>
      </template>
    </MdSheet>

    <input
      v-if="resolvedCanUpload"
      ref="uploadInputRef"
      type="file"
      multiple
      :accept="acceptedUploadExts"
      class="hidden"
      @change="onUploadFilesChange"
    />
  </div>
</template>
