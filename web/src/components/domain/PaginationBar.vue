<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { LuChevronDown, LuChevronLeft, LuChevronRight } from 'vue-icons-plus/lu'
import { Button } from '@/components/ui'

export type PaginationMode = 'pages' | 'load-more'

const PRELOAD_ROOT_MARGIN_PX = 720
const MAX_CONSECUTIVE_AUTO_FILLS = 2

type PageToken = number | 'ellipsis-start' | 'ellipsis-end'

const props = withDefaults(
  defineProps<{
    page?: number
    pageSize?: number
    total?: number | null
    totalPages?: number | null
    hasMore?: boolean
    mode?: PaginationMode
    disabled?: boolean
    loading?: boolean
    showSummary?: boolean
    compact?: boolean
    loadMoreLabel?: string
  }>(),
  {
    page: 1,
    pageSize: 24,
    total: null,
    totalPages: null,
    hasMore: false,
    mode: 'pages',
    disabled: false,
    loading: false,
    showSummary: true,
    compact: false,
    loadMoreLabel: '',
  },
)

const emit = defineEmits<{
  'update:page': [page: number]
  change: [page: number]
  'load-more': []
}>()

const { t } = useI18n()

const currentPage = computed(() => Math.max(1, Math.floor(props.page || 1)))

const computedTotalPages = computed<number | null>(() => {
  if (props.totalPages !== null && props.totalPages !== undefined && props.totalPages >= 0) {
    return Math.max(1, Math.floor(props.totalPages))
  }
  if (props.total !== null && props.total !== undefined && props.total >= 0) {
    const size = Math.max(1, Math.floor(props.pageSize || 24))
    return Math.max(1, Math.ceil(props.total / size))
  }
  return null
})

const canPrev = computed(() => !props.disabled && !props.loading && currentPage.value > 1)
const canNext = computed(() => {
  if (props.disabled || props.loading) return false
  if (computedTotalPages.value !== null) {
    return currentPage.value < computedTotalPages.value
  }
  return props.hasMore
})

const shouldRender = computed(() => {
  if (props.mode === 'load-more') {
    return props.hasMore || props.loading
  }
  if (computedTotalPages.value !== null) {
    return computedTotalPages.value > 1
  }
  return currentPage.value > 1 || props.hasMore
})

const pageTokens = computed<PageToken[]>(() => {
  const total = computedTotalPages.value
  if (total === null || total <= 1) return []
  if (total <= 7) {
    return Array.from({ length: total }, (_, idx) => idx + 1)
  }

  const cur = Math.min(total, currentPage.value)
  const tokens: PageToken[] = [1]
  const start = Math.max(2, cur - 1)
  const end = Math.min(total - 1, cur + 1)

  if (start > 2) {
    tokens.push('ellipsis-start')
  }
  for (let p = start; p <= end; p += 1) {
    tokens.push(p)
  }
  if (end < total - 1) {
    tokens.push('ellipsis-end')
  }
  tokens.push(total)
  return tokens
})

const navLabel = computed(() => t('pagination.navLabel'))
const prevLabel = computed(() => t('pagination.prev'))
const nextLabel = computed(() => t('pagination.next'))
const resolvedLoadMoreLabel = computed(() => {
  if (props.loadMoreLabel) return props.loadMoreLabel
  return t('common.loadMore')
})

const summaryText = computed(() => {
  const totalPagesVal = computedTotalPages.value
  if (totalPagesVal !== null) {
    if (props.total !== null && props.total !== undefined) {
      return t('pagination.pageOfTotalWithItems', {
        page: currentPage.value,
        totalPages: totalPagesVal,
        total: props.total,
      })
    }
    return t('pagination.pageOfTotal', {
      page: currentPage.value,
      totalPages: totalPagesVal,
    })
  }
  return t('pagination.pageSingle', { page: currentPage.value })
})

function goToPage(nextPage: number): void {
  if (props.disabled || props.loading) return
  const clamped =
    computedTotalPages.value !== null
      ? Math.max(1, Math.min(computedTotalPages.value, Math.floor(nextPage)))
      : Math.max(1, Math.floor(nextPage))
  if (clamped === currentPage.value) return
  emit('update:page', clamped)
  emit('change', clamped)
}

const sentinelRef = ref<HTMLElement | null>(null)
let observer: IntersectionObserver | null = null
let observedScrollRoot: HTMLElement | Window | null = null
let scrollRafId: number | null = null
let autoFillTimer: ReturnType<typeof setTimeout> | null = null
let autoFillCount = 0
let lastAutoEmitAt = 0

function findNearestScrollParent(el: HTMLElement | null): HTMLElement | null {
  if (typeof window === 'undefined' || !el) return null
  let cur: HTMLElement | null = el.parentElement
  while (cur && cur !== document.body && cur !== document.documentElement) {
    const style = window.getComputedStyle(cur)
    const oy = style.overflowY
    if (oy === 'auto' || oy === 'scroll' || oy === 'overlay') {
      return cur
    }
    cur = cur.parentElement
  }
  return null
}

function isSentinelNearBottom(): boolean {
  const el = sentinelRef.value
  if (typeof window === 'undefined' || !el || !el.isConnected) return false
  const rect = el.getBoundingClientRect()
  if (rect.width === 0 && rect.height === 0) return false
  const rootEl =
    observedScrollRoot && observedScrollRoot !== window
      ? (observedScrollRoot as HTMLElement)
      : null
  const viewportBottom = rootEl ? rootEl.getBoundingClientRect().bottom : window.innerHeight
  const viewportTop = rootEl ? rootEl.getBoundingClientRect().top : 0
  return (
    rect.top <= viewportBottom + PRELOAD_ROOT_MARGIN_PX &&
    rect.bottom >= viewportTop - PRELOAD_ROOT_MARGIN_PX
  )
}

function tryAutoTriggerLoadMore(fromScrollEvent: boolean): void {
  if (
    props.mode !== 'load-more' ||
    !props.hasMore ||
    props.loading ||
    props.disabled
  ) {
    return
  }
  if (fromScrollEvent) {
    autoFillCount = 0
  } else if (autoFillCount >= MAX_CONSECUTIVE_AUTO_FILLS) {
    return
  }
  const now = Date.now()
  if (now - lastAutoEmitAt < 120) return
  if (!isSentinelNearBottom()) return

  lastAutoEmitAt = now
  if (!fromScrollEvent) {
    autoFillCount += 1
  }
  emit('load-more')
}

function onContainerScroll(): void {
  if (scrollRafId !== null) return
  scrollRafId = window.requestAnimationFrame(() => {
    scrollRafId = null
    tryAutoTriggerLoadMore(true)
  })
}

function teardownAutoLoad(): void {
  if (observer) {
    observer.disconnect()
    observer = null
  }
  if (observedScrollRoot) {
    observedScrollRoot.removeEventListener('scroll', onContainerScroll)
    observedScrollRoot = null
  }
  if (scrollRafId !== null && typeof window !== 'undefined') {
    window.cancelAnimationFrame(scrollRafId)
    scrollRafId = null
  }
  if (autoFillTimer !== null) {
    clearTimeout(autoFillTimer)
    autoFillTimer = null
  }
}

function setupAutoLoad(): void {
  teardownAutoLoad()
  if (
    typeof window === 'undefined' ||
    props.mode !== 'load-more' ||
    !shouldRender.value ||
    !sentinelRef.value
  ) {
    return
  }
  const scrollParent = findNearestScrollParent(sentinelRef.value)
  observedScrollRoot = scrollParent ?? window
  observedScrollRoot.addEventListener('scroll', onContainerScroll, { passive: true })

  if (typeof IntersectionObserver !== 'undefined') {
    observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          tryAutoTriggerLoadMore(false)
        }
      },
      {
        root: scrollParent,
        rootMargin: `0px 0px ${PRELOAD_ROOT_MARGIN_PX}px 0px`,
        threshold: 0,
      },
    )
    observer.observe(sentinelRef.value)
  }
}

watch(
  () => [props.mode, shouldRender.value, sentinelRef.value] as const,
  () => {
    void nextTick(() => {
      setupAutoLoad()
    })
  },
  { flush: 'post' },
)

watch(
  () => props.loading,
  (isLoading, wasLoading) => {
    if (wasLoading && !isLoading && props.mode === 'load-more' && props.hasMore) {
      if (autoFillTimer !== null) clearTimeout(autoFillTimer)
      autoFillTimer = setTimeout(() => {
        autoFillTimer = null
        tryAutoTriggerLoadMore(false)
      }, 140)
    }
  },
)

onMounted(() => {
  setupAutoLoad()
})

onBeforeUnmount(() => {
  teardownAutoLoad()
})
</script>

<template>
  <div
    v-if="shouldRender && mode === 'load-more'"
    ref="sentinelRef"
    class="flex justify-center pt-2"
  >
    <span
      v-if="loading"
      class="text-xs py-2 text-muted-foreground"
    >
      {{ t('common.loading') }}
    </span>
    <Button
      v-else
      variant="outline"
      size="sm"
      :disabled="disabled || !hasMore"
      @click="
        autoFillCount = 0;
        emit('load-more')
      "
    >
      <LuChevronDown class="size-4" />
      <span>{{ resolvedLoadMoreLabel }}</span>
    </Button>
  </div>

  <nav
    v-else-if="shouldRender"
    :aria-label="navLabel"
    class="@container/pager flex flex-wrap items-center gap-3 pt-2"
    :class="showSummary && !compact ? 'justify-between' : 'justify-center'"
  >
    <span
      v-if="showSummary && !compact"
      class="text-xs tabular-nums text-muted-foreground"
    >
      {{ summaryText }}
    </span>

    <div class="flex max-w-full items-center gap-1 max-sm:[&>button]:size-10">
      <Button
        variant="outline"
        size="icon-sm"
        :aria-label="prevLabel"
        :disabled="!canPrev"
        @click="goToPage(currentPage - 1)"
      >
        <LuChevronLeft class="size-4" />
      </Button>

      <!-- Compact / mobile numeric indicator -->
      <span
        class="text-xs font-medium px-2 tabular-nums text-muted-foreground"
        :class="compact || pageTokens.length === 0 ? 'inline-flex' : 'inline-flex @min-[32rem]/pager:hidden'"
      >
        {{ computedTotalPages !== null ? `${currentPage} / ${computedTotalPages}` : currentPage }}
      </span>

      <!-- Desktop page number pills -->
      <div v-if="!compact && pageTokens.length > 0" class="hidden items-center gap-1 @min-[32rem]/pager:flex">
        <template v-for="token in pageTokens" :key="String(token)">
          <span
            v-if="typeof token !== 'number'"
            class="text-xs font-medium inline-flex h-8 w-8 items-center justify-center text-muted-foreground select-none"
            aria-hidden="true"
          >
            …
          </span>
          <button
            v-else
            type="button"
            :disabled="disabled || loading"
            :aria-current="token === currentPage ? 'page' : undefined"
            class="md-touch-target text-xs font-medium inline-flex h-8 min-w-8 cursor-pointer items-center justify-center rounded-md px-2 tabular-nums transition-colors duration-150 disabled:cursor-not-allowed disabled:opacity-38"
            :class="
              token === currentPage
                ? 'bg-primary text-primary-foreground'
                : 'text-muted-foreground hover:bg-accent hover:text-foreground'
            "
            @click="goToPage(token)"
          >
            {{ token }}
          </button>
        </template>
      </div>

      <Button
        variant="outline"
        size="icon-sm"
        :aria-label="nextLabel"
        :disabled="!canNext"
        @click="goToPage(currentPage + 1)"
      >
        <LuChevronRight class="size-4" />
      </Button>
    </div>
  </nav>
</template>
