<script setup lang="ts">
import { computed, type Component } from 'vue'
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

function cardWidthClass(aspect: ExploreShelfItem['aspect']): string {
  if (aspect === 'video') return 'w-56 sm:w-64'
  if (aspect === 'square') return 'w-32 sm:w-36 md:w-40'
  return 'w-28 sm:w-32 md:w-36 lg:w-40'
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
      <div class="flex gap-3 overflow-hidden">
        <Skeleton v-for="i in 3" :key="`sk-feat-${i}`" class="h-[118px] w-[320px] shrink-0 rounded-xl" />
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
      <!-- 2. Compact Multi-Card Featured Strip (Never Stretched Full-Width) -->
      <section v-if="heroSlides.length > 0" class="space-y-2.5">
        <div class="flex items-center justify-between gap-3">
          <h2 class="truncate text-base font-semibold tracking-tight text-foreground sm:text-lg">
            {{ t('domainUi.exploreFeaturedBadge') }}
          </h2>
          <div v-if="heroSlides.length > 1" class="hidden items-center gap-1 sm:flex">
            <button
              type="button"
              :aria-label="t('domainUi.exploreScrollLeft')"
              class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
              @click="scrollShelf('featured-strip', -1)"
            >
              <LuChevronLeft class="size-3.5" aria-hidden="true" />
            </button>
            <button
              type="button"
              :aria-label="t('domainUi.exploreScrollRight')"
              class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
              @click="scrollShelf('featured-strip', 1)"
            >
              <LuChevronRight class="size-3.5" aria-hidden="true" />
            </button>
          </div>
        </div>

        <div
          :ref="(el) => setShelfRef('featured-strip', el)"
          class="-mx-4 flex snap-x snap-mandatory gap-3 overflow-x-auto px-4 pb-1 scroll-smooth [scrollbar-width:none] sm:mx-0 sm:px-0 [&::-webkit-scrollbar]:hidden"
        >
          <button
            v-for="slide in heroSlides"
            :key="slide.key"
            type="button"
            class="group relative flex w-[290px] shrink-0 cursor-pointer snap-start items-center gap-3 overflow-hidden rounded-xl bg-card/95 p-2.5 text-left ring-1 ring-border/60 transition-all duration-200 hover:bg-accent/60 hover:ring-border sm:w-[348px]"
            @click="handleHeroPrimary(slide)"
          >
            <!-- Subtle Ambient Tint Behind Card -->
            <div
              v-if="slide.coverUrl"
              class="pointer-events-none absolute inset-0 overflow-hidden opacity-12 transition-opacity group-hover:opacity-20"
            >
              <img
                :src="slide.coverUrl"
                alt=""
                class="h-full w-full scale-125 object-cover blur-2xl"
              />
            </div>

            <!-- Left Crisp Thumbnail -->
            <div
              class="relative z-10 shrink-0 overflow-hidden rounded-lg bg-muted shadow-xs ring-1 ring-border/40"
              :class="
                slide.coverAspect === 'video'
                  ? 'w-28 aspect-video'
                  : slide.coverAspect === 'square'
                    ? 'w-20 aspect-square'
                    : 'w-[68px] aspect-[2/3]'
              "
            >
              <MediaCoverImage
                :src="slide.coverUrl"
                :alt="slide.title"
                :aspect-class="coverAspectClass(slide.coverAspect)"
                rounded="rounded-lg"
                cover-style="plain"
                :fallback-icon="domainFallbackIcon"
                class="transition-transform duration-300 group-hover:scale-[1.04]"
              />
            </div>

            <!-- Right Metadata & Synopsis -->
            <div class="relative z-10 flex min-w-0 flex-1 flex-col gap-1">
              <div class="flex items-center gap-1.5">
                <h3 class="min-w-0 flex-1 truncate text-sm font-semibold text-foreground transition-colors group-hover:text-primary">
                  {{ slide.title }}
                </h3>
                <span
                  v-if="slide.rating != null"
                  class="inline-flex shrink-0 items-center gap-0.5 rounded bg-amber-500/15 px-1.5 py-0.5 text-[10px] font-semibold tabular-nums text-amber-500"
                >
                  <LuStar class="size-2.5 shrink-0 fill-current" aria-hidden="true" />
                  <span>{{ slide.rating.toFixed(1) }}</span>
                </span>
              </div>

              <p v-if="slide.meta" class="truncate text-[11px] text-muted-foreground">
                {{ slide.meta }}
              </p>

              <p
                v-if="slide.description"
                class="line-clamp-2 text-[11px] leading-snug text-muted-foreground/85"
              >
                {{ slide.description }}
              </p>
            </div>
          </button>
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

      <!-- 3. Horizontal Content Shelves (Always showing Continue Watching/Reading + Latest) -->
      <section
        v-for="shelf in shelves"
        :key="shelf.key"
        class="space-y-2.5"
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

        <div
          :ref="(el) => setShelfRef(shelf.key, el)"
          class="-mx-4 flex snap-x snap-mandatory gap-3 overflow-x-auto px-4 pb-1.5 scroll-smooth [scrollbar-width:none] sm:mx-0 sm:gap-3.5 sm:px-0 [&::-webkit-scrollbar]:hidden"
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
