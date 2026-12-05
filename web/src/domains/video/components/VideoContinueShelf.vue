<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import { RouterLink } from 'vue-router'
import { LuChevronLeft, LuChevronRight, LuFilm, LuPlay } from 'vue-icons-plus/lu'
import { MediaCoverImage } from '@/components/ui'
import { formatDuration } from '@/utils/format'
import { api as videoApi, buildPosterUrl } from '../api'
import type { VideoSummaryDto } from '../types'

const { t: globalT } = useGlobalI18n()

const items = ref<VideoSummaryDto[]>([])
const shelfRef = ref<HTMLElement | null>(null)
let seq = 0

function formatEpisodeTag(v: VideoSummaryDto): string {
  if (v.season_number != null && v.episode_number != null) {
    return `S${String(v.season_number).padStart(2, '0')}E${String(v.episode_number).padStart(2, '0')}`
  }
  if (v.episode_number != null) {
    return `E${String(v.episode_number).padStart(2, '0')}`
  }
  return ''
}

function computeProgress(v: VideoSummaryDto): number {
  const p = v.progress
  if (!p) return 0
  if (p.completed) return 100
  const dur = Math.max(1, v.duration_secs || p.duration_secs || 1)
  return Math.min(100, Math.max(0, Math.round((p.position_secs / dur) * 100)))
}

function formatRemaining(v: VideoSummaryDto): string {
  const p = v.progress
  if (!p || p.completed) return ''
  const total = v.duration_secs || p.duration_secs || 0
  if (total <= 0) return ''
  const remain = Math.max(0, Math.round(total - p.position_secs))
  return remain > 0 ? `-${formatDuration(remain)}` : ''
}

function scrollByStep(dir: -1 | 1): void {
  const el = shelfRef.value
  if (!el) return
  const step = Math.max(260, Math.round(el.clientWidth * 0.78))
  el.scrollBy({ left: step * dir, behavior: 'smooth' })
}

async function refresh(): Promise<void> {
  const current = ++seq
  try {
    const ov = await videoApi.homeOverview()
    if (current !== seq) return
    items.value = ov.continue_watching
  } catch {
    // non-fatal; keep existing items
  }
}

onMounted(() => {
  void refresh()
})

defineExpose({ refresh })
</script>

<template>
  <section v-if="items.length > 0" class="mb-4 space-y-2.5">
    <div class="flex items-center justify-between gap-2">
      <h2 class="text-sm font-semibold tracking-tight text-foreground sm:text-base">
        {{ globalT('domainUi.continueWatching') }}
      </h2>
      <div v-if="items.length > 2" class="hidden items-center gap-1 sm:flex">
        <button
          type="button"
          :aria-label="globalT('domainUi.exploreScrollLeft')"
          class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
          @click="scrollByStep(-1)"
        >
          <LuChevronLeft class="size-3.5" aria-hidden="true" />
        </button>
        <button
          type="button"
          :aria-label="globalT('domainUi.exploreScrollRight')"
          class="inline-flex size-6.5 cursor-pointer items-center justify-center rounded-full bg-muted/70 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
          @click="scrollByStep(1)"
        >
          <LuChevronRight class="size-3.5" aria-hidden="true" />
        </button>
      </div>
    </div>

    <div
      ref="shelfRef"
      class="-mx-4 flex snap-x snap-mandatory gap-3 overflow-x-auto px-4 pb-1 scroll-smooth [scrollbar-width:none] sm:mx-0 sm:gap-3.5 sm:px-0 [&::-webkit-scrollbar]:hidden"
    >
      <RouterLink
        v-for="v in items"
        :key="v.id"
        :to="{ path: `/video/play/${encodeURIComponent(v.id)}` }"
        class="group flex w-[72vw] max-w-[272px] shrink-0 snap-start flex-col gap-1.5 outline-none sm:w-60 md:w-64"
      >
        <div
          class="relative aspect-video w-full overflow-hidden rounded-xl bg-muted shadow-xs ring-1 ring-border/40 transition-shadow duration-200 group-hover:shadow-md"
        >
          <MediaCoverImage
            :src="buildPosterUrl(v.poster_key, 560)"
            :alt="v.show_title || v.title"
            aspect-class="aspect-video"
            rounded="rounded-xl"
            cover-style="plain"
            :fallback-icon="LuFilm"
            class="transition-transform duration-300 group-hover:scale-[1.03]"
          >
            <div
              class="pointer-events-none absolute inset-0 bg-gradient-to-t from-black/55 via-transparent to-transparent"
            />
            <span
              v-if="formatEpisodeTag(v)"
              class="pointer-events-none absolute top-1.5 left-1.5 rounded bg-black/65 px-1.5 py-0.5 font-mono text-[10px] font-medium leading-none text-white backdrop-blur-xs"
            >
              {{ formatEpisodeTag(v) }}
            </span>
            <span
              v-if="formatRemaining(v)"
              class="pointer-events-none absolute top-1.5 right-1.5 rounded bg-black/65 px-1.5 py-0.5 text-[10px] font-medium leading-none tabular-nums text-white backdrop-blur-xs"
            >
              {{ formatRemaining(v) }}
            </span>
            <span
              class="pointer-events-none absolute right-2 bottom-3 flex size-7 items-center justify-center rounded-full bg-black/65 text-white shadow-xs backdrop-blur-xs transition-transform duration-200 group-hover:scale-105 group-hover:bg-primary group-hover:text-primary-foreground"
            >
              <LuPlay class="ml-0.5 size-3.5 fill-current" aria-hidden="true" />
            </span>
            <div
              class="pointer-events-none absolute right-1.5 bottom-1.5 left-1.5 h-1 overflow-hidden rounded-full bg-black/45"
            >
              <div
                class="h-full rounded-full bg-white"
                :style="{ width: `${computeProgress(v)}%` }"
              />
            </div>
          </MediaCoverImage>
        </div>

        <div class="min-w-0 space-y-0.5 px-0.5">
          <p
            class="truncate text-[13px] font-medium text-foreground transition-colors group-hover:text-primary"
          >
            {{ v.show_title || v.title }}
          </p>
          <p class="truncate text-[11px] text-muted-foreground">
            {{
              v.show_title
                ? [formatEpisodeTag(v), v.title].filter(Boolean).join(' · ')
                : v.year
                  ? String(v.year)
                  : ''
            }}
          </p>
        </div>
      </RouterLink>
    </div>
  </section>
</template>
