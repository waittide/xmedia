<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuChevronRight,
  LuCloud,
  LuGlobe,
  LuImage,
  LuPlus,
  LuSearch,
  LuSettings,
  LuSparkles,
  LuStore,
} from 'vue-icons-plus/lu'
import type { RemoteSourceSummaryDto } from '@/api/appHost'
import type { OnlineSourceSummaryDto } from '@/components/online-sources/types'
import { Button, Input, MediaCoverImage, Skeleton } from '@/components/ui'
import { useAuthStore } from '@/stores/auth'
import type { CoreLibraryDto } from '@/types/api'

const props = defineProps<{
  loading: boolean
  error: string | null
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

const enabledOnlineSources = computed(() => props.onlineSources.filter((s) => s.enabled))

const hasRemoteOrPool = computed(
  () => props.poolLibraries.length > 0 || props.remoteSources.length > 0,
)

const hasAnySources = computed(
  () => hasRemoteOrPool.value || enabledOnlineSources.value.length > 0,
)

function submitQuickSearch(): void {
  const q = quickSearchText.value.trim()
  if (!q) return
  emit('quick-search', q)
}
</script>

<template>
  <div class="space-y-4">
    <!-- 1. Aidoku Browse Header: Compact Search + Single Clean Store/Manage Actions -->
    <div class="flex items-center gap-2">
      <form class="relative min-w-0 flex-1" @submit.prevent="submitQuickSearch">
        <LuSearch
          class="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground"
          aria-hidden="true"
        />
        <Input
          v-model="quickSearchText"
          type="search"
          :placeholder="t('domainUi.exploreComicSearchPlaceholder')"
          class="h-9 rounded-full bg-card pl-9 pr-3 text-sm ring-1 ring-border/50 focus-visible:ring-primary/60"
        />
      </form>

      <Button
        v-if="hasStoreSupport"
        variant="secondary"
        size="sm"
        class="h-9 shrink-0 rounded-full px-3 text-xs"
        to="/comic/settings/store"
        :title="t('settings.navDomainStore')"
      >
        <LuStore class="size-3.5 shrink-0" aria-hidden="true" />
        <span class="hidden sm:inline">{{ t('settings.navDomainStore') }}</span>
      </Button>
      <Button
        variant="ghost"
        size="icon-sm"
        class="size-9 shrink-0 rounded-full"
        to="/comic/settings/sources"
        :title="t('domainUi.manageSourcesEntry')"
        :aria-label="t('domainUi.manageSourcesEntry')"
      >
        <LuSettings class="size-4" aria-hidden="true" />
      </Button>
    </div>

    <!-- Loading Skeleton -->
    <div v-if="loading && !hasAnySources" class="space-y-2">
      <Skeleton v-for="i in 5" :key="`sk-co-${i}`" class="h-12 w-full rounded-xl" />
    </div>

    <!-- Error State -->
    <div
      v-else-if="error && !hasAnySources"
      class="flex flex-col items-center justify-center gap-2.5 rounded-xl bg-card p-6 text-center ring-1 ring-border/50"
    >
      <p class="text-xs text-muted-foreground">{{ error }}</p>
      <Button size="xs" variant="secondary" @click="emit('retry')">
        {{ t('common.retry') }}
      </Button>
    </div>

    <template v-else-if="hasAnySources">
      <!-- 2. Aidoku Grouped List: Local Mounted Libraries & OPDS Servers -->
      <section v-if="hasRemoteOrPool" class="space-y-1.5">
        <h2 class="px-1 text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
          {{ t('domainUi.exploreRemoteSectionTitle') }}
        </h2>
        <div
          class="divide-y divide-border/40 overflow-hidden rounded-xl bg-card ring-1 ring-border/45"
        >
          <button
            v-for="lib in poolLibraries"
            :key="`pool-${lib.id}`"
            type="button"
            class="group flex w-full cursor-pointer items-center gap-3 px-3 py-2 text-left transition-colors hover:bg-muted/60"
            @click="emit('enter-pool', lib.id)"
          >
            <div class="h-10 w-7 shrink-0 overflow-hidden rounded bg-muted ring-1 ring-black/10">
              <MediaCoverImage
                :src="poolCovers[lib.id] ?? null"
                :alt="lib.name"
                aspect-class="h-full w-full"
                rounded="rounded"
                cover-style="plain"
                :fallback-icon="LuImage"
                fallback-icon-class="size-3.5 text-violet-500/70"
              />
            </div>
            <div class="min-w-0 flex-1">
              <p class="truncate text-[13.5px] font-medium text-foreground group-hover:text-primary">
                {{ lib.name }}
              </p>
              <p class="text-[11px] text-muted-foreground">
                {{
                  lib.item_count > 0
                    ? t('domainUi.exploreComicCount', { count: lib.item_count })
                    : t('domainUi.exploreLocalLibraryBadge')
                }}
              </p>
            </div>
            <LuChevronRight class="size-4 shrink-0 text-muted-foreground/70" aria-hidden="true" />
          </button>

          <button
            v-for="srv in remoteSources"
            :key="`remote-${srv.id}`"
            type="button"
            class="group flex w-full cursor-pointer items-center gap-3 px-3 py-2.5 text-left transition-colors hover:bg-muted/60"
            @click="emit('enter-remote', srv.id)"
          >
            <span
              class="flex size-8 shrink-0 items-center justify-center rounded-lg bg-violet-500/12 text-violet-600 dark:text-violet-400"
            >
              <LuCloud class="size-4" aria-hidden="true" />
            </span>
            <div class="min-w-0 flex-1">
              <p class="truncate text-[13.5px] font-medium text-foreground group-hover:text-primary">
                {{ srv.name }}
              </p>
              <p class="font-mono text-[10px] uppercase text-muted-foreground">
                {{ srv.protocol }}
              </p>
            </div>
            <LuChevronRight class="size-4 shrink-0 text-muted-foreground/70" aria-hidden="true" />
          </button>
        </div>
      </section>

      <!-- 3. Aidoku Installed Sources: High-Density Compact Source Rows -->
      <section v-if="enabledOnlineSources.length > 0" class="space-y-1.5">
        <h2 class="px-1 text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
          {{ t('domainUi.explorePluginsSectionTitle') }}
        </h2>

        <div
          class="divide-y divide-border/40 overflow-hidden rounded-xl bg-card ring-1 ring-border/45"
        >
          <!-- Global Multi-Source Search Row -->
          <button
            v-if="enabledOnlineSources.length > 1"
            type="button"
            class="group flex w-full cursor-pointer items-center gap-3 bg-primary/5 px-3 py-2.5 text-left transition-colors hover:bg-primary/10"
            @click="emit('enter-plugin', null)"
          >
            <span
              class="flex size-8 shrink-0 items-center justify-center rounded-lg bg-primary/15 text-primary"
            >
              <LuGlobe class="size-4" aria-hidden="true" />
            </span>
            <div class="min-w-0 flex-1">
              <p class="truncate text-[13.5px] font-semibold text-foreground group-hover:text-primary">
                {{ t('domainUi.exploreAllOnlinePill') }}
              </p>
              <p class="truncate text-[11px] text-muted-foreground">
                {{ t('domainUi.exploreAggregateSearchHint') }}
              </p>
            </div>
            <span class="shrink-0 rounded-full bg-primary/15 px-2 py-0.5 text-[11px] font-medium tabular-nums text-primary">
              {{ enabledOnlineSources.length }}
            </span>
            <LuChevronRight class="size-4 shrink-0 text-primary/70" aria-hidden="true" />
          </button>

          <!-- Individual Enabled Comic Sources -->
          <button
            v-for="src in enabledOnlineSources"
            :key="`src-${src.id}`"
            type="button"
            class="group flex w-full cursor-pointer items-center gap-3 px-3 py-2.5 text-left transition-colors hover:bg-muted/60"
            @click="emit('enter-plugin', src.id)"
          >
            <span
              class="flex size-8 shrink-0 items-center justify-center rounded-lg bg-muted text-muted-foreground transition-colors group-hover:bg-primary/12 group-hover:text-primary"
            >
              <LuSparkles class="size-4" aria-hidden="true" />
            </span>
            <div class="min-w-0 flex-1">
              <p class="truncate text-[13.5px] font-medium text-foreground group-hover:text-primary">
                {{ src.name }}
              </p>
              <p v-if="src.group_name" class="truncate text-[11px] text-muted-foreground">
                {{ src.group_name }}
              </p>
            </div>
            <LuChevronRight class="size-4 shrink-0 text-muted-foreground/70" aria-hidden="true" />
          </button>
        </div>
      </section>
    </template>

    <!-- Single Clean Empty State (Zero Duplicate Buttons) -->
    <section
      v-else
      class="flex flex-col items-center justify-center gap-3 rounded-xl bg-card px-5 py-8 text-center ring-1 ring-border/45"
    >
      <div class="flex size-10 items-center justify-center rounded-xl bg-violet-500/12 text-violet-600 dark:text-violet-400">
        <LuImage class="size-5" aria-hidden="true" />
      </div>
      <div class="space-y-0.5">
        <p class="text-sm font-semibold text-foreground">
          {{ t('domainUi.exploreNoPluginsTitle') }}
        </p>
        <p class="max-w-sm text-xs text-muted-foreground">
          {{ t('domainUi.exploreNoPluginsHint') }}
        </p>
      </div>
      <div class="flex flex-wrap items-center justify-center gap-2 pt-0.5">
        <Button v-if="hasStoreSupport" size="sm" class="rounded-full px-4" to="/comic/settings/store">
          <LuStore class="size-3.5 shrink-0" aria-hidden="true" />
          <span>{{ t('domainUi.exploreGoStoreBtn') }}</span>
        </Button>
        <Button
          v-if="authStore.isAdmin"
          size="sm"
          variant="outline"
          class="rounded-full px-4"
          to="/comic/settings/libraries"
        >
          <LuPlus class="size-3.5 shrink-0" aria-hidden="true" />
          <span>{{ t('domainUi.addLibraryBtn') }}</span>
        </Button>
      </div>
    </section>
  </div>
</template>
