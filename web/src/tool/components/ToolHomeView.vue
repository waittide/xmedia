<script setup lang="ts">
import {
  Button,
  Progress,
} from '@/components/ui'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuAlertCircle,
  LuArrowRight,
  LuBookOpen,
  LuCheckCircle2,
  LuClapperboard,
  LuDisc3,
  LuFileSignature,
  LuFileText,
  LuFolderPlus,
  LuImage,
  LuLayers,
  LuSparkles,
} from 'vue-icons-plus/lu'
import RefreshButton from '@/components/ui/RefreshButton.vue'
import { formatBytes } from '@/utils/format'
import { buildArtworkUrl } from '../api'
import { isEntryComplete } from '../completeness'
import { useToolInspectorStore } from '../stores/inspector'
import { useToolScrapeStore } from '../stores/scrape'
import { useToolWorkspaceStore } from '../stores/workspace'
import type { MediaFileEntry } from '../types'

const { t } = useI18n()
const workspaceStore = useToolWorkspaceStore()
const inspectorStore = useToolInspectorStore()
const scrapeStore = useToolScrapeStore()

const activeDomain = computed(() => workspaceStore.activeDomain)
const domainRoots = computed(() => workspaceStore.domainRoots)
const activeRootId = computed(() => workspaceStore.activeRootId)
const snapshot = computed(() => workspaceStore.snapshot)
const loadingDir = computed(() => workspaceStore.loadingDir)
const artworkVersion = computed(() => inspectorStore.artworkVersion)
const artworkVersions = computed(() => inspectorStore.fileArtworkVersions)
const stats = computed(() => workspaceStore.stats)
const domainLabels = computed(() => workspaceStore.domainLabels)

const scopeSubtitle = computed(() => {
  if (!activeRootId.value && domainRoots.value.length > 1) {
    return t('tool.home.scopeMultiRoot', { count: domainRoots.value.length })
  }
  const name = snapshot.value?.root_name || domainRoots.value[0]?.name || '—'
  const rel = snapshot.value?.current_rel_path
  return t('tool.home.scopeCurrentRoot', { name: `${name}${rel ? ` / ${rel}` : ''}` })
})

const completionPct = computed(() => {
  if (stats.value.total <= 0) return 0
  return Math.min(100, Math.round((stats.value.complete / stats.value.total) * 100))
})

const incompleteFiles = computed<MediaFileEntry[]>(() =>
  (snapshot.value?.files ?? []).filter((f) => !isEntryComplete(f)),
)

const unorganizedFiles = computed<MediaFileEntry[]>(() =>
  (snapshot.value?.files ?? []).filter((f) => !f.completeness.is_organized),
)

const previewIncomplete = computed<MediaFileEntry[]>(() => incompleteFiles.value.slice(0, 8))
</script>

<template><div class="mx-auto max-w-6xl space-y-6 p-4 sm:p-6">
    <!-- Empty State: No Mounted Directories Configured --><MdEmptyState
      v-if="domainRoots.length === 0"
      :icon="LuFolderPlus"
      :title="domainLabels.emptyRootsTitle"
      :description="domainLabels.emptyRootsDesc"
      class="mx-auto mt-10 max-w-lg rounded-lg bg-card"
    >
      <template #action>
        <Button @click="workspaceStore.openSettingsTab('roots')"><component :is="LuFolderPlus" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.roots.addBtn') }}</Button>
      </template>
    </MdEmptyState><template v-else>
      <!-- Top Header & Actions --><div class="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 class="text-xl font-semibold tracking-tight text-foreground">
            {{ t('tool.home.overviewTitle', { domain: t(`tool.domains.${activeDomain}`) }) }}
          </h1><p class="text-xs mt-0.5 text-muted-foreground">
            {{ scopeSubtitle }}
          </p>
        </div><div class="flex flex-wrap items-center gap-2">
          <RefreshButton size="md" :action="() => workspaceStore.reloadCurrentScope()" :busy="loadingDir" /><Button v-if="incompleteFiles.length > 0" :title="t('tool.home.scrapeIncompleteTitle')" @click="scrapeStore.enqueueScrapeFiles(incompleteFiles, t('tool.filters.incomplete'))"><component :is="LuSparkles" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.home.scrapeIncomplete', { count: incompleteFiles.length }) }}</Button><Button variant="secondary" v-if="unorganizedFiles.length > 0" :title="t('tool.home.batchRenameTitle')" @click="workspaceStore.openRenameModal(snapshot?.files ?? [])"><component :is="LuFileSignature" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.home.organizeBtn', { count: unorganizedFiles.length }) }}</Button>
        </div>
      </div><!-- 4 MD3 Tonal Metric Cards --><div class="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <button
          type="button"
          class="rounded-lg border border-border bg-card flex cursor-pointer items-center justify-between p-4 text-left"
          @click="workspaceStore.selectCompletenessFilter('all')"
        >
          <div>
            <div class="text-xs text-muted-foreground">{{ t('tool.cards.totalFiles') }}</div><div class="text-xl font-semibold tracking-tight mt-1">{{ stats.total }}</div>
          </div><div
            class="flex h-11 w-11 items-center justify-center rounded-lg bg-primary text-primary-foreground"
          >
            <LuBookOpen v-if="activeDomain === 'book'" class="h-5 w-5" aria-hidden="true" /><LuLayers v-else-if="activeDomain === 'comic'" class="h-5 w-5" aria-hidden="true" /><LuDisc3 v-else-if="activeDomain === 'music'" class="h-5 w-5" aria-hidden="true" /><LuClapperboard v-else class="h-5 w-5" aria-hidden="true" />
          </div>
        </button><button
          type="button"
          class="rounded-lg border border-border bg-card flex cursor-pointer items-center justify-between p-4 text-left"
          @click="workspaceStore.selectCompletenessFilter('complete')"
        >
          <div>
            <div class="text-xs text-muted-foreground">{{ t('tool.cards.completeFiles') }}</div><div class="mt-1 flex items-baseline gap-1.5">
              <span class="text-xl font-semibold tracking-tight text-success">
                {{ stats.complete }}
              </span><span class="text-xs font-medium font-mono text-muted-foreground">{{ completionPct }}%</span>
            </div>
          </div><div
            class="flex h-11 w-11 items-center justify-center rounded-lg bg-success/15 text-success"
          >
            <LuCheckCircle2 class="h-5 w-5" aria-hidden="true" />
          </div>
        </button><button
          type="button"
          class="rounded-lg border border-border bg-card flex cursor-pointer items-center justify-between p-4 text-left"
          @click="workspaceStore.selectCompletenessFilter('missing_cover')"
        >
          <div>
            <div class="text-xs text-muted-foreground">{{ domainLabels.missingCover }}</div><div class="text-xl font-semibold tracking-tight mt-1 text-warning">
              {{ stats.missingCover }}
            </div>
          </div><div
            class="flex h-11 w-11 items-center justify-center rounded-lg bg-warning/15 text-warning"
          >
            <LuImage class="h-5 w-5" aria-hidden="true" />
          </div>
        </button><button
          type="button"
          class="rounded-lg border border-border bg-card flex cursor-pointer items-center justify-between p-4 text-left"
          @click="workspaceStore.selectCompletenessFilter('missing_summary')"
        >
          <div>
            <div class="text-xs text-muted-foreground">{{ domainLabels.missingSummary }}</div><div class="text-xl font-semibold tracking-tight mt-1 text-primary">
              {{ stats.missingSummary }}
            </div>
          </div><div
            class="flex h-11 w-11 items-center justify-center rounded-lg bg-secondary text-secondary-foreground"
          >
            <LuFileText class="h-5 w-5" aria-hidden="true" />
          </div>
        </button>
      </div><!-- Metadata Completeness Progress Card --><section class="rounded-lg border border-border bg-card space-y-2.5 p-5">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex items-center gap-2">
            <span class="text-sm font-medium text-foreground">{{ t('tool.home.completenessTitle') }}</span><span
              class="text-xs font-medium rounded-full bg-primary px-2.5 py-0.5 font-mono text-primary-foreground"
            >
              {{ completionPct }}%
            </span>
          </div><span class="text-xs text-muted-foreground">
            {{
              t('tool.home.completenessSummary', {
                complete: stats.complete,
                incomplete: stats.incomplete,
                missingTag: stats.missingTag,
              })
            }}
          </span>
        </div><Progress :model-value="completionPct" :aria-label="t('tool.home.completenessTitle')" />
      </section><!-- Pending / Incomplete Items Section --><section class="space-y-3">
        <div class="flex items-center justify-between">
          <div class="flex items-center gap-2">
            <h2 class="text-sm font-medium text-foreground">
              {{
                incompleteFiles.length > 0
                  ? t('tool.home.pendingHeading')
                  : t('tool.home.allCompleteHeading')
              }}
            </h2><span
              v-if="incompleteFiles.length > 0"
              class="text-[11px] font-medium rounded-full bg-warning/15 px-2 py-0.5 font-mono text-warning"
            >
              {{ incompleteFiles.length }}
            </span>
          </div><Button variant="ghost" @click="workspaceStore.selectCompletenessFilter(incompleteFiles.length > 0 ? 'incomplete' : 'all')"><span>{{ t('tool.home.enterItems') }}</span><LuArrowRight class="h-4 w-4" aria-hidden="true" /></Button>
        </div><MdEmptyState
          v-if="previewIncomplete.length === 0"
          compact
          :icon="stats.total === 0 ? LuFolderPlus : LuCheckCircle2"
          :title="stats.total === 0 ? t('tool.home.emptyNoMedia') : t('tool.home.emptyAllReady')"
          class="rounded-lg bg-card"
        /><div
          v-else
          class="divide-y divide-border/35 overflow-hidden rounded-xl bg-card"
        >
          <div
            v-for="file in previewIncomplete"
            :key="`${file.root_id}::${file.rel_path}`"
            class="flex items-center gap-3 px-4 py-2.5"
          >
            <button
              type="button"
              class="flex min-w-0 flex-1 cursor-pointer items-center gap-3 rounded-md py-0.5 text-left"
              @click="workspaceStore.inspectEntry(file)"
            >
              <div
                class="relative flex h-11 w-11 shrink-0 items-center justify-center overflow-hidden rounded-md bg-muted"
              >
                <img
                  v-if="file.completeness.has_cover"
                  :src="
                    buildArtworkUrl(
                      file.root_id,
                      file.rel_path,
                      file.media_kind,
                      artworkVersion + (artworkVersions?.[`${file.root_id}::${file.rel_path}`] ?? 0),
                      file.media_kind === 'video' ? 'poster' : 'cover',
                    )
                  "
                  :alt="file.display_title"
                  loading="lazy"
                  referrerpolicy="no-referrer"
                  class="h-full w-full object-cover"
                /><LuAlertCircle v-else class="h-4 w-4 text-warning" aria-hidden="true" />
              </div><div class="min-w-0 flex-1">
                <div class="flex items-center gap-2">
                  <span class="text-sm font-medium truncate text-foreground">
                    {{ file.display_title }}
                  </span><span
                    class="text-[11px] font-medium shrink-0 rounded-full bg-muted px-2 py-0.5 font-mono uppercase text-muted-foreground"
                  >
                    {{ file.extension }}
                  </span>
                </div><div class="text-xs mt-0.5 truncate text-muted-foreground">
                  {{ file.display_subtitle }} · {{ formatBytes(file.file_size) }}
                </div>
              </div>
            </button><div class="hidden shrink-0 items-center gap-1.5 sm:flex">
              <span
                v-if="!file.completeness.has_cover"
                class="text-[11px] font-medium rounded-full bg-warning/15 px-2 py-0.5 text-warning"
              >
                {{ t('tool.home.badgeMissingCover') }}
              </span><span
                v-if="!file.completeness.has_summary_or_lyrics"
                class="text-[11px] font-medium rounded-full bg-muted px-2 py-0.5 text-muted-foreground"
              >
                {{
                  file.media_kind === 'music'
                    ? t('tool.home.badgeMissingLyrics')
                    : t('tool.home.badgeMissingSummary')
                }}
              </span><span
                v-if="!file.completeness.has_nfo_or_tag_block"
                class="text-[11px] font-medium rounded-full bg-muted px-2 py-0.5 text-muted-foreground"
              >
                {{ t('tool.home.badgeMissingTag') }}
              </span>
            </div><Button variant="ghost" size="icon-sm" :title="t('tool.home.quickScrapeItem')" :aria-label="t('tool.home.quickScrapeItem')" @click="scrapeStore.enqueueScrapeFiles([file], file.display_title)"><component :is="LuSparkles" class="size-4" aria-hidden="true" /></Button>
          </div>
        </div>
      </section>
    </template>
  </div></template>
