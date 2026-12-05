<script setup lang="ts">
import { computed, type Component } from 'vue'
import { useI18n } from 'vue-i18n'
import { RouterLink } from 'vue-router'
import {
  LuBookOpen,
  LuCheck,
  LuChevronLeft,
  LuChevronRight,
  LuCloud,
  LuDatabase,
  LuDisc3,
  LuFilm,
  LuGlobe,
  LuImage,
  LuLoader2,
  LuPlay,
  LuPlus,
  LuSettings,
  LuSparkles,
  LuStore,
} from 'vue-icons-plus/lu'
import type { RemoteSourceSummaryDto } from '@/api/appHost'
import type { OnlineSourceSummaryDto } from '@/components/online-sources/types'
import { Button, MediaCoverImage, Skeleton } from '@/components/ui'
import { useAuthStore } from '@/stores/auth'
import type { CoreLibraryDto, MediaKind } from '@/types/api'
import type {
  ExplorePoolPreviewItem,
  ExploreShelf,
  ExploreShelfItem,
} from './useExploreHomeData'

const props = defineProps<{
  domain: MediaKind
  loading: boolean
  error: string | null
  shelves: readonly ExploreShelf[]
  poolCovers: Readonly<Record<string, string | null>>
  poolPreview: readonly ExplorePoolPreviewItem[]
  bindingIds: ReadonlySet<string>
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
  'bind-pool-item': [item: ExplorePoolPreviewItem]
}>()

const { t } = useI18n()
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

const totalSourceCards = computed(() => {
  let n = props.poolLibraries.length + props.remoteSources.length + enabledOnlineSources.value.length
  if (enabledOnlineSources.value.length > 1) n += 1
  return n
})

const hasAnySources = computed(() => totalSourceCards.value > 0)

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

function handleShelfItemClick(item: ExploreShelfItem): void {
  if (item.onClick) {
    item.onClick()
  }
}

function cardWidthClass(aspect: ExploreShelfItem['aspect']): string {
  if (aspect === 'video') return 'w-[74vw] max-w-[272px] sm:w-64'
  if (aspect === 'square') return 'w-[38vw] max-w-[152px] sm:w-36 md:w-40'
  return 'w-[31vw] min-w-[112px] max-w-[144px] sm:w-32 md:w-36 lg:w-40'
}

function coverAspectClass(aspect: ExploreShelfItem['aspect']): string {
  if (aspect === 'video') return 'aspect-video'
  if (aspect === 'square') return 'aspect-square'
  return 'aspect-[2/3]'
}
</script>

<template>
  <div class="space-y-6">
    <!-- 1. Jellyfin-Style "Remote Sources / My Media" 16:9 Cover Row -->
    <section class="space-y-2.5">
      <div class="flex items-center justify-between gap-3">
        <div class="flex min-w-0 items-center gap-2">
          <h2 class="truncate text-base font-semibold tracking-tight text-foreground sm:text-lg">
            {{ t('domainUi.exploreRemoteSectionTitle') }}
          </h2>
          <RouterLink
            v-if="hasStoreSupport"
            :to="`/${domain}/settings/store`"
            class="inline-flex shrink-0 items-center gap-1 rounded-full px-2 py-0.5 text-xs font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
          >
            <LuStore class="size-3.5" aria-hidden="true" />
            <span>{{ t('settings.navDomainStore') }}</span>
          </RouterLink>
          <RouterLink
            :to="`/${domain}/settings/sources`"
            class="inline-flex shrink-0 items-center gap-1 rounded-full px-2 py-0.5 text-xs font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
          >
            <LuSettings class="size-3.5" aria-hidden="true" />
            <span>{{ t('domainUi.manageSourcesEntry') }}</span>
          </RouterLink>
        </div>

        <div v-if="totalSourceCards > 3" class="hidden items-center gap-1 sm:flex">
          <button
            type="button"
            :aria-label="t('domainUi.exploreScrollLeft')"
            class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
            @click="scrollShelf('remote-sources-row', -1)"
          >
            <LuChevronLeft class="size-3.5" aria-hidden="true" />
          </button>
          <button
            type="button"
            :aria-label="t('domainUi.exploreScrollRight')"
            class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
            @click="scrollShelf('remote-sources-row', 1)"
          >
            <LuChevronRight class="size-3.5" aria-hidden="true" />
          </button>
        </div>
      </div>

      <div
        v-if="hasAnySources"
        :ref="(el) => setShelfRef('remote-sources-row', el)"
        class="-mx-4 flex snap-x snap-mandatory gap-3.5 overflow-x-auto px-4 pb-1.5 scroll-smooth [scrollbar-width:none] sm:mx-0 sm:px-0 [&::-webkit-scrollbar]:hidden"
      >
        <!-- Local Mounted Pool Libraries (Jellyfin My Media 16:9 Cards with First Series Cover) -->
        <button
          v-for="lib in poolLibraries"
          :key="`pool-${lib.id}`"
          type="button"
          class="group flex w-[66vw] max-w-[232px] shrink-0 cursor-pointer snap-start flex-col gap-1.5 text-left outline-none sm:w-56"
          @click="emit('enter-pool', lib.id)"
        >
          <div
            class="relative aspect-video w-full overflow-hidden rounded-xl bg-muted shadow-xs ring-1 ring-border/50 transition-shadow duration-200 group-hover:shadow-md"
          >
            <MediaCoverImage
              :src="poolCovers[lib.id] ?? null"
              :alt="lib.name"
              aspect-class="aspect-video"
              rounded="rounded-xl"
              cover-style="plain"
              :fallback-icon="domainFallbackIcon"
              fallback-icon-class="size-8 text-muted-foreground/45"
              class="transition-transform duration-300 group-hover:scale-[1.04]"
            >
              <div
                class="pointer-events-none absolute inset-0 bg-gradient-to-t from-black/55 via-transparent to-transparent"
              />
              <span
                v-if="lib.item_count > 0"
                class="pointer-events-none absolute right-2 bottom-1.5 rounded bg-black/65 px-1.5 py-0.5 text-[10px] font-medium tabular-nums text-white backdrop-blur-xs"
              >
                {{ lib.item_count }}
              </span>
            </MediaCoverImage>
          </div>
          <p
            class="truncate px-0.5 text-center text-[13px] font-medium text-foreground transition-colors group-hover:text-primary"
          >
            {{ lib.name }}
          </p>
        </button>

        <!-- Remote Protocol Servers (OPDS / Subsonic / Jellyfin) -->
        <button
          v-for="srv in remoteSources"
          :key="`remote-${srv.id}`"
          type="button"
          class="group flex w-48 shrink-0 cursor-pointer snap-start flex-col gap-1.5 text-left outline-none sm:w-56"
          @click="emit('enter-remote', srv.id)"
        >
          <div
            class="relative flex aspect-video w-full items-center justify-center overflow-hidden rounded-xl bg-gradient-to-br from-primary/20 via-card to-muted shadow-xs ring-1 ring-border/50 transition-all duration-200 group-hover:shadow-md"
          >
            <LuCloud class="size-8 text-primary/80 transition-transform duration-300 group-hover:scale-110" aria-hidden="true" />
            <span
              class="pointer-events-none absolute right-2 bottom-1.5 rounded bg-black/55 px-1.5 py-0.5 font-mono text-[10px] font-medium uppercase text-white"
            >
              {{ srv.protocol }}
            </span>
          </div>
          <p
            class="truncate px-0.5 text-center text-[13px] font-medium text-foreground transition-colors group-hover:text-primary"
          >
            {{ srv.name }}
          </p>
        </button>

        <!-- All Enabled Online Plugins Aggregate Card -->
        <button
          v-if="enabledOnlineSources.length > 1"
          type="button"
          class="group flex w-48 shrink-0 cursor-pointer snap-start flex-col gap-1.5 text-left outline-none sm:w-56"
          @click="emit('enter-plugin', null)"
        >
          <div
            class="relative flex aspect-video w-full items-center justify-center overflow-hidden rounded-xl bg-gradient-to-br from-primary/25 via-primary/10 to-muted shadow-xs ring-1 ring-border/50 transition-all duration-200 group-hover:shadow-md"
          >
            <LuGlobe class="size-8 text-primary transition-transform duration-300 group-hover:scale-110" aria-hidden="true" />
            <span
              class="pointer-events-none absolute right-2 bottom-1.5 rounded bg-black/55 px-1.5 py-0.5 text-[10px] font-medium tabular-nums text-white"
            >
              {{ enabledOnlineSources.length }}
            </span>
          </div>
          <p
            class="truncate px-0.5 text-center text-[13px] font-medium text-foreground transition-colors group-hover:text-primary"
          >
            {{ t('domainUi.exploreAllOnlinePill') }}
          </p>
        </button>

        <!-- Individual Enabled Online Plugin Cards -->
        <button
          v-for="src in enabledOnlineSources"
          :key="`src-${src.id}`"
          type="button"
          class="group flex w-48 shrink-0 cursor-pointer snap-start flex-col gap-1.5 text-left outline-none sm:w-56"
          @click="emit('enter-plugin', src.id)"
        >
          <div
            class="relative flex aspect-video w-full items-center justify-center overflow-hidden rounded-xl bg-gradient-to-br from-secondary/80 via-card to-muted shadow-xs ring-1 ring-border/50 transition-all duration-200 group-hover:shadow-md"
          >
            <LuSparkles class="size-7 text-muted-foreground transition-transform duration-300 group-hover:scale-110 group-hover:text-primary" aria-hidden="true" />
            <span
              v-if="src.group_name"
              class="pointer-events-none absolute right-2 bottom-1.5 max-w-28 truncate rounded bg-black/55 px-1.5 py-0.5 text-[10px] font-medium text-white"
            >
              {{ src.group_name }}
            </span>
          </div>
          <p
            class="truncate px-0.5 text-center text-[13px] font-medium text-foreground transition-colors group-hover:text-primary"
          >
            {{ src.name }}
          </p>
        </button>
      </div>

      <!-- Empty Remote Sources Row (same 16:9 Jellyfin card dimensions so all 4 domains look unified) -->
      <div
        v-else
        class="-mx-4 flex snap-x snap-mandatory gap-3.5 overflow-x-auto px-4 pb-1.5 sm:mx-0 sm:px-0"
      >
        <RouterLink
          v-if="authStore.isAdmin"
          :to="`/${domain}/settings/libraries`"
          class="group flex w-48 shrink-0 snap-start flex-col gap-1.5 outline-none sm:w-56"
        >
          <div
            class="flex aspect-video w-full flex-col items-center justify-center gap-1.5 rounded-xl border border-dashed border-border/80 bg-card/55 text-muted-foreground transition-all duration-200 group-hover:border-primary/50 group-hover:bg-muted/60 group-hover:text-primary"
          >
            <LuPlus class="size-6 transition-transform duration-200 group-hover:scale-110" aria-hidden="true" />
          </div>
          <p
            class="truncate px-0.5 text-center text-[13px] font-medium text-muted-foreground transition-colors group-hover:text-primary"
          >
            {{ t('domainUi.addLibraryBtn') }}
          </p>
        </RouterLink>

        <RouterLink
          v-if="hasStoreSupport"
          :to="`/${domain}/settings/store`"
          class="group flex w-48 shrink-0 snap-start flex-col gap-1.5 outline-none sm:w-56"
        >
          <div
            class="flex aspect-video w-full flex-col items-center justify-center gap-1.5 rounded-xl border border-dashed border-border/80 bg-card/55 text-muted-foreground transition-all duration-200 group-hover:border-primary/50 group-hover:bg-muted/60 group-hover:text-primary"
          >
            <LuStore class="size-6 transition-transform duration-200 group-hover:scale-110" aria-hidden="true" />
          </div>
          <p
            class="truncate px-0.5 text-center text-[13px] font-medium text-muted-foreground transition-colors group-hover:text-primary"
          >
            {{ t('settings.navDomainStore') }}
          </p>
        </RouterLink>

        <RouterLink
          v-else
          :to="`/${domain}/settings/sources`"
          class="group flex w-48 shrink-0 snap-start flex-col gap-1.5 outline-none sm:w-56"
        >
          <div
            class="flex aspect-video w-full flex-col items-center justify-center gap-1.5 rounded-xl border border-dashed border-border/80 bg-card/55 text-muted-foreground transition-all duration-200 group-hover:border-primary/50 group-hover:bg-muted/60 group-hover:text-primary"
          >
            <LuSettings class="size-6 transition-transform duration-200 group-hover:scale-110" aria-hidden="true" />
          </div>
          <p
            class="truncate px-0.5 text-center text-[13px] font-medium text-muted-foreground transition-colors group-hover:text-primary"
          >
            {{ t('domainUi.manageSourcesEntry') }}
          </p>
        </RouterLink>
      </div>
    </section>

    <!-- Loading Skeleton -->
    <div v-if="loading && shelves.length === 0" class="space-y-5">
      <div class="space-y-2.5">
        <Skeleton class="h-5 w-24 rounded-md" />
        <div class="flex gap-3 overflow-hidden">
          <Skeleton
            v-for="i in 7"
            :key="`sk-card-${i}`"
            class="shrink-0 rounded-xl"
            :class="domain === 'music' ? 'aspect-square w-32 sm:w-36' : 'aspect-[2/3] w-28 sm:w-34'"
          />
        </div>
      </div>
    </div>

    <!-- Error State -->
    <div
      v-else-if="error && shelves.length === 0"
      class="flex flex-col items-center justify-center gap-3 rounded-2xl bg-card/70 px-6 py-12 text-center"
    >
      <p class="text-sm text-muted-foreground">{{ error }}</p>
      <Button size="sm" variant="secondary" @click="emit('retry')">
        {{ t('common.retry') }}
      </Button>
    </div>

    <template v-else>
      <!-- Empty Onboarding State (only when neither personal shelves nor remote pool previews exist) -->
      <section
        v-if="shelves.length === 0 && poolPreview.length === 0"
        class="rounded-2xl bg-card/70 px-6 py-10 text-center ring-1 ring-border/60"
      >
        <div class="mx-auto flex max-w-md flex-col items-center gap-3">
          <div class="flex size-12 items-center justify-center rounded-xl bg-primary/12 text-primary">
            <component :is="domainFallbackIcon" class="size-6" aria-hidden="true" />
          </div>
          <div class="space-y-1">
            <h3 class="text-base font-semibold text-foreground">
              {{ t('domainUi.emptyDomainTitle', { domain: t(`app.domains.${domain}`) }) }}
            </h3>
            <p class="text-xs text-muted-foreground">
              {{ authStore.isAdmin ? t('domainUi.emptyAdminDesc') : t('domainUi.emptyMemberDesc') }}
            </p>
          </div>
          <div class="flex flex-wrap items-center justify-center gap-2 pt-1">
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
              :to="`/${domain}/settings/libraries`"
            >
              <span>{{ t('domainUi.addLibraryBtn') }}</span>
            </Button>
          </div>
        </div>
      </section>

      <!-- 2. Horizontal Content Shelves (Continue Watching/Reading + Latest Shows/Movies/etc.) -->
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
                    class="pointer-events-none absolute right-1.5 flex size-7 items-center justify-center rounded-full bg-black/65 text-white opacity-0 backdrop-blur-xs transition-opacity group-hover:opacity-100"
                    :class="item.progressPercent != null && item.progressPercent > 0 ? 'bottom-3.5' : 'bottom-1.5'"
                  >
                    <LuPlay class="ml-0.5 size-3.5 fill-current" aria-hidden="true" />
                  </div>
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
            </button>
          </template>
        </div>
      </section>

      <!-- 3. From Remote Libraries (Unbound Preview with One-Click Bind) -->
      <section v-if="poolPreview.length > 0" class="space-y-2.5">
        <div class="flex items-center justify-between gap-3">
          <div class="flex min-w-0 items-center gap-2">
            <h2 class="truncate text-base font-semibold tracking-tight text-foreground sm:text-lg">
              {{ t('domainUi.explorePoolPreviewTitle') }}
            </h2>
            <button
              type="button"
              class="inline-flex shrink-0 cursor-pointer items-center gap-0.5 text-xs font-medium text-muted-foreground transition-colors hover:text-foreground"
              @click="emit('enter-pool', null)"
            >
              <span>{{ t('domainUi.exploreViewAll') }}</span>
              <LuChevronRight class="size-3.5" aria-hidden="true" />
            </button>
          </div>
          <div v-if="poolPreview.length > 4" class="hidden items-center gap-1 sm:flex">
            <button
              type="button"
              :aria-label="t('domainUi.exploreScrollLeft')"
              class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
              @click="scrollShelf('video-pool-preview', -1)"
            >
              <LuChevronLeft class="size-3.5" aria-hidden="true" />
            </button>
            <button
              type="button"
              :aria-label="t('domainUi.exploreScrollRight')"
              class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
              @click="scrollShelf('video-pool-preview', 1)"
            >
              <LuChevronRight class="size-3.5" aria-hidden="true" />
            </button>
          </div>
        </div>

        <div
          :ref="(el) => setShelfRef('video-pool-preview', el)"
          class="-mx-4 flex snap-x snap-mandatory gap-3 overflow-x-auto px-4 pb-1.5 scroll-smooth [scrollbar-width:none] sm:mx-0 sm:gap-3.5 sm:px-0 [&::-webkit-scrollbar]:hidden"
        >
          <div
            v-for="item in poolPreview"
            :key="`pool-prev-${item.id}`"
            class="group flex w-[31vw] min-w-[112px] max-w-[144px] shrink-0 snap-start flex-col gap-1.5 sm:w-32 md:w-36 lg:w-40"
          >
            <div
              class="relative aspect-[2/3] w-full overflow-hidden rounded-xl bg-muted shadow-xs ring-1 ring-border/40"
            >
              <MediaCoverImage
                :src="item.coverUrl"
                :alt="item.title"
                aspect-class="aspect-[2/3]"
                rounded="rounded-xl"
                cover-style="plain"
                :fallback-icon="domainFallbackIcon"
                class="cursor-pointer transition-transform duration-300 group-hover:scale-[1.03]"
                @click="emit('enter-pool', item.libraryId)"
              >
                <span
                  v-if="item.badge"
                  class="pointer-events-none absolute top-1.5 right-1.5 rounded bg-black/70 px-1.5 py-0.5 text-[10px] font-semibold leading-none tabular-nums text-amber-300 backdrop-blur-xs"
                >
                  {{ item.badge }}
                </span>

                <button
                  type="button"
                  :disabled="item.bound || bindingIds.has(item.id)"
                  class="absolute right-1.5 bottom-1.5 inline-flex h-7 cursor-pointer items-center gap-1 rounded-full px-2.5 text-[11px] font-medium shadow-sm backdrop-blur-xs transition-all disabled:cursor-default"
                  :class="
                    item.bound
                      ? 'bg-emerald-600/90 text-white'
                      : 'bg-black/70 text-white hover:bg-primary hover:text-primary-foreground'
                  "
                  @click.stop="emit('bind-pool-item', item)"
                >
                  <LuLoader2
                    v-if="bindingIds.has(item.id)"
                    class="size-3 animate-spin"
                    aria-hidden="true"
                  />
                  <LuCheck v-else-if="item.bound" class="size-3" aria-hidden="true" />
                  <LuPlus v-else class="size-3" aria-hidden="true" />
                  <span>{{ item.bound ? t('pool.boundLabel') : t('pool.bindBtn') }}</span>
                </button>
              </MediaCoverImage>
            </div>
            <div class="min-w-0 space-y-0.5 px-0.5">
              <p class="truncate text-[13px] font-medium text-foreground">
                {{ item.title }}
              </p>
              <p v-if="item.subtitle" class="truncate text-[11px] text-muted-foreground">
                {{ item.subtitle }}
              </p>
            </div>
          </div>
        </div>
      </section>
    </template>
  </div>
</template>
