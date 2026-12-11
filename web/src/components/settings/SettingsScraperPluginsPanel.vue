<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuCheck,
  LuAlertCircle,
  LuCode,
  LuCopy,
  LuDownload,
  LuExternalLink,
  LuFileCode,
  LuPlus,
  LuRefreshCw,
  LuRotateCcw,
  LuSave,
  LuStore,
  LuTrash2,
  LuUpload,
} from 'vue-icons-plus/lu'
import {
  scraperApi,
  type ScrapeTargetKind,
  type ScraperMarketCatalogDto,
  type ScraperMarketEntryDto,
  type ScraperPluginSummaryDto,
} from '@/api/scraper'
import { extractApiError, isSafeHttpUrl } from '@/components/online-sources/types'
import {
  Alert,
  AlertDescription,
  Badge,
  Button,
  Card,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  Input,
  SimpleSelect,
  Skeleton,
  Textarea,
} from '@/components/ui'
import { useDelayedLoading } from '@/composables/useDelayedLoading'
import { useDialogStore } from '@/stores/dialog'
import { useSnackbarStore } from '@/stores/snackbar'
import { formatBytes } from '@/utils/format'
import { useCopyFeedback } from './clipboard'

const emit = defineEmits<{
  changed: []
}>()

const MAX_SCRIPT_BYTES = 512 * 1024

const NEW_PLUGIN_TEMPLATE = `export default defineScraper({
  id: 'my_custom_scraper',
  name: 'My Custom Scraper',
  description: 'Custom QuickJS metadata scraper plugin',
  website: 'https://example.com',
  version: '1.0.0',
  supportedTargets: ['book'],
  requiresApiKey: false,

  search(ctx, query) {
    // Use ctx.http.get(url, { headers, params }) to fetch remote data
    return [
      {
        externalId: 'demo-1',
        target: query.target || 'book',
        title: query.keyword,
        subtitle: null,
        year: null,
        summary: null,
        coverUrl: null,
      },
    ];
  },

  fetchDetail(ctx, req) {
    return {
      externalId: req.externalId,
      target: req.target,
      title: 'Sample Title',
      creators: [],
      genres: [],
      tags: [],
      summary: null,
      coverUrl: null,
    };
  },
});
`

const ALL_TARGETS: readonly ScrapeTargetKind[] = [
  'book',
  'comic',
  'music_track',
  'music_album',
  'lyrics',
  'movie',
  'tv_show',
]

type StatusFilter = 'all' | 'builtin' | 'overridden' | 'custom'

const { t } = useI18n()
const dialogStore = useDialogStore()
const snackbar = useSnackbarStore()
const { copiedKey, copyText } = useCopyFeedback()

// Loaded plugins state
const loadingPlugins = ref(false)
const showPluginsSkeleton = useDelayedLoading(loadingPlugins)
const plugins = ref<ScraperPluginSummaryDto[]>([])
const searchQuery = ref('')
const filterTarget = ref<'all' | ScrapeTargetKind>('all')
const filterStatus = ref<StatusFilter>('all')
const busyPluginId = ref<string | null>(null)

// Script editor dialog state
const editorOpen = ref(false)
const editorMode = ref<'create' | 'edit'>('create')
const editorTargetPlugin = ref<ScraperPluginSummaryDto | null>(null)
const editorScript = ref('')
const editorSourceRepo = ref<string | null>(null)
const loadingScript = ref(false)
const savingScript = ref(false)
const editorError = ref('')
const fileInputRef = ref<HTMLInputElement | null>(null)

// Plugin market state
const marketRepoInput = ref('')
const loadingMarket = ref(false)
const marketCatalog = ref<ScraperMarketCatalogDto | null>(null)
const marketError = ref('')
const marketSearch = ref('')
const installingMarketId = ref<string | null>(null)

const targetFilterOptions = computed(() => [
  { value: 'all', label: t('scraper.plugins.filterAllTargets') },
  ...ALL_TARGETS.map((tgt) => ({
    value: tgt,
    label: t(`scraper.plugins.targetLabels.${tgt}`),
  })),
])

const statusFilterOptions = computed(() => [
  { value: 'all', label: t('scraper.plugins.filterStatusAll') },
  { value: 'overridden', label: t('scraper.plugins.filterStatusOverridden') },
  { value: 'custom', label: t('scraper.plugins.filterStatusCustom') },
  { value: 'builtin', label: t('scraper.plugins.filterStatusBuiltin') },
])

const pluginStats = computed(() => {
  let builtin = 0
  let overridden = 0
  let custom = 0
  for (const p of plugins.value) {
    if (p.builtin) {
      builtin += 1
      if (p.overridden) overridden += 1
    } else {
      custom += 1
    }
  }
  return { builtin, overridden, custom }
})

const filteredPlugins = computed(() => {
  const q = searchQuery.value.trim().toLowerCase()
  return plugins.value.filter((p) => {
    if (filterTarget.value !== 'all' && !p.supported_targets.includes(filterTarget.value)) {
      return false
    }
    if (filterStatus.value === 'builtin' && (!p.builtin || p.overridden)) {
      return false
    }
    if (filterStatus.value === 'overridden' && !p.overridden) {
      return false
    }
    if (filterStatus.value === 'custom' && p.builtin) {
      return false
    }
    if (!q) return true
    return (
      p.id.toLowerCase().includes(q) ||
      p.name.toLowerCase().includes(q) ||
      p.description.toLowerCase().includes(q) ||
      p.sha256.toLowerCase().includes(q) ||
      p.website.toLowerCase().includes(q)
    )
  })
})

const filteredMarketEntries = computed(() => {
  const entries = marketCatalog.value?.scrapers ?? []
  const q = marketSearch.value.trim().toLowerCase()
  if (!q) return entries
  return entries.filter(
    (entry) =>
      entry.id.toLowerCase().includes(q) ||
      entry.name.toLowerCase().includes(q) ||
      entry.description.toLowerCase().includes(q) ||
      (entry.category ?? '').toLowerCase().includes(q),
  )
})

const editorScriptBytes = computed(() => new TextEncoder().encode(editorScript.value).length)

function targetLabel(tgt: ScrapeTargetKind): string {
  return t(`scraper.plugins.targetLabels.${tgt}`)
}

function shortSha(sha: string): string {
  return sha.length > 12 ? sha.slice(0, 12) : sha
}

async function loadPlugins(): Promise<void> {
  loadingPlugins.value = true
  try {
    plugins.value = await scraperApi.listPlugins()
  } catch (err) {
    snackbar.show({ message: extractApiError(err), tone: 'error' })
  } finally {
    loadingPlugins.value = false
  }
}

async function refresh(): Promise<void> {
  await loadPlugins()
  if (marketCatalog.value) {
    await loadMarket(true)
  }
}

function openCreateDialog(): void {
  editorMode.value = 'create'
  editorTargetPlugin.value = null
  editorScript.value = ''
  editorSourceRepo.value = null
  editorError.value = ''
  loadingScript.value = false
  editorOpen.value = true
}

async function openEditDialog(plugin: ScraperPluginSummaryDto): Promise<void> {
  editorMode.value = 'edit'
  editorTargetPlugin.value = plugin
  editorScript.value = ''
  editorSourceRepo.value = plugin.source_repo
  editorError.value = ''
  loadingScript.value = true
  editorOpen.value = true
  try {
    const detail = await scraperApi.getPluginDetail(plugin.id)
    editorScript.value = detail.script
    editorSourceRepo.value = detail.source_repo
  } catch (err) {
    editorError.value = extractApiError(err)
  } finally {
    loadingScript.value = false
  }
}

function triggerFilePick(): void {
  fileInputRef.value?.click()
}

async function handleFileSelected(event: Event): Promise<void> {
  const input = event.target as HTMLInputElement | null
  const file = input?.files?.[0]
  if (input) input.value = ''
  if (!file) return
  if (file.size > MAX_SCRIPT_BYTES) {
    editorError.value = t('scraper.plugins.fileTooLargeError')
    return
  }
  try {
    const text = await file.text()
    editorScript.value = text
    editorError.value = ''
    snackbar.show(t('scraper.plugins.fileLoadedToast', { name: file.name }))
  } catch (err) {
    editorError.value = extractApiError(err)
  }
}

function handleInsertTemplate(): void {
  editorScript.value = NEW_PLUGIN_TEMPLATE
  editorError.value = ''
}

async function handleSaveScript(): Promise<void> {
  if (savingScript.value || loadingScript.value) return
  if (!editorScript.value.trim()) {
    editorError.value = t('scraper.plugins.scriptRequiredError')
    return
  }
  if (editorScriptBytes.value > MAX_SCRIPT_BYTES) {
    editorError.value = t('scraper.plugins.fileTooLargeError')
    return
  }
  savingScript.value = true
  editorError.value = ''
  try {
    const saved = await scraperApi.upsertPlugin({
      script: editorScript.value,
      source_repo: editorSourceRepo.value,
    })
    editorOpen.value = false
    snackbar.show(t('scraper.plugins.savedToast', { name: saved.name, id: saved.id }))
    await loadPlugins()
    if (marketCatalog.value) {
      void loadMarket(true)
    }
    emit('changed')
  } catch (err) {
    editorError.value = extractApiError(err)
  } finally {
    savingScript.value = false
  }
}

async function handleRestoreOrDelete(plugin: ScraperPluginSummaryDto): Promise<void> {
  if (busyPluginId.value) return
  const isRestore = plugin.builtin && plugin.overridden
  const confirmed = await dialogStore.confirm({
    title: isRestore
      ? t('scraper.plugins.restoreConfirmTitle')
      : t('scraper.plugins.deleteConfirmTitle'),
    message: isRestore
      ? t('scraper.plugins.restoreConfirmMessage', { name: plugin.name, id: plugin.id })
      : t('scraper.plugins.deleteConfirmMessage', { name: plugin.name, id: plugin.id }),
    danger: !isRestore,
    confirmText: isRestore ? t('scraper.plugins.restoreBtn') : t('scraper.plugins.deleteBtn'),
  })
  if (!confirmed) return

  busyPluginId.value = plugin.id
  try {
    const outcome = await scraperApi.deleteOrResetPlugin(plugin.id)
    if (outcome.restored_builtin) {
      snackbar.show(t('scraper.plugins.restoredToast', { name: plugin.name }))
    } else if (outcome.removed) {
      snackbar.show(t('scraper.plugins.deletedToast', { name: plugin.name }))
    }
    await loadPlugins()
    if (marketCatalog.value) {
      void loadMarket(true)
    }
    emit('changed')
  } catch (err) {
    snackbar.show({ message: extractApiError(err), tone: 'error' })
  } finally {
    busyPluginId.value = null
  }
}

async function handleCopySha(plugin: ScraperPluginSummaryDto): Promise<void> {
  await copyText(`sha-${plugin.id}`, plugin.sha256)
  snackbar.show(t('scraper.plugins.shaCopiedToast'))
}

async function loadMarket(silent = false): Promise<void> {
  const customUrl = marketRepoInput.value.trim()
  if (customUrl && !isSafeHttpUrl(customUrl)) {
    marketError.value = t('scraper.plugins.marketInvalidRepoUrl')
    return
  }
  loadingMarket.value = true
  marketError.value = ''
  try {
    marketCatalog.value = await scraperApi.fetchPluginMarket(customUrl || null)
  } catch (err) {
    const msg = extractApiError(err)
    marketError.value = msg
    if (!silent) {
      snackbar.show({ message: msg, tone: 'error' })
    }
  } finally {
    loadingMarket.value = false
  }
}

async function handleInstallMarketEntry(entry: ScraperMarketEntryDto): Promise<void> {
  if (installingMarketId.value) return
  installingMarketId.value = entry.id
  try {
    const saved = await scraperApi.installMarketPlugin({
      download_url: entry.download_url,
      sha256: entry.sha256,
      source_repo: marketCatalog.value?.repo_url ?? (marketRepoInput.value.trim() || null),
    })
    snackbar.show(
      entry.has_update
        ? t('scraper.plugins.marketUpdatedToast', { name: saved.name, version: saved.version })
        : t('scraper.plugins.marketInstalledToast', { name: saved.name, version: saved.version }),
    )
    await Promise.all([loadPlugins(), loadMarket(true)])
    emit('changed')
  } catch (err) {
    snackbar.show({ message: extractApiError(err), tone: 'error' })
  } finally {
    installingMarketId.value = null
  }
}

defineExpose({ refresh })

onMounted(() => {
  void loadPlugins()
})
</script>

<template>
  <div class="flex flex-col gap-4">
    <!-- Section 1: Loaded QuickJS Scraper Plugins -->
    <Card class="overflow-hidden p-0">
      <div
        class="flex flex-wrap items-start justify-between gap-3 border-b border-border px-4 py-3.5 sm:px-5"
      >
        <div class="min-w-0 flex-1">
          <div class="flex flex-wrap items-center gap-2">
            <h3 class="text-sm font-semibold text-foreground">
              {{ t('scraper.plugins.sectionTitle', { count: filteredPlugins.length }) }}
            </h3>
            <span class="text-xs text-muted-foreground tabular-nums">
              {{
                t('scraper.plugins.summaryCounts', {
                  builtin: pluginStats.builtin,
                  overridden: pluginStats.overridden,
                  custom: pluginStats.custom,
                })
              }}
            </span>
          </div>
          <p class="mt-0.5 text-xs text-muted-foreground">
            {{ t('scraper.plugins.sectionDesc') }}
          </p>
        </div>
        <div class="flex shrink-0 items-center gap-1.5">
          <Button size="sm" @click="openCreateDialog">
            <LuPlus class="size-3.5 shrink-0" />
            <span>{{ t('scraper.plugins.newOrImportBtn') }}</span>
          </Button>
          <Button
            size="icon-sm"
            variant="ghost"
            :aria-label="t('common.refresh')"
            @click="loadPlugins"
          >
            <LuRefreshCw class="size-3.5" :class="loadingPlugins ? 'animate-spin' : ''" />
          </Button>
        </div>
      </div>

      <!-- Search & Filters -->
      <div class="grid grid-cols-1 gap-2 border-b border-border bg-muted/20 px-4 py-2.5 sm:grid-cols-12 sm:px-5">
        <div class="sm:col-span-6">
          <Input
            v-model="searchQuery"
            :placeholder="t('scraper.plugins.searchPlaceholder')"
          />
        </div>
        <div class="sm:col-span-3">
          <SimpleSelect
            :model-value="filterTarget"
            :options="targetFilterOptions"
            @update:model-value="filterTarget = $event as 'all' | ScrapeTargetKind"
          />
        </div>
        <div class="sm:col-span-3">
          <SimpleSelect
            :model-value="filterStatus"
            :options="statusFilterOptions"
            @update:model-value="filterStatus = $event as StatusFilter"
          />
        </div>
      </div>

      <!-- Plugin List -->
      <div v-if="showPluginsSkeleton && plugins.length === 0" class="space-y-2 p-4">
        <Skeleton v-for="i in 4" :key="`plugin-sk-${i}`" class="h-16 w-full" />
      </div>
      <EmptyState
        v-else-if="!loadingPlugins && filteredPlugins.length === 0"
        compact
        :icon="LuFileCode"
        :title="t('scraper.plugins.emptyTitle')"
        :description="t('scraper.plugins.emptyDesc')"
      />
      <ul v-else class="divide-y divide-border">
        <li
          v-for="plugin in filteredPlugins"
          :key="plugin.id"
          class="flex flex-col gap-3 px-4 py-3 transition-colors hover:bg-muted/25 sm:flex-row sm:items-center sm:px-5"
        >
          <div class="min-w-0 flex-1 space-y-1.5">
            <div class="flex flex-wrap items-center gap-1.5">
              <span class="text-sm font-medium text-foreground">{{ plugin.name }}</span>
              <span class="font-mono text-[11px] text-muted-foreground">{{ plugin.id }}</span>
              <Badge variant="outline" class="font-mono text-[10px]">v{{ plugin.version }}</Badge>

              <Badge v-if="plugin.overridden" variant="warning" class="text-[10px]">
                {{ t('scraper.plugins.badgeOverridden') }}
              </Badge>
              <Badge v-else-if="plugin.builtin" variant="secondary" class="text-[10px]">
                {{ t('scraper.plugins.badgeBuiltin') }}
              </Badge>
              <Badge v-else variant="default" class="text-[10px]">
                {{ t('scraper.plugins.badgeCustom') }}
              </Badge>

              <Badge v-if="plugin.adult" variant="destructive" class="text-[10px]">
                {{ t('scraper.plugins.badgeAdult') }}
              </Badge>
              <Badge v-if="plugin.requires_api_key" variant="warning" class="text-[10px]">
                {{ t('scraper.plugins.badgeNeedsKey') }}
              </Badge>
              <Badge v-if="plugin.webnovel_serial_only" variant="outline" class="text-[10px]">
                {{ t('scraper.plugins.badgeWebnovelOnly') }}
              </Badge>
            </div>

            <p v-if="plugin.description" class="text-xs text-muted-foreground">
              {{ plugin.description }}
            </p>

            <div class="flex flex-wrap items-center gap-1.5 text-[11px] text-muted-foreground">
              <span
                v-for="tgt in plugin.supported_targets"
                :key="`${plugin.id}-${tgt}`"
                class="rounded bg-muted px-1.5 py-0.5 text-foreground/80"
              >
                {{ targetLabel(tgt) }}
              </span>

              <button
                type="button"
                class="inline-flex cursor-pointer items-center gap-1 rounded px-1.5 py-0.5 font-mono text-[11px] text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
                :title="`${t('scraper.plugins.copyShaTooltip')}: ${plugin.sha256}`"
                @click="handleCopySha(plugin)"
              >
                <span>sha256:{{ shortSha(plugin.sha256) }}</span>
                <LuCheck v-if="copiedKey === `sha-${plugin.id}`" class="size-3 text-emerald-600 dark:text-emerald-400" />
                <LuCopy v-else class="size-3" />
              </button>

              <a
                v-if="isSafeHttpUrl(plugin.website)"
                :href="plugin.website"
                target="_blank"
                rel="noopener noreferrer"
                class="inline-flex items-center gap-0.5 text-primary hover:underline"
              >
                <span>{{ plugin.website }}</span>
                <LuExternalLink class="size-3" />
              </a>
            </div>
          </div>

          <div class="flex shrink-0 flex-wrap items-center gap-1.5">
            <Button
              size="xs"
              variant="outline"
              :disabled="busyPluginId === plugin.id"
              @click="openEditDialog(plugin)"
            >
              <LuCode class="size-3.5 shrink-0" />
              <span>{{ t('scraper.plugins.editBtn') }}</span>
            </Button>
            <Button
              v-if="plugin.builtin && plugin.overridden"
              size="xs"
              variant="outline"
              :loading="busyPluginId === plugin.id"
              @click="handleRestoreOrDelete(plugin)"
            >
              <LuRotateCcw v-if="busyPluginId !== plugin.id" class="size-3.5 shrink-0" />
              <span>{{ t('scraper.plugins.restoreBtn') }}</span>
            </Button>
            <Button
              v-else-if="!plugin.builtin"
              size="xs"
              variant="outline"
              class="text-destructive hover:text-destructive"
              :loading="busyPluginId === plugin.id"
              @click="handleRestoreOrDelete(plugin)"
            >
              <LuTrash2 v-if="busyPluginId !== plugin.id" class="size-3.5 shrink-0" />
              <span>{{ t('scraper.plugins.deleteBtn') }}</span>
            </Button>
          </div>
        </li>
      </ul>
    </Card>

    <!-- Section 2: Scraper Plugin Market -->
    <Card class="overflow-hidden p-0">
      <div class="border-b border-border px-4 py-3.5 sm:px-5">
        <div class="flex items-center gap-2">
          <LuStore class="size-4 shrink-0 text-primary" />
          <h3 class="text-sm font-semibold text-foreground">
            {{ t('scraper.plugins.marketTitle') }}
          </h3>
        </div>
        <p class="mt-0.5 text-xs text-muted-foreground">
          {{ t('scraper.plugins.marketDesc') }}
        </p>

        <form
          class="mt-3 flex flex-col gap-2 sm:flex-row sm:items-center"
          @submit.prevent="loadMarket(false)"
        >
          <div class="min-w-0 flex-1">
            <Input
              v-model="marketRepoInput"
              type="url"
              :disabled="loadingMarket"
              :placeholder="t('scraper.plugins.marketRepoPlaceholder')"
            />
          </div>
          <Button type="submit" size="sm" :loading="loadingMarket" class="shrink-0">
            <LuDownload v-if="!loadingMarket" class="size-3.5 shrink-0" />
            <span>{{ t('scraper.plugins.marketLoadBtn') }}</span>
          </Button>
        </form>

        <Alert v-if="marketError" variant="destructive" class="mt-3">
          <LuAlertCircle class="size-4" />
          <AlertDescription>{{ marketError }}</AlertDescription>
        </Alert>
      </div>

      <template v-if="marketCatalog">
        <div
          class="flex flex-wrap items-center justify-between gap-2 border-b border-border bg-muted/20 px-4 py-2.5 sm:px-5"
        >
          <span class="truncate text-xs text-muted-foreground">
            {{
              t('scraper.plugins.marketLoadedSummary', {
                repo: marketCatalog.repo_name || marketCatalog.repo_url,
                count: marketCatalog.scrapers.length,
              })
            }}
          </span>
          <div class="w-full sm:w-64">
            <Input
              v-model="marketSearch"
              :placeholder="t('scraper.plugins.marketSearchPlaceholder')"
            />
          </div>
        </div>

        <EmptyState
          v-if="filteredMarketEntries.length === 0"
          compact
          :icon="LuStore"
          :title="t('scraper.plugins.marketNoMatchTitle')"
          :description="t('scraper.plugins.marketNoMatchDesc')"
        />

        <ul v-else class="divide-y divide-border">
          <li
            v-for="entry in filteredMarketEntries"
            :key="`${entry.id}:${entry.download_url}`"
            class="flex flex-col gap-3 px-4 py-3 transition-colors hover:bg-muted/25 sm:flex-row sm:items-center sm:px-5"
          >
            <div class="min-w-0 flex-1 space-y-1.5">
              <div class="flex flex-wrap items-center gap-1.5">
                <span class="text-sm font-medium text-foreground">{{ entry.name }}</span>
                <span class="font-mono text-[11px] text-muted-foreground">{{ entry.id }}</span>
                <Badge variant="outline" class="font-mono text-[10px]">v{{ entry.version }}</Badge>
                <Badge v-if="entry.category" variant="secondary" class="text-[10px]">
                  {{ entry.category }}
                </Badge>

                <Badge v-if="entry.has_update" variant="warning" class="text-[10px]">
                  {{ t('scraper.plugins.marketBadgeUpdate') }}
                </Badge>
                <Badge v-else-if="entry.installed" variant="success" class="text-[10px]">
                  {{ t('scraper.plugins.marketBadgeInstalled') }}
                </Badge>
                <Badge v-else-if="entry.builtin" variant="outline" class="text-[10px]">
                  {{ t('scraper.plugins.marketBadgeBuiltin') }}
                </Badge>

                <Badge v-if="entry.overridden" variant="secondary" class="text-[10px]">
                  {{ t('scraper.plugins.badgeOverridden') }}
                </Badge>
                <Badge v-if="entry.adult" variant="destructive" class="text-[10px]">
                  {{ t('scraper.plugins.badgeAdult') }}
                </Badge>
                <Badge v-if="entry.requires_api_key" variant="warning" class="text-[10px]">
                  {{ t('scraper.plugins.badgeNeedsKey') }}
                </Badge>
              </div>

              <p v-if="entry.description" class="text-xs text-muted-foreground">
                {{ entry.description }}
              </p>

              <div class="flex flex-wrap items-center gap-1.5 text-[11px] text-muted-foreground">
                <span
                  v-for="tgt in entry.supported_targets"
                  :key="`${entry.id}-m-${tgt}`"
                  class="rounded bg-muted px-1.5 py-0.5 text-foreground/80"
                >
                  {{ targetLabel(tgt) }}
                </span>
                <span v-if="entry.installed_version" class="font-mono">
                  {{ t('scraper.plugins.installedVersionHint', { version: entry.installed_version }) }}
                </span>
                <span v-if="entry.sha256" class="font-mono">
                  sha256:{{ shortSha(entry.sha256) }}
                </span>
              </div>
            </div>

            <div class="flex shrink-0 items-center gap-1.5">
              <Button
                size="xs"
                :variant="entry.has_update || !entry.installed ? 'default' : 'outline'"
                :loading="installingMarketId === entry.id"
                :disabled="installingMarketId !== null && installingMarketId !== entry.id"
                @click="handleInstallMarketEntry(entry)"
              >
                <LuDownload v-if="installingMarketId !== entry.id" class="size-3.5 shrink-0" />
                <span>
                  {{
                    entry.has_update
                      ? t('scraper.plugins.marketUpdateBtn')
                      : entry.installed
                        ? t('scraper.plugins.marketReinstallBtn')
                        : t('scraper.plugins.marketInstallBtn')
                  }}
                </span>
              </Button>
            </div>
          </li>
        </ul>
      </template>

      <EmptyState
        v-else-if="!loadingMarket"
        compact
        :icon="LuStore"
        :title="t('scraper.plugins.marketEmptyTitle')"
        :description="t('scraper.plugins.marketEmptyDesc')"
      />
    </Card>

    <!-- Create / Import / Edit QuickJS Script Dialog -->
    <Dialog v-model:open="editorOpen">
      <DialogContent class="max-w-3xl" :disable-close="savingScript">
        <DialogHeader>
          <DialogTitle>
            {{
              editorMode === 'edit' && editorTargetPlugin
                ? t('scraper.plugins.editorEditTitle', { name: editorTargetPlugin.name })
                : t('scraper.plugins.editorCreateTitle')
            }}
          </DialogTitle>
          <DialogDescription>
            {{ t('scraper.plugins.editorDesc') }}
          </DialogDescription>
        </DialogHeader>

        <div class="flex flex-col gap-3">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="flex flex-wrap items-center gap-2">
              <input
                ref="fileInputRef"
                type="file"
                accept=".js,.mjs,text/javascript,application/javascript"
                class="hidden"
                @change="handleFileSelected"
              />
              <Button
                type="button"
                size="xs"
                variant="outline"
                :disabled="savingScript || loadingScript"
                @click="triggerFilePick"
              >
                <LuUpload class="size-3.5 shrink-0" />
                <span>{{ t('scraper.plugins.pickFileBtn') }}</span>
              </Button>
              <Button
                v-if="editorMode === 'create'"
                type="button"
                size="xs"
                variant="outline"
                :disabled="savingScript"
                @click="handleInsertTemplate"
              >
                <LuFileCode class="size-3.5 shrink-0" />
                <span>{{ t('scraper.plugins.insertTemplateBtn') }}</span>
              </Button>
            </div>
            <span
              class="font-mono text-[11px] tabular-nums"
              :class="
                editorScriptBytes > MAX_SCRIPT_BYTES
                  ? 'text-destructive font-medium'
                  : 'text-muted-foreground'
              "
            >
              {{ t('scraper.plugins.scriptSizeInfo', { size: formatBytes(editorScriptBytes) }) }}
            </span>
          </div>

          <Alert v-if="editorError" variant="destructive">
            <LuAlertCircle class="size-4" />
            <AlertDescription class="break-words whitespace-pre-wrap">
              {{ editorError }}
            </AlertDescription>
          </Alert>

          <div v-if="loadingScript" class="space-y-2 py-6">
            <Skeleton class="h-6 w-1/3" />
            <Skeleton class="h-64 w-full" />
            <p class="text-center text-xs text-muted-foreground">
              {{ t('scraper.plugins.loadingScript') }}
            </p>
          </div>
          <Textarea
            v-else
            v-model="editorScript"
            spellcheck="false"
            class="min-h-[320px] font-mono text-xs leading-relaxed sm:min-h-[380px]"
            :disabled="savingScript"
            :placeholder="t('scraper.plugins.scriptPlaceholder')"
          />
        </div>

        <DialogFooter>
          <Button
            type="button"
            variant="outline"
            :disabled="savingScript"
            @click="editorOpen = false"
          >
            {{ t('common.cancel') }}
          </Button>
          <Button
            type="button"
            :loading="savingScript"
            :disabled="loadingScript || !editorScript.trim() || editorScriptBytes > MAX_SCRIPT_BYTES"
            @click="handleSaveScript"
          >
            <LuSave v-if="!savingScript" class="size-3.5 shrink-0" />
            <span>{{ t('scraper.plugins.saveScriptBtn') }}</span>
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  </div>
</template>
