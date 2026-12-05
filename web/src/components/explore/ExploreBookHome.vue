<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { RouterLink } from 'vue-router'
import {
  LuBookOpen,
  LuChevronLeft,
  LuChevronRight,
  LuCloud,
  LuDatabase,
  LuGlobe,
  LuPlus,
  LuSearch,
  LuSettings,
  LuSparkles,
  LuStore,
} from 'vue-icons-plus/lu'
import type { RemoteSourceSummaryDto } from '@/api/appHost'
import type { OnlineSourceSummaryDto } from '@/components/online-sources/types'
import { Button, Input, MediaCoverImage, Skeleton } from '@/components/ui'
import { api as bookApi } from '@/domains/book/api'
import type { BookHomeOverviewDto, BookSummaryDto } from '@/domains/book/types'
import { libraryRoute } from '@/sources'
import { useAuthStore } from '@/stores/auth'
import type { CoreLibraryDto } from '@/types/api'

const props = defineProps<{
  loading: boolean
  error: string | null
  overview: BookHomeOverviewDto | null
  poolCovers: Readonly<Record<string, string | null>>
  onlineSources: readonly OnlineSourceSummaryDto[]
  remoteSources: readonly RemoteSourceSummaryDto[]
  poolLibraries: readonly CoreLibraryDto[]
  hasStoreSupport: boolean
}>()

const emit = defineEmits<{
  retry: []
  'quick-search': [keyword: string]
  'enter-plugin': [sourceId: string | null]
  'enter-remote': [sourceId: string | null]
  'enter-pool': [libraryId: string | null]
}>()

const { t } = useI18n()
const authStore = useAuthStore()

const quickSearchText = ref('')
const shelfRefs = new Map<string, HTMLElement>()

const enabledOnlineSources = computed(() => props.onlineSources.filter((s) => s.enabled))

const hasAnySources = computed(
  () =>
    props.poolLibraries.length > 0 ||
    props.remoteSources.length > 0 ||
    enabledOnlineSources.value.length > 0,
)

const continueReading = computed<BookSummaryDto[]>(() => props.overview?.continue_reading ?? [])
const recentlyAdded = computed<BookSummaryDto[]>(() => props.overview?.recently_added ?? [])
const hasContent = computed(
  () => continueReading.value.length > 0 || recentlyAdded.value.length > 0,
)

function bookCoverUrl(b: BookSummaryDto): string | null {
  return b.has_cover ? bookApi.coverUrl(b.id, b.updated_at) : null
}

function bookProgressPct(b: BookSummaryDto): number | null {
  if (!b.progress) return null
  return Math.min(100, Math.max(0, Math.round(b.progress.progress_percent)))
}

function setShelfRef(key: string, el: unknown): void {
  if (el instanceof HTMLElement) {
    shelfRefs.set(key, el)
  } else {
    shelfRefs.delete(key)
  }
}

function scrollShelf(key: string, direction: -1 | 1): void {
  const el = shelfRefs.get(key)
  if (!el) return
  const step = Math.max(280, Math.round(el.clientWidth * 0.78))
  el.scrollBy({ left: step * direction, behavior: 'smooth' })
}

function submitQuickSearch(): void {
  const q = quickSearchText.value.trim()
  if (!q) return
  emit('quick-search', q)
}
</script>

<template>
  <div class="space-y-6">
    <!-- 1. Book Search & Source Shelf (Reading Desk Header) -->
    <section class="space-y-3">
      <div class="flex flex-col gap-2.5 sm:flex-row sm:items-center sm:justify-between">
        <form
          v-if="hasAnySources"
          class="relative w-full sm:max-w-md"
          @submit.prevent="submitQuickSearch"
        >
          <LuSearch
            class="pointer-events-none absolute top-1/2 left-3.5 size-4 -translate-y-1/2 text-muted-foreground"
            aria-hidden="true"
          />
          <Input
            v-model="quickSearchText"
            type="search"
            :placeholder="t('domainUi.exploreBookSearchPlaceholder')"
            class="h-10 rounded-full bg-card/80 pl-10 pr-4 text-sm shadow-xs ring-1 ring-border/50 focus-visible:ring-primary/60"
          />
        </form>

        <div class="flex items-center gap-2">
          <h2
            v-if="!hasAnySources"
            class="text-base font-semibold tracking-tight text-foreground sm:text-lg"
          >
            {{ t('domainUi.exploreBookSourcesTitle') }}
          </h2>
          <RouterLink
            v-if="hasStoreSupport"
            to="/book/settings/store"
            class="inline-flex shrink-0 items-center gap-1.5 rounded-full bg-muted/60 px-3 py-1.5 text-xs font-medium text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
          >
            <LuStore class="size-3.5" aria-hidden="true" />
            <span>{{ t('settings.navDomainStore') }}</span>
          </RouterLink>
          <RouterLink
            to="/book/settings/sources"
            class="inline-flex shrink-0 items-center gap-1.5 rounded-full bg-muted/60 px-3 py-1.5 text-xs font-medium text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
          >
            <LuSettings class="size-3.5" aria-hidden="true" />
            <span>{{ t('domainUi.manageSourcesEntry') }}</span>
          </RouterLink>
        </div>
      </div>

      <!-- Compact Book Source Tiles (vertical mini book covers + clean source chips) -->
      <div v-if="hasAnySources" class="space-y-2">
        <div class="flex items-center gap-2">
          <h2 class="text-xs font-semibold uppercase tracking-wider text-muted-foreground">
            {{ t('domainUi.exploreBookSourcesTitle') }}
          </h2>
        </div>

        <div
          class="-mx-4 flex snap-x snap-mandatory gap-2.5 overflow-x-auto px-4 pb-1 scroll-smooth [scrollbar-width:none] sm:mx-0 sm:flex-wrap sm:overflow-visible sm:px-0 [&::-webkit-scrollbar]:hidden"
        >
          <!-- Mounted Local Book Libraries (with vertical mini book cover) -->
          <button
            v-for="lib in poolLibraries"
            :key="`pool-${lib.id}`"
            type="button"
            class="group flex shrink-0 cursor-pointer snap-start items-center gap-3 rounded-xl bg-card/85 px-3 py-2 text-left shadow-xs ring-1 ring-border/50 transition-all hover:bg-card hover:ring-primary/40 hover:shadow-sm"
            @click="emit('enter-pool', lib.id)"
          >
            <div class="h-12 w-8.5 shrink-0 overflow-hidden rounded-md bg-muted shadow-xs ring-1 ring-black/10">
              <MediaCoverImage
                :src="poolCovers[lib.id] ?? null"
                :alt="lib.name"
                aspect-class="h-full w-full"
                rounded="rounded-md"
                cover-style="plain"
                :fallback-icon="LuBookOpen"
                fallback-icon-class="size-4 text-amber-600/60 dark:text-amber-400/60"
              />
            </div>
            <div class="min-w-0 pr-1">
              <p class="max-w-36 truncate text-[13px] font-medium text-foreground group-hover:text-primary">
                {{ lib.name }}
              </p>
              <p class="text-[11px] text-muted-foreground">
                {{
                  lib.item_count > 0
                    ? t('domainUi.exploreBookCount', { count: lib.item_count })
                    : t('domainUi.exploreLocalLibraryBadge')
                }}
              </p>
            </div>
          </button>

          <!-- Remote OPDS Servers -->
          <button
            v-for="srv in remoteSources"
            :key="`remote-${srv.id}`"
            type="button"
            class="group flex shrink-0 cursor-pointer snap-start items-center gap-2.5 rounded-xl bg-card/85 px-3.5 py-2.5 text-left shadow-xs ring-1 ring-border/50 transition-all hover:bg-card hover:ring-primary/40 hover:shadow-sm"
            @click="emit('enter-remote', srv.id)"
          >
            <span
              class="flex size-9 shrink-0 items-center justify-center rounded-lg bg-amber-500/12 text-amber-600 dark:text-amber-400"
            >
              <LuCloud class="size-4" aria-hidden="true" />
            </span>
            <div class="min-w-0 pr-1">
              <p class="max-w-36 truncate text-[13px] font-medium text-foreground group-hover:text-primary">
                {{ srv.name }}
              </p>
              <p class="font-mono text-[10px] uppercase text-muted-foreground">
                {{ srv.protocol }}
              </p>
            </div>
          </button>

          <!-- Aggregate All Online Book Sources -->
          <button
            v-if="enabledOnlineSources.length > 1"
            type="button"
            class="group flex shrink-0 cursor-pointer snap-start items-center gap-2.5 rounded-xl bg-primary/8 px-3.5 py-2.5 text-left ring-1 ring-primary/20 transition-all hover:bg-primary/14 hover:ring-primary/40"
            @click="emit('enter-plugin', null)"
          >
            <span
              class="flex size-9 shrink-0 items-center justify-center rounded-lg bg-primary/15 text-primary"
            >
              <LuGlobe class="size-4" aria-hidden="true" />
            </span>
            <div class="min-w-0 pr-1">
              <p class="truncate text-[13px] font-medium text-foreground group-hover:text-primary">
                {{ t('domainUi.exploreAllOnlinePill') }}
              </p>
              <p class="text-[11px] tabular-nums text-muted-foreground">
                {{ enabledOnlineSources.length }}
              </p>
            </div>
          </button>

          <!-- Individual Enabled Online Book Plugins -->
          <button
            v-for="src in enabledOnlineSources"
            :key="`src-${src.id}`"
            type="button"
            class="group flex shrink-0 cursor-pointer snap-start items-center gap-2.5 rounded-xl bg-card/85 px-3.5 py-2.5 text-left shadow-xs ring-1 ring-border/50 transition-all hover:bg-card hover:ring-primary/40 hover:shadow-sm"
            @click="emit('enter-plugin', src.id)"
          >
            <span
              class="flex size-9 shrink-0 items-center justify-center rounded-lg bg-muted text-muted-foreground transition-colors group-hover:bg-primary/12 group-hover:text-primary"
            >
              <LuSparkles class="size-4" aria-hidden="true" />
            </span>
            <div class="min-w-0 pr-1">
              <p class="max-w-36 truncate text-[13px] font-medium text-foreground group-hover:text-primary">
                {{ src.name }}
              </p>
              <p v-if="src.group_name" class="max-w-32 truncate text-[11px] text-muted-foreground">
                {{ src.group_name }}
              </p>
            </div>
          </button>
        </div>
      </div>

      <!-- Compact Setup Tiles when No Book Sources Yet -->
      <div v-else class="flex flex-wrap gap-2.5">
        <RouterLink
          v-if="authStore.isAdmin"
          to="/book/settings/libraries"
          class="group flex items-center gap-2.5 rounded-xl border border-dashed border-border/80 bg-card/50 px-4 py-3 text-sm font-medium text-muted-foreground transition-colors hover:border-primary/50 hover:bg-muted/50 hover:text-primary"
        >
          <LuPlus class="size-4" aria-hidden="true" />
          <span>{{ t('domainUi.addLibraryBtn') }}</span>
        </RouterLink>
        <RouterLink
          v-if="hasStoreSupport"
          to="/book/settings/store"
          class="group flex items-center gap-2.5 rounded-xl border border-dashed border-border/80 bg-card/50 px-4 py-3 text-sm font-medium text-muted-foreground transition-colors hover:border-primary/50 hover:bg-muted/50 hover:text-primary"
        >
          <LuStore class="size-4" aria-hidden="true" />
          <span>{{ t('settings.navDomainStore') }}</span>
        </RouterLink>
      </div>
    </section>

    <!-- Loading Skeleton -->
    <div v-if="loading && !overview" class="space-y-6">
      <div class="space-y-2.5">
        <Skeleton class="h-5 w-24 rounded-md" />
        <div class="flex gap-3.5 overflow-hidden">
          <Skeleton v-for="i in 3" :key="`sk-read-${i}`" class="h-28 w-72 shrink-0 rounded-2xl sm:w-80" />
        </div>
      </div>
      <div class="space-y-2.5">
        <Skeleton class="h-5 w-24 rounded-md" />
        <div class="flex gap-3.5 overflow-hidden">
          <Skeleton v-for="i in 7" :key="`sk-book-${i}`" class="aspect-[2/3] w-28 shrink-0 rounded-xl sm:w-32" />
        </div>
      </div>
    </div>

    <!-- Error State -->
    <div
      v-else-if="error && !overview"
      class="flex flex-col items-center justify-center gap-3 rounded-2xl bg-card/70 px-6 py-10 text-center ring-1 ring-border/50"
    >
      <p class="text-sm text-muted-foreground">{{ error }}</p>
      <Button size="sm" variant="secondary" @click="emit('retry')">
        {{ t('common.retry') }}
      </Button>
    </div>

    <template v-else>
      <!-- 2. Currently Reading — Hardcover Horizontal Reading Desk Cards -->
      <section v-if="continueReading.length > 0" class="space-y-3">
        <div class="flex items-center justify-between gap-3">
          <div class="flex min-w-0 items-center gap-2">
            <h2 class="truncate text-base font-semibold tracking-tight text-foreground sm:text-lg">
              {{ t('domainUi.exploreBookReadingTitle') }}
            </h2>
            <RouterLink
              :to="libraryRoute('book')"
              class="inline-flex shrink-0 items-center gap-0.5 text-xs font-medium text-muted-foreground transition-colors hover:text-foreground"
            >
              <span>{{ t('domainUi.exploreViewAll') }}</span>
              <LuChevronRight class="size-3.5" aria-hidden="true" />
            </RouterLink>
          </div>
          <div v-if="continueReading.length > 2" class="hidden items-center gap-1 sm:flex">
            <button
              type="button"
              :aria-label="t('domainUi.exploreScrollLeft')"
              class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
              @click="scrollShelf('book-reading', -1)"
            >
              <LuChevronLeft class="size-3.5" aria-hidden="true" />
            </button>
            <button
              type="button"
              :aria-label="t('domainUi.exploreScrollRight')"
              class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
              @click="scrollShelf('book-reading', 1)"
            >
              <LuChevronRight class="size-3.5" aria-hidden="true" />
            </button>
          </div>
        </div>

        <div
          :ref="(el) => setShelfRef('book-reading', el)"
          class="-mx-4 flex snap-x snap-mandatory gap-3.5 overflow-x-auto px-4 pb-1.5 scroll-smooth [scrollbar-width:none] sm:mx-0 sm:px-0 [&::-webkit-scrollbar]:hidden"
        >
          <RouterLink
            v-for="b in continueReading"
            :key="`read-${b.id}`"
            :to="{ path: `/book/play/${encodeURIComponent(b.id)}` }"
            class="group flex w-72 shrink-0 snap-start items-center gap-3.5 rounded-2xl bg-card/85 p-3 shadow-xs ring-1 ring-border/50 transition-all duration-200 hover:bg-card hover:ring-primary/35 hover:shadow-md sm:w-80"
          >
            <!-- Book Cover with Subtle Spine Highlight -->
            <div class="relative w-16 shrink-0 overflow-hidden rounded-lg bg-muted shadow-sm ring-1 ring-black/10 aspect-[2/3]">
              <MediaCoverImage
                :src="bookCoverUrl(b)"
                :alt="b.metadata.title"
                aspect-class="aspect-[2/3]"
                rounded="rounded-lg"
                cover-style="plain"
                :fallback-icon="LuBookOpen"
                fallback-icon-class="size-6 text-muted-foreground/50"
                class="transition-transform duration-300 group-hover:scale-[1.03]"
              />
              <div
                class="pointer-events-none absolute inset-y-0 left-0 w-1 bg-gradient-to-r from-black/20 to-transparent"
              />
            </div>

            <div class="flex min-w-0 flex-1 flex-col justify-between gap-2 self-stretch py-0.5">
              <div class="space-y-1">
                <p
                  class="line-clamp-2 text-sm font-semibold leading-snug text-foreground transition-colors group-hover:text-primary"
                >
                  {{ b.metadata.title }}
                </p>
                <div class="flex items-center gap-1.5 text-xs text-muted-foreground">
                  <span class="truncate">
                    {{ b.metadata.authors.join(', ') || b.metadata.publisher || b.format.toUpperCase() }}
                  </span>
                  <span
                    class="shrink-0 rounded bg-muted px-1.5 py-0.25 font-mono text-[10px] font-medium uppercase"
                  >
                    {{ b.format }}
                  </span>
                </div>
              </div>

              <div class="space-y-1.5">
                <div class="h-1.5 w-full overflow-hidden rounded-full bg-muted">
                  <div
                    class="h-full rounded-full bg-amber-500 transition-all dark:bg-amber-400"
                    :style="{ width: `${bookProgressPct(b) ?? 0}%` }"
                  />
                </div>
                <div class="flex items-center justify-between text-[11px]">
                  <span class="tabular-nums text-muted-foreground">
                    {{
                      bookProgressPct(b) != null
                        ? t('domainUi.exploreBookProgress', { percent: bookProgressPct(b) })
                        : t('domainUi.exploreBookResumeAction')
                    }}
                  </span>
                  <span class="font-medium text-primary">
                    {{ t('domainUi.exploreBookResumeAction') }} →
                  </span>
                </div>
              </div>
            </div>
          </RouterLink>
        </div>
      </section>

      <!-- 3. New Arrivals — Classic Vertical Book Covers -->
      <section v-if="recentlyAdded.length > 0" class="space-y-3">
        <div class="flex items-center justify-between gap-3">
          <div class="flex min-w-0 items-center gap-2">
            <h2 class="truncate text-base font-semibold tracking-tight text-foreground sm:text-lg">
              {{ t('domainUi.exploreBookLatestTitle') }}
            </h2>
            <RouterLink
              :to="libraryRoute('book')"
              class="inline-flex shrink-0 items-center gap-0.5 text-xs font-medium text-muted-foreground transition-colors hover:text-foreground"
            >
              <span>{{ t('domainUi.exploreViewAll') }}</span>
              <LuChevronRight class="size-3.5" aria-hidden="true" />
            </RouterLink>
          </div>
          <div v-if="recentlyAdded.length > 5" class="hidden items-center gap-1 sm:flex">
            <button
              type="button"
              :aria-label="t('domainUi.exploreScrollLeft')"
              class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
              @click="scrollShelf('book-latest', -1)"
            >
              <LuChevronLeft class="size-3.5" aria-hidden="true" />
            </button>
            <button
              type="button"
              :aria-label="t('domainUi.exploreScrollRight')"
              class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
              @click="scrollShelf('book-latest', 1)"
            >
              <LuChevronRight class="size-3.5" aria-hidden="true" />
            </button>
          </div>
        </div>

        <div
          :ref="(el) => setShelfRef('book-latest', el)"
          class="-mx-4 flex snap-x snap-mandatory gap-3.5 overflow-x-auto px-4 pb-1.5 scroll-smooth [scrollbar-width:none] sm:mx-0 sm:px-0 [&::-webkit-scrollbar]:hidden"
        >
          <RouterLink
            v-for="b in recentlyAdded"
            :key="`latest-${b.id}`"
            :to="{ path: `/book/item/${encodeURIComponent(b.id)}` }"
            class="group flex w-28 shrink-0 snap-start flex-col gap-1.5 outline-none sm:w-32 md:w-36"
          >
            <div
              class="relative aspect-[2/3] w-full overflow-hidden rounded-lg bg-muted shadow-sm ring-1 ring-black/10 transition-shadow duration-200 group-hover:shadow-md"
            >
              <MediaCoverImage
                :src="bookCoverUrl(b)"
                :alt="b.metadata.title"
                aspect-class="aspect-[2/3]"
                rounded="rounded-lg"
                cover-style="plain"
                :fallback-icon="LuBookOpen"
                class="transition-transform duration-300 group-hover:scale-[1.03]"
              >
                <div
                  class="pointer-events-none absolute inset-y-0 left-0 w-1.5 bg-gradient-to-r from-black/20 to-transparent"
                />
                <span
                  class="pointer-events-none absolute top-1.5 left-1.5 rounded bg-black/60 px-1.5 py-0.5 font-mono text-[9px] font-semibold uppercase leading-none text-white backdrop-blur-xs"
                >
                  {{ b.format }}
                </span>
                <span
                  v-if="b.metadata.rating != null"
                  class="pointer-events-none absolute top-1.5 right-1.5 rounded bg-black/70 px-1.5 py-0.5 text-[10px] font-semibold leading-none tabular-nums text-amber-300 backdrop-blur-xs"
                >
                  ★ {{ b.metadata.rating.toFixed(1) }}
                </span>
              </MediaCoverImage>
            </div>
            <div class="min-w-0 space-y-0.5 px-0.5">
              <p
                class="line-clamp-2 text-[13px] font-medium leading-snug text-foreground transition-colors group-hover:text-primary"
              >
                {{ b.metadata.title }}
              </p>
              <p class="truncate text-[11px] text-muted-foreground">
                {{ b.metadata.authors.join(', ') || b.format.toUpperCase() }}
              </p>
            </div>
          </RouterLink>
        </div>
      </section>

      <!-- Compact Empty Bookshelf Onboarding -->
      <section
        v-if="!hasContent"
        class="flex flex-col items-center justify-between gap-4 rounded-2xl bg-card/70 px-5 py-6 text-center ring-1 ring-border/50 sm:flex-row sm:text-left"
      >
        <div class="flex flex-col items-center gap-3 sm:flex-row">
          <div class="flex size-11 shrink-0 items-center justify-center rounded-xl bg-amber-500/12 text-amber-600 dark:text-amber-400">
            <LuBookOpen class="size-5" aria-hidden="true" />
          </div>
          <div class="space-y-0.5">
            <h3 class="text-sm font-semibold text-foreground">
              {{ t('domainUi.emptyDomainTitle', { domain: t('app.domains.book') }) }}
            </h3>
            <p class="text-xs text-muted-foreground">
              {{ authStore.isAdmin ? t('domainUi.emptyAdminDesc') : t('domainUi.emptyMemberDesc') }}
            </p>
          </div>
        </div>
        <div class="flex shrink-0 flex-wrap items-center gap-2">
          <Button
            v-if="poolLibraries.length > 0"
            size="sm"
            class="rounded-full px-4"
            @click="emit('enter-pool', null)"
          >
            <LuDatabase class="size-3.5 shrink-0" aria-hidden="true" />
            <span>{{ t('domainUi.browsePoolBtn') }}</span>
          </Button>
          <Button
            v-if="authStore.isAdmin"
            size="sm"
            variant="outline"
            class="rounded-full px-4"
            to="/book/settings/libraries"
          >
            <span>{{ t('domainUi.addLibraryBtn') }}</span>
          </Button>
        </div>
      </section>
    </template>
  </div>
</template>
