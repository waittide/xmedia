<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import { RouterLink } from 'vue-router'
import { LuBookOpen, LuChevronLeft, LuChevronRight } from 'vue-icons-plus/lu'
import { MediaCoverImage } from '@/components/ui'
import { api as bookApi } from '../api'
import type { BookSummaryDto } from '../types'

const { t: globalT } = useGlobalI18n()

const items = ref<BookSummaryDto[]>([])
const shelfRef = ref<HTMLElement | null>(null)
let seq = 0

function coverUrl(b: BookSummaryDto): string | null {
  return b.has_cover ? bookApi.coverUrl(b.id, b.updated_at) : null
}

function progressPct(b: BookSummaryDto): number {
  if (!b.progress) return 0
  return Math.min(100, Math.max(0, Math.round(b.progress.progress_percent)))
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
    const ov = await bookApi.homeOverview()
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
        {{ globalT('domainUi.exploreBookReadingTitle') }}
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
        v-for="b in items"
        :key="b.id"
        :to="{ path: `/book/play/${encodeURIComponent(b.id)}` }"
        class="group flex w-[80vw] max-w-[310px] shrink-0 snap-start items-center gap-3 rounded-2xl bg-card/90 p-2.5 shadow-xs ring-1 ring-border/50 transition-all duration-200 hover:bg-card hover:ring-primary/35 hover:shadow-md sm:w-76 sm:p-3"
      >
        <div
          class="relative aspect-[2/3] w-14 shrink-0 overflow-hidden rounded-lg bg-muted shadow-sm ring-1 ring-black/10 sm:w-16"
        >
          <MediaCoverImage
            :src="coverUrl(b)"
            :alt="b.metadata.title"
            aspect-class="aspect-[2/3]"
            rounded="rounded-lg"
            cover-style="plain"
            :fallback-icon="LuBookOpen"
            fallback-icon-class="size-5 text-muted-foreground/50"
            class="transition-transform duration-300 group-hover:scale-[1.03]"
          />
          <div
            class="pointer-events-none absolute inset-y-0 left-0 w-1 bg-gradient-to-r from-black/20 to-transparent"
          />
        </div>

        <div class="flex min-w-0 flex-1 flex-col justify-between gap-2 self-stretch py-0.5">
          <div class="space-y-1">
            <p
              class="line-clamp-2 text-[13px] font-semibold leading-snug text-foreground transition-colors group-hover:text-primary sm:text-sm"
            >
              {{ b.metadata.title }}
            </p>
            <div class="flex items-center gap-1.5 text-[11px] text-muted-foreground">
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

          <div class="space-y-1">
            <div class="h-1.5 w-full overflow-hidden rounded-full bg-muted">
              <div
                class="h-full rounded-full bg-amber-500 transition-all dark:bg-amber-400"
                :style="{ width: `${progressPct(b)}%` }"
              />
            </div>
            <div class="flex items-center justify-between text-[11px]">
              <span class="tabular-nums text-muted-foreground">
                {{ globalT('domainUi.exploreBookProgress', { percent: progressPct(b) }) }}
              </span>
              <span class="font-medium text-primary">
                {{ globalT('domainUi.exploreBookResumeAction') }} →
              </span>
            </div>
          </div>
        </div>
      </RouterLink>
    </div>
  </section>
</template>
