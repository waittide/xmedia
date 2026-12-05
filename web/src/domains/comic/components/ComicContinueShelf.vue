<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import { RouterLink } from 'vue-router'
import { LuChevronLeft, LuChevronRight, LuImage } from 'vue-icons-plus/lu'
import { withAuthToken } from '@/api/client'
import { MediaCoverImage } from '@/components/ui'
import { api as comicApi } from '../api'
import type { ContinueReadingItemDto } from '../types'

const { t: globalT } = useGlobalI18n()

const items = ref<ContinueReadingItemDto[]>([])
const shelfRef = ref<HTMLElement | null>(null)
let seq = 0

function coverUrl(url: string | null | undefined): string | null {
  return url ? withAuthToken(url) : null
}

function progressPct(item: ContinueReadingItemDto): number {
  const { current_page, total_pages } = item.pointer
  if (total_pages <= 0) return 0
  return Math.min(100, Math.max(0, Math.round((current_page / total_pages) * 100)))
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
    const ov = await comicApi.homeOverview()
    if (current !== seq) return
    items.value = ov.continue_reading
  } catch {
    // non-fatal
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
        {{ globalT('domainUi.exploreComicReadingTitle') }}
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
        v-for="item in items"
        :key="item.series.id"
        :to="{ path: `/comic/play/${encodeURIComponent(item.pointer.chapter_id)}` }"
        class="group flex w-[78vw] max-w-[300px] shrink-0 snap-start items-center gap-3 rounded-2xl bg-card/90 p-2.5 shadow-xs ring-1 ring-border/50 transition-all duration-200 hover:bg-card hover:ring-primary/35 hover:shadow-md sm:w-74"
      >
        <div
          class="relative aspect-[2/3] w-14 shrink-0 overflow-hidden rounded-xl bg-muted shadow-xs ring-1 ring-black/10 sm:w-16"
        >
          <MediaCoverImage
            :src="coverUrl(item.series.cover_url)"
            :alt="item.series.title"
            aspect-class="aspect-[2/3]"
            rounded="rounded-xl"
            cover-style="plain"
            :fallback-icon="LuImage"
            class="transition-transform duration-300 group-hover:scale-[1.04]"
          />
        </div>

        <div class="flex min-w-0 flex-1 flex-col justify-between gap-2 self-stretch py-0.5">
          <div class="space-y-1">
            <p
              class="line-clamp-2 text-[13px] font-semibold leading-snug text-foreground transition-colors group-hover:text-primary sm:text-sm"
            >
              {{ item.series.title }}
            </p>
            <div class="flex items-center gap-1.5">
              <span
                v-if="item.pointer.chapter_number"
                class="shrink-0 rounded-md bg-violet-500/12 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-violet-600 dark:text-violet-400"
              >
                #{{ item.pointer.chapter_number }}
              </span>
              <span class="truncate text-[11px] text-muted-foreground">
                {{ item.pointer.chapter_title || item.series.writers[0] || '' }}
              </span>
            </div>
          </div>

          <div class="space-y-1">
            <div class="h-1.5 w-full overflow-hidden rounded-full bg-muted">
              <div
                class="h-full rounded-full bg-violet-500 transition-all dark:bg-violet-400"
                :style="{ width: `${progressPct(item)}%` }"
              />
            </div>
            <div class="flex items-center justify-between text-[11px] tabular-nums text-muted-foreground">
              <span v-if="item.pointer.total_pages > 0">
                {{
                  globalT('domainUi.exploreComicPageProgress', {
                    current: item.pointer.current_page,
                    total: item.pointer.total_pages,
                  })
                }}
              </span>
              <span class="font-medium text-foreground">{{ progressPct(item) }}%</span>
            </div>
          </div>
        </div>
      </RouterLink>
    </div>
  </section>
</template>
