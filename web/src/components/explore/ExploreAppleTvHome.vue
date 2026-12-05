<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch, type Component } from 'vue'
import { useI18n } from 'vue-i18n'
import { RouterLink, useRouter } from 'vue-router'
import {
  LuBookOpen,
  LuChevronLeft,
  LuChevronRight,
  LuCloud,
  LuDatabase,
  LuDisc3,
  LuFilm,
  LuGlobe,
  LuImage,
  LuPlay,
  LuSettings,
  LuSparkles,
  LuStar,
  LuStore,
} from 'vue-icons-plus/lu'
import type { RemoteSourceSummaryDto } from '@/api/appHost'
import type { OnlineSourceSummaryDto } from '@/components/online-sources/types'
import { Button, MediaCoverImage, Skeleton } from '@/components/ui'
import { useAuthStore } from '@/stores/auth'
import type { CoreLibraryDto, MediaKind } from '@/types/api'
import type { ExploreHeroSlide, ExploreShelf, ExploreShelfItem } from './useExploreHomeData'

const props = defineProps<{
  domain: MediaKind
  loading: boolean
  error: string | null
  heroSlides: readonly ExploreHeroSlide[]
  shelves: readonly ExploreShelf[]
  onlineSources: readonly OnlineSourceSummaryDto[]
  remoteSources: readonly RemoteSourceSummaryDto[]
  poolLibraries: readonly CoreLibraryDto[]
  hasStoreSupport: boolean
}>()

const emit = defineEmits<{
  retry: []
  'enter-plugin': [sourceId: string | null]
  'enter-remote': [sourceId: string | null]
  'enter-pool': [libraryId: string | null]
}>()

const { t } = useI18n()
const router = useRouter()
const authStore = useAuthStore()

const activeSlideIndex = ref(0)
const heroPaused = ref(false)
let autoRotateTimer: ReturnType<typeof setInterval> | null = null

const shelfRefs = new Map<string, HTMLElement>()

const enabledOnlineSources = computed(() => props.onlineSources.filter((s) => s.enabled))

const domainFallbackIcon = computed<Component>(() => {
  switch (props.domain) {
    case 'book':
      return LuBookOpen
    case 'comic':
      return LuImage
    case 'music':
      return LuDisc3
    case 'video':
    default:
      return LuFilm
  }
})

const currentSlide = computed<ExploreHeroSlide | null>(() => {
  if (props.heroSlides.length === 0) return null
  const idx = activeSlideIndex.value % props.heroSlides.length
  return props.heroSlides[idx] ?? props.heroSlides[0] ?? null
})

const resumeShelf = computed<ExploreShelf | null>(
  () => props.shelves.find((s) => s.layout === 'compact-resume' && s.items.length > 0) ?? null,
)

const sideQuickSlides = computed<ExploreHeroSlide[]>(() => {
  if (props.heroSlides.length <= 1) return []
  const currentKey = currentSlide.value?.key
  return props.heroSlides.filter((s) => s.key !== currentKey).slice(0, 3)
})

const hasSidePanel = computed(
  () => Boolean(resumeShelf.value && resumeShelf.value.items.length > 0) || sideQuickSlides.value.length > 0,
)

const visibleShelves = computed<readonly ExploreShelf[]>(() => props.shelves)

function hideShelfOnDesktop(shelf: ExploreShelf): boolean {
  return (
    shelf.layout === 'compact-resume' &&
    resumeShelf.value?.key === shelf.key &&
    shelf.items.length <= 3
  )
}

const hasAnySourcePills = computed(
  () =>
    props.poolLibraries.length > 0 ||
    props.remoteSources.length > 0 ||
    enabledOnlineSources.value.length > 0,
)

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

function stepSlide(delta: -1 | 1): void {
  const len = props.heroSlides.length
  if (len <= 1) return
  activeSlideIndex.value = (activeSlideIndex.value + delta + len) % len
}

function selectSlide(idx: number): void {
  if (idx >= 0 && idx < props.heroSlides.length) {
    activeSlideIndex.value = idx
  }
}

function handleHeroPrimary(slide: ExploreHeroSlide): void {
  if (slide.onPrimary) {
    slide.onPrimary()
    return
  }
  if (slide.primaryTo) {
    void router.push(slide.primaryTo)
  }
}

function handleShelfItemClick(item: ExploreShelfItem): void {
  if (item.onClick) {
    item.onClick()
  }
}

function startAutoRotate(): void {
  stopAutoRotate()
  if (props.heroSlides.length <= 1) return
  autoRotateTimer = setInterval(() => {
    if (!heroPaused.value && props.heroSlides.length > 1) {
      activeSlideIndex.value = (activeSlideIndex.value + 1) % props.heroSlides.length
    }
  }, 7000)
}

function stopAutoRotate(): void {
  if (autoRotateTimer) {
    clearInterval(autoRotateTimer)
    autoRotateTimer = null
  }
}

watch(
  () => [props.domain, props.heroSlides.length] as const,
  () => {
    activeSlideIndex.value = 0
    startAutoRotate()
  },
)

onMounted(() => {
  startAutoRotate()
})

onBeforeUnmount(() => {
  stopAutoRotate()
})

function cardWidthClass(aspect: ExploreShelfItem['aspect']): string {
  if (aspect === 'video') return 'w-44 sm:w-52'
  if (aspect === 'square') return 'w-28 sm:w-32 md:w-36'
  return 'w-26 sm:w-30 md:w-34 lg:w-36'
}

function coverAspectClass(aspect: ExploreShelfItem['aspect']): string {
  if (aspect === 'video') return 'aspect-video'
  if (aspect === 'square') return 'aspect-square'
  return 'aspect-[2/3]'
}
</script>

<template>
  <div class="space-y-5 sm:space-y-6">
    <!-- 1. Top Minimalist Capsule Bar (Sources, Pools & Quick Links) -->
    <div
      class="-mx-4 flex items-center gap-2 overflow-x-auto px-4 pb-1 [scrollbar-width:none] sm:mx-0 sm:px-0 [&::-webkit-scrollbar]:hidden"
    >
      <!-- Shared Pool Libraries -->
      <button
        v-if="poolLibraries.length > 1"
        type="button"
        class="inline-flex h-8 shrink-0 cursor-pointer items-center gap-1.5 rounded-full bg-secondary/80 px-3.5 text-xs font-medium text-secondary-foreground transition-colors hover:bg-secondary"
        @click="emit('enter-pool', null)"
      >
        <LuDatabase class="size-3.5 shrink-0 text-primary" aria-hidden="true" />
        <span>{{ t('domainUi.exploreAllPools') }}</span>
      </button>
      <button
        v-for="lib in poolLibraries"
        :key="`pool-${lib.id}`"
        type="button"
        class="inline-flex h-8 shrink-0 cursor-pointer items-center gap-1.5 rounded-full bg-card px-3.5 text-xs font-medium text-foreground ring-1 ring-border/60 transition-colors hover:bg-accent"
        @click="emit('enter-pool', lib.id)"
      >
        <LuDatabase class="size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
        <span class="max-w-36 truncate">{{ lib.name }}</span>
      </button>

      <!-- Remote Protocol Servers -->
      <button
        v-for="srv in remoteSources"
        :key="`remote-${srv.id}`"
        type="button"
        class="inline-flex h-8 shrink-0 cursor-pointer items-center gap-1.5 rounded-full bg-card px-3.5 text-xs font-medium text-foreground ring-1 ring-border/60 transition-colors hover:bg-accent"
        @click="emit('enter-remote', srv.id)"
      >
        <LuCloud class="size-3.5 shrink-0 text-primary" aria-hidden="true" />
        <span class="max-w-36 truncate">{{ srv.name }}</span>
      </button>

      <!-- Online Plugins -->
      <button
        v-if="enabledOnlineSources.length > 1"
        type="button"
        class="inline-flex h-8 shrink-0 cursor-pointer items-center gap-1.5 rounded-full bg-primary/12 px-3.5 text-xs font-medium text-primary transition-colors hover:bg-primary/20"
        @click="emit('enter-plugin', null)"
      >
        <LuGlobe class="size-3.5 shrink-0" aria-hidden="true" />
        <span>{{ t('domainUi.exploreAllOnlinePill') }}</span>
      </button>
      <button
        v-for="src in enabledOnlineSources"
        :key="`src-${src.id}`"
        type="button"
        class="inline-flex h-8 shrink-0 cursor-pointer items-center gap-1.5 rounded-full bg-card px-3.5 text-xs font-medium text-foreground ring-1 ring-border/60 transition-colors hover:bg-accent"
        @click="emit('enter-plugin', src.id)"
      >
        <LuSparkles class="size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
        <span class="max-w-36 truncate">{{ src.name }}</span>
      </button>

      <!-- Subtle shortcut pills to Settings -> Plugins / Store when no online plugins yet -->
      <RouterLink
        v-if="!hasAnySourcePills && hasStoreSupport"
        :to="`/${domain}/settings/store`"
        class="inline-flex h-8 shrink-0 items-center gap-1.5 rounded-full bg-card px-3.5 text-xs font-medium text-muted-foreground ring-1 ring-border/60 transition-colors hover:bg-accent hover:text-foreground"
      >
        <LuStore class="size-3.5 shrink-0" aria-hidden="true" />
        <span>{{ t('settings.navDomainStore') }}</span>
      </RouterLink>
      <RouterLink
        :to="`/${domain}/settings/sources`"
        class="inline-flex h-8 shrink-0 items-center gap-1.5 rounded-full px-3 text-xs font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
      >
        <LuSettings class="size-3.5 shrink-0" aria-hidden="true" />
        <span>{{ t('domainUi.manageSourcesEntry') }}</span>
      </RouterLink>
    </div>

    <!-- Loading Skeleton -->
    <div v-if="loading && heroSlides.length === 0 && shelves.length === 0" class="space-y-5">
      <div class="grid grid-cols-1 gap-3 lg:grid-cols-12">
        <Skeleton class="h-[156px] w-full rounded-2xl lg:col-span-7" />
        <Skeleton class="hidden h-[156px] w-full rounded-2xl lg:col-span-5 lg:block" />
      </div>
      <div class="space-y-2.5">
        <Skeleton class="h-5 w-32 rounded-md" />
        <div class="flex gap-3 overflow-hidden">
          <Skeleton v-for="i in 7" :key="`sk-card-${i}`" class="aspect-[2/3] w-28 shrink-0 rounded-xl sm:w-34" />
        </div>
      </div>
    </div>

    <!-- Error State -->
    <div
      v-else-if="error && heroSlides.length === 0 && shelves.length === 0"
      class="flex flex-col items-center justify-center gap-3 rounded-2xl bg-card/70 px-6 py-16 text-center"
    >
      <p class="text-sm text-muted-foreground">{{ error }}</p>
      <Button size="sm" variant="secondary" @click="emit('retry')">
        {{ t('common.retry') }}
      </Button>
    </div>

    <template v-else>
      <!-- 2. Compact Split Top Showcase (No Full-Width Giant Banner) -->
      <section
        v-if="currentSlide"
        class="grid grid-cols-1 gap-3 lg:grid-cols-12"
      >
        <!-- Left: Compact Spotlight Card (7 cols on desktop when side panel exists) -->
        <div
          class="group relative overflow-hidden rounded-2xl bg-neutral-950 text-white shadow-sm ring-1 ring-white/10"
          :class="hasSidePanel ? 'lg:col-span-7' : 'lg:col-span-12'"
          @mouseenter="heroPaused = true"
          @mouseleave="heroPaused = false"
          @focusin="heroPaused = true"
          @focusout="heroPaused = false"
        >
          <!-- Subtle Blurred Ambient Backdrop -->
          <div class="pointer-events-none absolute inset-0 overflow-hidden">
            <img
              v-if="currentSlide.coverUrl"
              :key="currentSlide.coverUrl"
              :src="currentSlide.coverUrl"
              alt=""
              class="h-full w-full scale-110 object-cover opacity-45 blur-2xl transition-all duration-500"
            />
            <div
              v-else
              class="h-full w-full bg-gradient-to-br from-neutral-800 via-neutral-900 to-neutral-950"
            />
            <div class="absolute inset-0 bg-gradient-to-r from-black/88 via-black/72 to-black/45" />
          </div>

          <!-- Compact Horizontal Card Content (~150-168px tall) -->
          <div class="relative z-10 flex h-full items-center gap-3.5 p-3.5 sm:gap-4 sm:p-4">
            <!-- Left Crisp Cover -->
            <div
              v-if="currentSlide.coverUrl"
              class="shrink-0 overflow-hidden rounded-lg bg-black/40 shadow-lg ring-1 ring-white/15"
              :class="
                currentSlide.coverAspect === 'video'
                  ? 'w-28 aspect-video sm:w-36'
                  : currentSlide.coverAspect === 'square'
                    ? 'w-24 aspect-square sm:w-28'
                    : 'w-20 aspect-[2/3] sm:w-24'
              "
            >
              <img
                :src="currentSlide.coverUrl"
                :alt="currentSlide.title"
                class="h-full w-full object-cover"
              />
            </div>

            <!-- Right Metadata & Actions -->
            <div class="flex min-w-0 flex-1 flex-col gap-1.5">
              <div class="flex items-center justify-between gap-2">
                <div class="flex min-w-0 flex-wrap items-center gap-1.5">
                  <span
                    class="inline-flex items-center gap-1 rounded-full bg-white/14 px-2 py-0.5 text-[10px] font-medium text-white/90 backdrop-blur-sm"
                  >
                    <span class="size-1 rounded-full bg-white" />
                    {{ currentSlide.badge }}
                  </span>
                  <span
                    v-if="currentSlide.rating != null"
                    class="inline-flex items-center gap-0.5 rounded-full bg-amber-400/20 px-2 py-0.5 text-[11px] font-semibold tabular-nums text-amber-300"
                  >
                    <LuStar class="size-2.5 shrink-0 fill-current" aria-hidden="true" />
                    <span>{{ currentSlide.rating.toFixed(1) }}</span>
                  </span>
                </div>

                <!-- Compact Prev / Dots / Next Controls -->
                <div
                  v-if="heroSlides.length > 1"
                  class="flex shrink-0 items-center gap-1"
                >
                  <button
                    type="button"
                    :aria-label="t('domainUi.explorePrevSlide')"
                    class="inline-flex size-6 cursor-pointer items-center justify-center rounded-full bg-white/10 text-white/80 transition-colors hover:bg-white/20 hover:text-white"
                    @click="stepSlide(-1)"
                  >
                    <LuChevronLeft class="size-3.5" aria-hidden="true" />
                  </button>
                  <div class="hidden items-center gap-1 px-0.5 sm:flex">
                    <button
                      v-for="(sl, idx) in heroSlides"
                      :key="`dot-${sl.key}`"
                      type="button"
                      :aria-label="sl.title"
                      class="h-1 cursor-pointer rounded-full transition-all duration-300"
                      :class="
                        idx === activeSlideIndex
                          ? 'w-4 bg-white'
                          : 'w-1 bg-white/35 hover:bg-white/60'
                      "
                      @click="selectSlide(idx)"
                    />
                  </div>
                  <button
                    type="button"
                    :aria-label="t('domainUi.exploreNextSlide')"
                    class="inline-flex size-6 cursor-pointer items-center justify-center rounded-full bg-white/10 text-white/80 transition-colors hover:bg-white/20 hover:text-white"
                    @click="stepSlide(1)"
                  >
                    <LuChevronRight class="size-3.5" aria-hidden="true" />
                  </button>
                </div>
              </div>

              <h1 class="line-clamp-1 text-base font-bold tracking-tight text-white sm:text-lg">
                {{ currentSlide.title }}
              </h1>

              <p v-if="currentSlide.meta" class="truncate text-[11px] text-white/70 sm:text-xs">
                {{ currentSlide.meta }}
              </p>

              <p
                v-if="currentSlide.description"
                class="line-clamp-2 text-[11px] leading-relaxed text-white/75 sm:text-xs"
              >
                {{ currentSlide.description }}
              </p>

              <div class="flex flex-wrap items-center gap-2 pt-1">
                <button
                  type="button"
                  class="inline-flex h-7.5 cursor-pointer items-center justify-center gap-1.5 rounded-full bg-white px-3.5 text-xs font-semibold text-neutral-950 transition-colors hover:bg-white/90"
                  @click="handleHeroPrimary(currentSlide)"
                >
                  <LuPlay class="size-3 shrink-0 fill-current" aria-hidden="true" />
                  <span>{{ currentSlide.primaryLabel }}</span>
                </button>

                <RouterLink
                  v-if="currentSlide.detailTo && currentSlide.detailLabel"
                  :to="currentSlide.detailTo"
                  class="inline-flex h-7.5 items-center justify-center rounded-full bg-white/14 px-3.5 text-xs font-medium text-white backdrop-blur-sm transition-colors hover:bg-white/24"
                >
                  {{ currentSlide.detailLabel }}
                </RouterLink>

                <div
                  v-if="currentSlide.progressPercent != null && currentSlide.progressPercent > 0"
                  class="ml-auto hidden items-center gap-2 sm:flex"
                >
                  <div class="h-1 w-16 overflow-hidden rounded-full bg-white/25">
                    <div
                      class="h-full rounded-full bg-white"
                      :style="{ width: `${currentSlide.progressPercent}%` }"
                    />
                  </div>
                  <span class="text-[10px] tabular-nums text-white/75">
                    {{ currentSlide.progressPercent }}%
                  </span>
                </div>
              </div>
            </div>
          </div>
        </div>

        <!-- Right: High-Density Up-Next / Quick Picks Panel (Desktop >=1024px) -->
        <div
          v-if="hasSidePanel"
          class="hidden flex-col justify-between rounded-2xl bg-card/90 p-3 ring-1 ring-border/60 lg:col-span-5 lg:flex"
        >
          <!-- Mode 1: Continue Watching / Reading right beside Spotlight -->
          <template v-if="resumeShelf && resumeShelf.items.length > 0">
            <div class="mb-1.5 flex items-center justify-between gap-2 px-1">
              <span class="text-xs font-semibold text-foreground">
                {{ resumeShelf.title }}
              </span>
              <RouterLink
                v-if="resumeShelf.seeAllTo"
                :to="resumeShelf.seeAllTo"
                class="inline-flex items-center gap-0.5 text-[11px] font-medium text-muted-foreground transition-colors hover:text-foreground"
              >
                <span>{{ t('domainUi.exploreViewAll') }}</span>
                <LuChevronRight class="size-3" aria-hidden="true" />
              </RouterLink>
            </div>
            <div class="flex flex-1 flex-col justify-center gap-1">
              <RouterLink
                v-for="item in resumeShelf.items.slice(0, 3)"
                :key="`side-cw-${item.key}`"
                :to="item.to!"
                class="group flex items-center gap-2.5 rounded-lg p-1.5 transition-colors hover:bg-accent/70"
              >
                <div
                  class="relative shrink-0 overflow-hidden rounded-md bg-muted"
                  :class="item.aspect === 'video' ? 'w-16 aspect-video' : 'w-8 aspect-[2/3]'"
                >
                  <MediaCoverImage
                    :src="item.coverUrl"
                    :alt="item.title"
                    :aspect-class="item.aspect === 'video' ? 'aspect-video' : 'aspect-[2/3]'"
                    rounded="rounded-md"
                    cover-style="plain"
                    :fallback-icon="domainFallbackIcon"
                  />
                </div>
                <div class="min-w-0 flex-1">
                  <p class="truncate text-xs font-medium text-foreground group-hover:text-primary">
                    {{ item.title }}
                  </p>
                  <div class="flex items-center gap-1.5 text-[11px] text-muted-foreground">
                    <span v-if="item.subtitle" class="truncate">{{ item.subtitle }}</span>
                    <span v-if="item.meta" class="ml-auto shrink-0 tabular-nums text-[10px]">
                      {{ item.meta }}
                    </span>
                  </div>
                </div>
              </RouterLink>
            </div>
          </template>

          <!-- Mode 2: Quick Featured Picks (when no Continue items) -->
          <template v-else>
            <div class="mb-1.5 flex items-center justify-between gap-2 px-1">
              <span class="text-xs font-semibold text-foreground">
                {{ t('domainUi.exploreFeaturedBadge') }}
              </span>
            </div>
            <div class="flex flex-1 flex-col justify-center gap-1">
              <button
                v-for="sl in sideQuickSlides"
                :key="`side-pick-${sl.key}`"
                type="button"
                class="group flex w-full cursor-pointer items-center gap-2.5 rounded-lg p-1.5 text-left transition-colors hover:bg-accent/70"
                @click="handleHeroPrimary(sl)"
              >
                <div
                  class="relative shrink-0 overflow-hidden rounded-md bg-muted"
                  :class="
                    sl.coverAspect === 'square'
                      ? 'w-10 aspect-square'
                      : sl.coverAspect === 'video'
                        ? 'w-16 aspect-video'
                        : 'w-8 aspect-[2/3]'
                  "
                >
                  <MediaCoverImage
                    :src="sl.coverUrl"
                    :alt="sl.title"
                    :aspect-class="coverAspectClass(sl.coverAspect)"
                    rounded="rounded-md"
                    cover-style="plain"
                    :fallback-icon="domainFallbackIcon"
                  />
                </div>
                <div class="min-w-0 flex-1">
                  <div class="flex items-center gap-1.5">
                    <p class="min-w-0 flex-1 truncate text-xs font-medium text-foreground group-hover:text-primary">
                      {{ sl.title }}
                    </p>
                    <span
                      v-if="sl.rating != null"
                      class="shrink-0 text-[10px] font-semibold tabular-nums text-amber-500"
                    >
                      ★ {{ sl.rating.toFixed(1) }}
                    </span>
                  </div>
                  <p v-if="sl.meta" class="truncate text-[11px] text-muted-foreground">
                    {{ sl.meta }}
                  </p>
                </div>
                <LuChevronRight class="size-3.5 shrink-0 text-muted-foreground/60 group-hover:text-foreground" aria-hidden="true" />
              </button>
            </div>
          </template>
        </div>
      </section>

      <!-- Empty Onboarding Hero (when library has no items yet) -->
      <section
        v-else
        class="relative overflow-hidden rounded-2xl bg-gradient-to-br from-card via-card to-muted/70 px-6 py-12 text-center ring-1 ring-border/60 sm:px-10 sm:py-16"
      >
        <div class="mx-auto flex max-w-lg flex-col items-center gap-4">
          <div class="flex size-14 items-center justify-center rounded-2xl bg-primary/12 text-primary">
            <component :is="domainFallbackIcon" class="size-7" aria-hidden="true" />
          </div>
          <div class="space-y-1.5">
            <h2 class="text-xl font-semibold tracking-tight text-foreground">
              {{ t('domainUi.emptyDomainTitle', { domain: t(`app.domains.${domain}`) }) }}
            </h2>
            <p class="text-sm text-muted-foreground">
              {{ authStore.isAdmin ? t('domainUi.emptyAdminDesc') : t('domainUi.emptyMemberDesc') }}
            </p>
          </div>
          <div class="flex flex-wrap items-center justify-center gap-2.5 pt-2">
            <Button
              v-if="poolLibraries.length > 0"
              size="sm"
              class="rounded-full px-5"
              @click="emit('enter-pool', null)"
            >
              <LuDatabase class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ t('domainUi.browsePoolBtn') }}</span>
            </Button>
            <Button
              v-if="enabledOnlineSources.length > 0"
              size="sm"
              variant="secondary"
              class="rounded-full px-5"
              @click="emit('enter-plugin', null)"
            >
              <LuGlobe class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ t('domainUi.exploreAllOnlinePill') }}</span>
            </Button>
            <Button
              v-if="hasStoreSupport"
              size="sm"
              variant="outline"
              class="rounded-full px-5"
              :to="`/${domain}/settings/store`"
            >
              <LuStore class="size-4 shrink-0" aria-hidden="true" />
              <span>{{ t('settings.navDomainStore') }}</span>
            </Button>
            <Button
              v-if="authStore.isAdmin"
              size="sm"
              variant="outline"
              class="rounded-full px-5"
              :to="`/${domain}/settings/libraries`"
            >
              <span>{{ t('domainUi.addLibraryBtn') }}</span>
            </Button>
          </div>
        </div>
      </section>

      <!-- 3. High-Density Horizontal Content Shelves -->
      <section
        v-for="shelf in visibleShelves"
        :key="shelf.key"
        class="space-y-2.5"
        :class="hideShelfOnDesktop(shelf) ? 'lg:hidden' : ''"
      >
        <div class="flex items-center justify-between gap-3">
          <div class="flex min-w-0 items-center gap-2">
            <h2 class="truncate text-base font-semibold tracking-tight text-foreground sm:text-lg">
              {{ shelf.title }}
            </h2>
            <RouterLink
              v-if="shelf.seeAllTo"
              :to="shelf.seeAllTo"
              class="inline-flex shrink-0 items-center gap-0.5 text-xs font-medium text-muted-foreground transition-colors hover:text-foreground"
            >
              <span>{{ t('domainUi.exploreViewAll') }}</span>
              <LuChevronRight class="size-3.5" aria-hidden="true" />
            </RouterLink>
          </div>

          <div class="hidden items-center gap-1 sm:flex">
            <button
              type="button"
              :aria-label="t('domainUi.exploreScrollLeft')"
              class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
              @click="scrollShelf(shelf.key, -1)"
            >
              <LuChevronLeft class="size-3.5" aria-hidden="true" />
            </button>
            <button
              type="button"
              :aria-label="t('domainUi.exploreScrollRight')"
              class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
              @click="scrollShelf(shelf.key, 1)"
            >
              <LuChevronRight class="size-3.5" aria-hidden="true" />
            </button>
          </div>
        </div>

        <!-- Compact Horizontal Resume Strip (Continue Watching / Reading) -->
        <div
          v-if="shelf.layout === 'compact-resume'"
          :ref="(el) => setShelfRef(shelf.key, el)"
          class="-mx-4 flex snap-x snap-mandatory gap-2.5 overflow-x-auto px-4 pb-1 scroll-smooth [scrollbar-width:none] sm:mx-0 sm:gap-3 sm:px-0 [&::-webkit-scrollbar]:hidden"
        >
          <RouterLink
            v-for="item in shelf.items"
            :key="item.key"
            :to="item.to!"
            class="group flex w-60 shrink-0 snap-start items-center gap-2.5 rounded-xl bg-card/90 p-2 ring-1 ring-border/50 transition-colors hover:bg-accent/60 sm:w-68"
          >
            <div
              class="relative shrink-0 overflow-hidden rounded-lg bg-muted"
              :class="item.aspect === 'video' ? 'w-26 aspect-video sm:w-28' : 'w-12 aspect-[2/3]'"
            >
              <MediaCoverImage
                :src="item.coverUrl"
                :alt="item.title"
                :aspect-class="item.aspect === 'video' ? 'aspect-video' : 'aspect-[2/3]'"
                rounded="rounded-lg"
                cover-style="plain"
                :fallback-icon="domainFallbackIcon"
                class="transition-transform duration-300 group-hover:scale-[1.04]"
              >
                <span
                  v-if="item.badgeTopLeft && item.aspect === 'video'"
                  class="pointer-events-none absolute top-1 left-1 rounded bg-black/70 px-1 py-0.5 font-mono text-[9px] font-medium leading-none text-white backdrop-blur-xs"
                >
                  {{ item.badgeTopLeft }}
                </span>
                <div
                  class="pointer-events-none absolute inset-0 flex items-center justify-center bg-black/25 opacity-0 transition-opacity group-hover:opacity-100"
                >
                  <span class="flex size-7 items-center justify-center rounded-full bg-white/90 text-neutral-950 shadow">
                    <LuPlay class="ml-0.5 size-3.5 fill-current" aria-hidden="true" />
                  </span>
                </div>
              </MediaCoverImage>
            </div>
            <div class="flex min-w-0 flex-1 flex-col gap-1">
              <p class="truncate text-xs font-semibold text-foreground transition-colors group-hover:text-primary sm:text-[13px]">
                {{ item.title }}
              </p>
              <p v-if="item.subtitle" class="truncate text-[11px] text-muted-foreground">
                {{ item.subtitle }}
              </p>
              <div
                v-if="item.progressPercent != null && item.progressPercent > 0"
                class="flex items-center gap-2 pt-0.5"
              >
                <div class="h-1 flex-1 overflow-hidden rounded-full bg-muted">
                  <div
                    class="h-full rounded-full bg-primary"
                    :style="{ width: `${item.progressPercent}%` }"
                  />
                </div>
                <span
                  v-if="item.meta"
                  class="shrink-0 text-[10px] font-medium tabular-nums text-muted-foreground"
                >
                  {{ item.meta }}
                </span>
              </div>
              <p
                v-else-if="item.meta"
                class="truncate text-[10px] tabular-nums text-muted-foreground"
              >
                {{ item.meta }}
              </p>
            </div>
          </RouterLink>
        </div>

        <!-- Standard Compact Poster / Square Shelf -->
        <div
          v-else
          :ref="(el) => setShelfRef(shelf.key, el)"
          class="-mx-4 flex snap-x snap-mandatory gap-2.5 overflow-x-auto px-4 pb-1.5 scroll-smooth [scrollbar-width:none] sm:mx-0 sm:gap-3 sm:px-0 [&::-webkit-scrollbar]:hidden"
        >
          <template v-for="item in shelf.items" :key="item.key">
            <RouterLink
              v-if="item.to"
              :to="item.to"
              class="group flex shrink-0 snap-start flex-col gap-1.5 outline-none"
              :class="cardWidthClass(item.aspect)"
            >
              <div
                class="relative w-full overflow-hidden rounded-xl bg-muted shadow-xs ring-1 ring-border/40 transition-shadow duration-200 group-hover:shadow-md"
                :class="coverAspectClass(item.aspect)"
              >
                <MediaCoverImage
                  :src="item.coverUrl"
                  :alt="item.title"
                  :aspect-class="coverAspectClass(item.aspect)"
                  rounded="rounded-xl"
                  cover-style="plain"
                  :fallback-icon="domainFallbackIcon"
                  class="transition-transform duration-300 group-hover:scale-[1.03]"
                >
                  <span
                    v-if="item.badgeTopLeft"
                    class="pointer-events-none absolute top-1.5 left-1.5 rounded bg-black/65 px-1.5 py-0.5 font-mono text-[10px] font-medium leading-none text-white backdrop-blur-xs"
                  >
                    {{ item.badgeTopLeft }}
                  </span>
                  <span
                    v-if="item.badgeTopRight"
                    class="pointer-events-none absolute top-1.5 right-1.5 rounded bg-black/70 px-1.5 py-0.5 text-[10px] font-semibold leading-none tabular-nums backdrop-blur-xs"
                    :class="item.badgeTopRight.startsWith('★') ? 'text-amber-300' : 'text-white'"
                  >
                    {{ item.badgeTopRight }}
                  </span>
                  <div
                    v-if="item.progressPercent != null && item.progressPercent > 0"
                    class="pointer-events-none absolute right-1.5 bottom-1.5 left-1.5 h-1 overflow-hidden rounded-full bg-black/50 backdrop-blur-xs"
                  >
                    <div
                      class="h-full rounded-full bg-white"
                      :style="{ width: `${item.progressPercent}%` }"
                    />
                  </div>
                </MediaCoverImage>
              </div>
              <div class="min-w-0 space-y-0.5 px-0.5">
                <p
                  class="truncate text-[13px] font-medium text-foreground transition-colors group-hover:text-primary"
                >
                  {{ item.title }}
                </p>
                <p v-if="item.subtitle" class="truncate text-[11px] text-muted-foreground">
                  {{ item.subtitle }}
                </p>
              </div>
            </RouterLink>

            <button
              v-else
              type="button"
              class="group flex shrink-0 cursor-pointer snap-start flex-col gap-1.5 text-left outline-none"
              :class="cardWidthClass(item.aspect)"
              @click="handleShelfItemClick(item)"
            >
              <div
                class="relative w-full overflow-hidden rounded-xl bg-muted shadow-xs ring-1 ring-border/40 transition-shadow duration-200 group-hover:shadow-md"
                :class="coverAspectClass(item.aspect)"
              >
                <MediaCoverImage
                  :src="item.coverUrl"
                  :alt="item.title"
                  :aspect-class="coverAspectClass(item.aspect)"
                  rounded="rounded-xl"
                  cover-style="plain"
                  :fallback-icon="domainFallbackIcon"
                  class="transition-transform duration-300 group-hover:scale-[1.03]"
                >
                  <span
                    v-if="item.badgeTopRight"
                    class="pointer-events-none absolute top-1.5 right-1.5 rounded bg-black/65 px-1.5 py-0.5 text-[10px] font-semibold leading-none tabular-nums text-white backdrop-blur-xs"
                  >
                    {{ item.badgeTopRight }}
                  </span>
                  <div
                    class="pointer-events-none absolute right-1.5 bottom-1.5 flex size-7 items-center justify-center rounded-full bg-black/65 text-white opacity-0 backdrop-blur-xs transition-opacity group-hover:opacity-100"
                  >
                    <LuPlay class="ml-0.5 size-3.5 fill-current" aria-hidden="true" />
                  </div>
                </MediaCoverImage>
              </div>
              <div class="min-w-0 space-y-0.5 px-0.5">
                <p
                  class="truncate text-[13px] font-medium text-foreground transition-colors group-hover:text-primary"
                >
                  {{ item.title }}
                </p>
                <p v-if="item.subtitle" class="truncate text-[11px] text-muted-foreground">
                  {{ item.subtitle }}
                </p>
              </div>
            </button>
          </template>
        </div>
      </section>
    </template>
  </div>
</template>
