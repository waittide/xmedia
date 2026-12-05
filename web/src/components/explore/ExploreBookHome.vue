<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuBookOpen,
  LuChevronDown,
  LuChevronRight,
  LuCloud,
  LuGlobe,
  LuPlus,
  LuSearch,
  LuSettings,
  LuStore,
} from 'vue-icons-plus/lu'
import type { RemoteSourceSummaryDto } from '@/api/appHost'
import { parseSourceGroups } from '@/components/online-sources/sourceGroups'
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
const collapsedGroups = ref<Set<string>>(new Set())

const enabledOnlineSources = computed(() => props.onlineSources.filter((s) => s.enabled))

const hasRemoteOrPool = computed(
  () => props.poolLibraries.length > 0 || props.remoteSources.length > 0,
)

const hasAnySources = computed(
  () => hasRemoteOrPool.value || enabledOnlineSources.value.length > 0,
)

interface SourceGroupBucket {
  name: string
  sources: OnlineSourceSummaryDto[]
}

const groupedSources = computed<SourceGroupBucket[]>(() => {
  const map = new Map<string, OnlineSourceSummaryDto[]>()
  const fallbackName = t('domainUi.exploreBookSourcesTitle')

  for (const src of enabledOnlineSources.value) {
    const groups = parseSourceGroups(src.group_name)
    const targetGroups = groups.length > 0 ? groups : [fallbackName]
    for (const g of targetGroups) {
      const list = map.get(g) ?? []
      list.push(src)
      map.set(g, list)
    }
  }

  return Array.from(map.entries()).map(([name, sources]) => ({ name, sources }))
})

function toggleGroup(name: string): void {
  const next = new Set(collapsedGroups.value)
  if (next.has(name)) next.delete(name)
  else next.add(name)
  collapsedGroups.value = next
}

function submitQuickSearch(): void {
  const q = quickSearchText.value.trim()
  if (!q) return
  emit('quick-search', q)
}
</script>

<template>
  <div class="space-y-4">
    <!-- 1. Compact Search Bar + Single Clean Header Actions (No Duplicate Buttons) -->
    <div class="flex items-center gap-2">
      <form class="relative min-w-0 flex-1" @submit.prevent="submitQuickSearch">
        <LuSearch
          class="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground"
          aria-hidden="true"
        />
        <Input
          v-model="quickSearchText"
          type="search"
          :placeholder="t('domainUi.exploreBookSearchPlaceholder')"
          class="h-9 rounded-full bg-card pl-9 pr-3 text-sm ring-1 ring-border/50 focus-visible:ring-primary/60"
        />
      </form>

      <Button
        v-if="hasStoreSupport"
        variant="secondary"
        size="sm"
        class="h-9 shrink-0 rounded-full px-3 text-xs"
        to="/book/settings/store"
        :title="t('settings.navDomainStore')"
      >
        <LuStore class="size-3.5 shrink-0" aria-hidden="true" />
        <span class="hidden sm:inline">{{ t('settings.navDomainStore') }}</span>
      </Button>
      <Button
        variant="ghost"
        size="icon-sm"
        class="size-9 shrink-0 rounded-full"
        to="/book/settings/sources"
        :title="t('domainUi.manageSourcesEntry')"
        :aria-label="t('domainUi.manageSourcesEntry')"
      >
        <LuSettings class="size-4" aria-hidden="true" />
      </Button>
    </div>

    <!-- Loading Skeleton -->
    <div v-if="loading && !hasAnySources" class="space-y-2">
      <Skeleton v-for="i in 5" :key="`sk-bk-${i}`" class="h-11 w-full rounded-xl" />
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
      <!-- 2. Compact Remote Book Libraries & OPDS List -->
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
            <div class="h-9 w-6.5 shrink-0 overflow-hidden rounded bg-muted ring-1 ring-black/10">
              <MediaCoverImage
                :src="poolCovers[lib.id] ?? null"
                :alt="lib.name"
                aspect-class="h-full w-full"
                rounded="rounded"
                cover-style="plain"
                :fallback-icon="LuBookOpen"
                fallback-icon-class="size-3.5 text-amber-600/70"
              />
            </div>
            <div class="min-w-0 flex-1">
              <p class="truncate text-[13px] font-medium text-foreground group-hover:text-primary">
                {{ lib.name }}
              </p>
            </div>
            <span class="shrink-0 text-[11px] tabular-nums text-muted-foreground">
              {{
                lib.item_count > 0
                  ? t('domainUi.exploreBookCount', { count: lib.item_count })
                  : t('domainUi.exploreLocalLibraryBadge')
              }}
            </span>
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
              class="flex size-7 shrink-0 items-center justify-center rounded-md bg-amber-500/12 text-amber-600 dark:text-amber-400"
            >
              <LuCloud class="size-3.5" aria-hidden="true" />
            </span>
            <p class="min-w-0 flex-1 truncate text-[13px] font-medium text-foreground group-hover:text-primary">
              {{ srv.name }}
            </p>
            <span class="shrink-0 font-mono text-[10px] uppercase text-muted-foreground">
              {{ srv.protocol }}
            </span>
            <LuChevronRight class="size-4 shrink-0 text-muted-foreground/70" aria-hidden="true" />
          </button>
        </div>
      </section>

      <!-- 3. Legado-MD3 Discovery: High-Density Collapsible Grouped Book Sources -->
      <section v-if="enabledOnlineSources.length > 0" class="space-y-2.5">
        <!-- Aggregate Search Row when > 1 source -->
        <button
          v-if="enabledOnlineSources.length > 1"
          type="button"
          class="group flex w-full cursor-pointer items-center gap-2.5 rounded-xl bg-primary/8 px-3 py-2.5 text-left ring-1 ring-primary/20 transition-colors hover:bg-primary/14"
          @click="emit('enter-plugin', null)"
        >
          <LuGlobe class="size-4 shrink-0 text-primary" aria-hidden="true" />
          <span class="min-w-0 flex-1 truncate text-[13px] font-semibold text-foreground">
            {{ t('domainUi.exploreAllOnlinePill') }}
          </span>
          <span class="shrink-0 rounded-full bg-primary/15 px-2 py-0.5 text-[11px] font-medium tabular-nums text-primary">
            {{ enabledOnlineSources.length }}
          </span>
          <LuChevronRight class="size-4 shrink-0 text-primary/70" aria-hidden="true" />
        </button>

        <!-- Grouped Collapsible Source Buckets (Legado Discovery Density) -->
        <div
          v-for="bucket in groupedSources"
          :key="`grp-${bucket.name}`"
          class="overflow-hidden rounded-xl bg-card ring-1 ring-border/45"
        >
          <button
            type="button"
            class="flex w-full cursor-pointer items-center justify-between gap-2 px-3 py-2 text-left transition-colors hover:bg-muted/50"
            @click="toggleGroup(bucket.name)"
          >
            <div class="flex min-w-0 items-center gap-2">
              <span class="truncate text-xs font-semibold text-foreground">
                {{ bucket.name }}
              </span>
              <span class="shrink-0 text-[11px] tabular-nums text-muted-foreground">
                {{ bucket.sources.length }}
              </span>
            </div>
            <LuChevronDown
              class="size-3.5 shrink-0 text-muted-foreground transition-transform duration-150"
              :class="collapsedGroups.has(bucket.name) ? '-rotate-90' : ''"
              aria-hidden="true"
            />
          </button>

          <div
            v-if="!collapsedGroups.has(bucket.name)"
            class="grid grid-cols-2 gap-1.5 border-t border-border/35 p-2 sm:grid-cols-3 md:grid-cols-4"
          >
            <button
              v-for="src in bucket.sources"
              :key="`src-${bucket.name}-${src.id}`"
              type="button"
              class="group flex h-9.5 cursor-pointer items-center justify-between gap-1.5 rounded-lg bg-muted/55 px-2.5 text-left transition-colors hover:bg-primary/12 hover:text-primary"
              @click="emit('enter-plugin', src.id)"
            >
              <span class="min-w-0 truncate text-[12.5px] font-medium text-foreground group-hover:text-primary">
                {{ src.name }}
              </span>
              <LuChevronRight
                class="size-3.5 shrink-0 text-muted-foreground/60 transition-transform group-hover:translate-x-0.5 group-hover:text-primary"
                aria-hidden="true"
              />
            </button>
          </div>
        </div>
      </section>
    </template>

    <!-- Single Clean Empty State (Zero Duplicate Buttons) -->
    <section
      v-else
      class="flex flex-col items-center justify-center gap-3 rounded-xl bg-card px-5 py-8 text-center ring-1 ring-border/45"
    >
      <div class="flex size-10 items-center justify-center rounded-xl bg-amber-500/12 text-amber-600 dark:text-amber-400">
        <LuBookOpen class="size-5" aria-hidden="true" />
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
        <Button v-if="hasStoreSupport" size="sm" class="rounded-full px-4" to="/book/settings/store">
          <LuStore class="size-3.5 shrink-0" aria-hidden="true" />
          <span>{{ t('domainUi.exploreGoStoreBtn') }}</span>
        </Button>
        <Button
          v-if="authStore.isAdmin"
          size="sm"
          variant="outline"
          class="rounded-full px-4"
          to="/book/settings/libraries"
        >
          <LuPlus class="size-3.5 shrink-0" aria-hidden="true" />
          <span>{{ t('domainUi.addLibraryBtn') }}</span>
        </Button>
      </div>
    </section>
  </div>
</template>
