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
  if (aspect === 'video') return 'w-60 sm:w-72'
  if (aspect === 'square') return 'w-36 sm:w-44'
  return 'w-32 sm:w-40 lg:w-44'
}

function coverAspectClass(aspect: ExploreShelfItem['aspect']): string {
  if (aspect === 'video') return 'aspect-video'
  if (aspect === 'square') return 'aspect-square'
  return 'aspect-[2/3]'
}
</script>

<template>
  <div class="space-y-8">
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
    <div v-if="loading && heroSlides.length === 0 && shelves.length === 0" class="space-y-8">
      <Skeleton class="h-[280px] w-full rounded-2xl sm:h-[360px]" />
      <div class="space-y-3">
        <Skeleton class="h-6 w-36 rounded-md" />
        <div class="flex gap-4 overflow-hidden">
          <Skeleton v-for="i in 6" :key="`sk-card-${i}`" class="aspect-[2/3] w-36 shrink-0 rounded-xl sm:w-44" />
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
      <!-- 2. Unframed Apple TV+ Style Immersive Hero Showcase -->
      <section
        v-if="currentSlide"
        class="group relative overflow-hidden rounded-2xl bg-neutral-950 text-white shadow-xl ring-1 ring-white/10"
        @mouseenter="heroPaused = true"
        @mouseleave="heroPaused = false"
        @focusin="heroPaused = true"
        @focusout="heroPaused = false"
      >
        <!-- Full-bleed Ambient Backdrop -->
        <div class="pointer-events-none absolute inset-0 overflow-hidden">
          <img
            v-if="currentSlide.coverUrl"
            :key="currentSlide.coverUrl"
            :src="currentSlide.coverUrl"
            alt=""
            class="h-full w-full scale-110 object-cover opacity-55 blur-2xl transition-all duration-700"
          />
          <div
            v-else
            class="h-full w-full bg-gradient-to-br from-neutral-800 via-neutral-900 to-neutral-950"
          />
          <!-- Multi-stop Cinematic Scrim -->
          <div class="absolute inset-0 bg-gradient-to-r from-black/90 via-black/65 to-black/30" />
          <div class="absolute inset-0 bg-gradient-to-t from-black/90 via-black/15 to-black/25" />
        </div>

        <!-- Hero Content Grid -->
        <div
          class="relative z-10 flex min-h-[260px] flex-col justify-end gap-6 p-6 sm:min-h-[340px] sm:flex-row sm:items-end sm:justify-between sm:p-8 lg:min-h-[380px] lg:p-10"
        >
          <div class="flex min-w-0 max-w-2xl flex-1 flex-col gap-3">
            <!-- Eyebrow Badge -->
            <div class="flex flex-wrap items-center gap-2">
              <span
                class="inline-flex items-center gap-1.5 rounded-full bg-white/14 px-2.5 py-0.5 text-[11px] font-medium tracking-wide text-white/95 backdrop-blur-md"
              >
                <span class="size-1.5 rounded-full bg-white" />
                {{ currentSlide.badge }}
              </span>
              <span
                v-if="currentSlide.rating != null"
                class="inline-flex items-center gap-1 rounded-full bg-amber-400/20 px-2.5 py-0.5 text-xs font-semibold tabular-nums text-amber-300 backdrop-blur-md"
              >
                <LuStar class="size-3 shrink-0 fill-current" aria-hidden="true" />
                <span>{{ currentSlide.rating.toFixed(1) }}</span>
              </span>
            </div>

            <!-- Display Title -->
            <h1
              class="line-clamp-2 text-2xl font-bold tracking-tight text-white sm:text-3xl lg:text-4xl"
            >
              {{ currentSlide.title }}
            </h1>

            <!-- Metadata Line -->
            <p v-if="currentSlide.meta" class="text-xs font-medium text-white/75 sm:text-sm">
              {{ currentSlide.meta }}
            </p>

            <!-- Synopsis -->
            <p
              v-if="currentSlide.description"
              class="line-clamp-2 text-xs leading-relaxed text-white/78 sm:line-clamp-3 sm:text-sm"
            >
              {{ currentSlide.description }}
            </p>

            <!-- Progress indicator for Continue Watching/Reading -->
            <div
              v-if="currentSlide.progressPercent != null && currentSlide.progressPercent > 0"
              class="flex max-w-xs items-center gap-2.5 pt-0.5"
            >
              <div class="h-1 flex-1 overflow-hidden rounded-full bg-white/25">
                <div
                  class="h-full rounded-full bg-white transition-all"
                  :style="{ width: `${currentSlide.progressPercent}%` }"
                />
              </div>
              <span class="text-[11px] font-medium tabular-nums text-white/75">
                {{ currentSlide.progressPercent }}%
              </span>
            </div>

            <!-- Apple TV Pill CTAs -->
            <div class="flex flex-wrap items-center gap-2.5 pt-1.5">
              <button
                type="button"
                class="inline-flex h-10 cursor-pointer items-center justify-center gap-2 rounded-full bg-white px-5 text-sm font-semibold text-neutral-950 shadow-md transition-transform duration-150 hover:bg-white/90 active:scale-[0.98]"
                @click="handleHeroPrimary(currentSlide)"
              >
                <LuPlay class="size-4 shrink-0 fill-current" aria-hidden="true" />
                <span>{{ currentSlide.primaryLabel }}</span>
              </button>

              <RouterLink
                v-if="currentSlide.detailTo && currentSlide.detailLabel"
                :to="currentSlide.detailTo"
                class="inline-flex h-10 items-center justify-center gap-2 rounded-full bg-white/15 px-5 text-sm font-medium text-white backdrop-blur-md transition-colors hover:bg-white/25"
              >
                <span>{{ currentSlide.detailLabel }}</span>
              </RouterLink>
            </div>
          </div>

          <!-- Right Floating Crisp Cover Artwork (Desktop/Tablet) -->
          <div
            v-if="currentSlide.coverUrl"
            class="hidden shrink-0 sm:block"
            :class="
              currentSlide.coverAspect === 'video'
                ? 'w-56 md:w-72'
                : currentSlide.coverAspect === 'square'
                  ? 'w-44 md:w-52'
                  : 'w-36 md:w-44 lg:w-48'
            "
          >
            <div
              class="overflow-hidden rounded-xl bg-black/40 shadow-2xl ring-1 ring-white/15"
              :class="coverAspectClass(currentSlide.coverAspect)"
            >
              <img
                :src="currentSlide.coverUrl"
                :alt="currentSlide.title"
                class="h-full w-full object-cover"
              />
            </div>
          </div>
        </div>

        <!-- Carousel Prev/Next Chevrons (Desktop Hover) -->
        <template v-if="heroSlides.length > 1">
          <button
            type="button"
            :aria-label="t('domainUi.explorePrevSlide')"
            class="absolute top-1/2 left-3 z-20 hidden size-9 -translate-y-1/2 cursor-pointer items-center justify-center rounded-full bg-black/45 text-white/90 opacity-0 backdrop-blur-md transition-all hover:bg-black/70 group-hover:opacity-100 sm:flex"
            @click="stepSlide(-1)"
          >
            <LuChevronLeft class="size-5" aria-hidden="true" />
          </button>
          <button
            type="button"
            :aria-label="t('domainUi.exploreNextSlide')"
            class="absolute top-1/2 right-3 z-20 hidden size-9 -translate-y-1/2 cursor-pointer items-center justify-center rounded-full bg-black/45 text-white/90 opacity-0 backdrop-blur-md transition-all hover:bg-black/70 group-hover:opacity-100 sm:flex"
            @click="stepSlide(1)"
          >
            <LuChevronRight class="size-5" aria-hidden="true" />
          </button>

          <!-- Minimalist Apple TV Pill Dots -->
          <div class="absolute right-6 bottom-4 z-20 flex items-center gap-1.5 sm:right-8">
            <button
              v-for="(sl, idx) in heroSlides"
              :key="`dot-${sl.key}`"
              type="button"
              :aria-label="sl.title"
              class="h-1.5 cursor-pointer rounded-full transition-all duration-300"
              :class="
                idx === activeSlideIndex
                  ? 'w-6 bg-white'
                  : 'w-1.5 bg-white/40 hover:bg-white/65'
              "
              @click="selectSlide(idx)"
            />
          </div>
        </template>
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

      <!-- 3. Minimalist Horizontal Content Shelves -->
      <section
        v-for="shelf in shelves"
        :key="shelf.key"
        class="space-y-3"
      >
        <div class="flex items-center justify-between gap-3">
          <div class="flex min-w-0 items-center gap-2">
            <h2 class="truncate text-lg font-semibold tracking-tight text-foreground sm:text-xl">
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
              class="inline-flex size-7 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
              @click="scrollShelf(shelf.key, -1)"
            >
              <LuChevronLeft class="size-4" aria-hidden="true" />
            </button>
            <button
              type="button"
              :aria-label="t('domainUi.exploreScrollRight')"
              class="inline-flex size-7 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
              @click="scrollShelf(shelf.key, 1)"
            >
              <LuChevronRight class="size-4" aria-hidden="true" />
            </button>
          </div>
        </div>

        <div
          :ref="(el) => setShelfRef(shelf.key, el)"
          class="-mx-4 flex snap-x snap-mandatory gap-3.5 overflow-x-auto px-4 pb-2 scroll-smooth [scrollbar-width:none] sm:mx-0 sm:gap-4 sm:px-0 [&::-webkit-scrollbar]:hidden"
        >
          <template v-for="item in shelf.items" :key="item.key">
            <RouterLink
              v-if="item.to"
              :to="item.to"
              class="group flex shrink-0 snap-start flex-col gap-2 outline-none"
              :class="cardWidthClass(item.aspect)"
            >
              <div
                class="relative w-full overflow-hidden rounded-xl bg-muted shadow-sm ring-1 ring-border/40 transition-shadow duration-200 group-hover:shadow-md"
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
                    class="pointer-events-none absolute top-2 left-2 rounded-md bg-black/65 px-1.5 py-0.5 font-mono text-[10px] font-medium text-white backdrop-blur-sm"
                  >
                    {{ item.badgeTopLeft }}
                  </span>
                  <span
                    v-if="item.badgeTopRight"
                    class="pointer-events-none absolute top-2 right-2 rounded-md bg-black/65 px-1.5 py-0.5 text-[10px] font-semibold tabular-nums text-white backdrop-blur-sm"
                  >
                    {{ item.badgeTopRight }}
                  </span>
                  <div
                    v-if="item.progressPercent != null && item.progressPercent > 0"
                    class="pointer-events-none absolute right-2 bottom-2 left-2 h-1 overflow-hidden rounded-full bg-black/50 backdrop-blur-sm"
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
                  class="truncate text-sm font-medium text-foreground transition-colors group-hover:text-primary"
                >
                  {{ item.title }}
                </p>
                <p v-if="item.subtitle" class="truncate text-xs text-muted-foreground">
                  {{ item.subtitle }}
                </p>
              </div>
            </RouterLink>

            <button
              v-else
              type="button"
              class="group flex shrink-0 cursor-pointer snap-start flex-col gap-2 text-left outline-none"
              :class="cardWidthClass(item.aspect)"
              @click="handleShelfItemClick(item)"
            >
              <div
                class="relative w-full overflow-hidden rounded-xl bg-muted shadow-sm ring-1 ring-border/40 transition-shadow duration-200 group-hover:shadow-md"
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
                    class="pointer-events-none absolute top-2 right-2 rounded-md bg-black/65 px-1.5 py-0.5 text-[10px] font-semibold tabular-nums text-white backdrop-blur-sm"
                  >
                    {{ item.badgeTopRight }}
                  </span>
                  <div
                    class="pointer-events-none absolute right-2 bottom-2 flex size-8 items-center justify-center rounded-full bg-black/65 text-white opacity-0 backdrop-blur-sm transition-opacity group-hover:opacity-100"
                  >
                    <LuPlay class="ml-0.5 size-3.5 fill-current" aria-hidden="true" />
                  </div>
                </MediaCoverImage>
              </div>
              <div class="min-w-0 space-y-0.5 px-0.5">
                <p
                  class="truncate text-sm font-medium text-foreground transition-colors group-hover:text-primary"
                >
                  {{ item.title }}
                </p>
                <p v-if="item.subtitle" class="truncate text-xs text-muted-foreground">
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
