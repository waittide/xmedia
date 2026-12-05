<script setup lang="ts" generic="S extends OnlineSourceSummaryDto">
import { computed, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuAlertCircle,
  LuCheckCircle2,
  LuChevronDown,
  LuChevronUp,
  LuDownload,
  LuGlobe,
  LuPlus,
  LuRefreshCw,
  LuSearch,
  LuSettings2,
  LuTrash2,
} from 'vue-icons-plus/lu'
import { useRouter } from 'vue-router'
import {
  Skeleton,
} from '@/components/ui'
import { useSnackbarStore } from '@/stores/snackbar'
import { parseSourceGroups } from './sourceGroups'
import {
  extractApiError,
  isSafeHttpUrl,
  type OnlineDomain,
  type OnlineSourceManagerAdapter,
  type OnlineSourceSummaryDto,
  type RepoFetchErrorDto,
  type RepoPluginEntryDto,
} from './types'

const props = withDefaults(
  defineProps<{
    domainLabel: string
    adapter: OnlineSourceManagerAdapter<S>
    active?: boolean
    compactList?: boolean
    showRepoEditor?: boolean
  }>(),
  {
    active: true,
    compactList: false,
    showRepoEditor: false,
  },
)

const emit = defineEmits<{
  installed: []
}>()

const { t } = useI18n()
const router = useRouter()
const snackbar = useSnackbarStore()

const loadingCatalog = ref(false)
const savingRepos = ref(false)
const showReposEditor = ref(false)
const repos = ref<string[]>([])
const newRepoInput = ref('')

const scopeAllDomains = ref(false)
const searchQuery = ref('')
const catalogPlugins = ref<RepoPluginEntryDto[]>([])
const catalogErrors = ref<RepoFetchErrorDto[]>([])
const installingKeys = ref<Set<string>>(new Set())
const updatingAll = ref(false)

let loadSeq = 0

function pluginKey(entry: RepoPluginEntryDto): string {
  return `${entry.domain}:${entry.id}:${entry.download_url}`
}

function setInstallingKey(key: string, active: boolean): void {
  const next = new Set(installingKeys.value)
  if (active) next.add(key)
  else next.delete(key)
  installingKeys.value = next
}

const filteredPlugins = computed<RepoPluginEntryDto[]>(() => {
  const q = searchQuery.value.trim().toLowerCase()
  if (!q) return catalogPlugins.value
  return catalogPlugins.value.filter(
    (p) =>
      p.name.toLowerCase().includes(q) ||
      p.id.toLowerCase().includes(q) ||
      p.group.toLowerCase().includes(q) ||
      p.base_url.toLowerCase().includes(q) ||
      (p.description ?? '').toLowerCase().includes(q),
  )
})

const updatablePlugins = computed<RepoPluginEntryDto[]>(() =>
  filteredPlugins.value.filter((p) => p.has_update),
)

function domainBadgeLabel(domain: OnlineDomain): string {
  return t(`onlineSources.domainLabel.${domain}`)
}

async function loadReposAndCatalog(): Promise<void> {
  if (!props.adapter.fetchRepoCatalog) return
  const seq = ++loadSeq
  loadingCatalog.value = true
  try {
    if (props.adapter.listRepos) {
      const repoRes = await props.adapter.listRepos()
      if (seq !== loadSeq || !props.active) return
      repos.value = [...(repoRes.repos ?? [])]
    }
    const cat = await props.adapter.fetchRepoCatalog({
      domain: scopeAllDomains.value ? null : props.adapter.domain,
    })
    if (seq !== loadSeq || !props.active) return
    catalogPlugins.value = cat.plugins ?? []
    catalogErrors.value = cat.errors ?? []
  } catch (err) {
    if (seq !== loadSeq || !props.active) return
    snackbar.show({ message: extractApiError(err), tone: 'error' })
  } finally {
    if (seq === loadSeq) {
      loadingCatalog.value = false
    }
  }
}

async function refreshCatalogOnly(): Promise<void> {
  if (!props.adapter.fetchRepoCatalog) return
  const seq = ++loadSeq
  loadingCatalog.value = true
  try {
    const cat = await props.adapter.fetchRepoCatalog({
      domain: scopeAllDomains.value ? null : props.adapter.domain,
    })
    if (seq !== loadSeq || !props.active) return
    catalogPlugins.value = cat.plugins ?? []
    catalogErrors.value = cat.errors ?? []
  } catch (err) {
    if (seq !== loadSeq || !props.active) return
    snackbar.show({ message: extractApiError(err), tone: 'error' })
  } finally {
    if (seq === loadSeq) {
      loadingCatalog.value = false
    }
  }
}

function handleAddRepo(): void {
  const url = newRepoInput.value.trim()
  if (!url) return
  if (!isSafeHttpUrl(url)) {
    snackbar.show({
      message: t('onlineSources.market.invalidRepoUrl'),
      tone: 'error',
    })
    return
  }
  if (!repos.value.includes(url)) {
    repos.value = [...repos.value, url]
  }
  newRepoInput.value = ''
}

function handleRemoveRepo(idx: number): void {
  repos.value = repos.value.filter((_, i) => i !== idx)
}

async function handleSaveRepos(): Promise<void> {
  if (!props.adapter.updateRepos || savingRepos.value) return
  if (newRepoInput.value.trim()) {
    handleAddRepo()
  }
  savingRepos.value = true
  try {
    const saved = await props.adapter.updateRepos(repos.value)
    repos.value = [...(saved.repos ?? [])]
    snackbar.show({ message: t('onlineSources.market.reposSavedToast') })
    await refreshCatalogOnly()
  } catch (err) {
    snackbar.show({ message: extractApiError(err), tone: 'error' })
  } finally {
    savingRepos.value = false
  }
}

async function handleInstallSingle(entry: RepoPluginEntryDto): Promise<void> {
  if (!props.adapter.installRepoPlugins) return
  const key = pluginKey(entry)
  if (installingKeys.value.has(key) || updatingAll.value) return
  setInstallingKey(key, true)
  try {
    const rep = await props.adapter.installRepoPlugins([
      {
        download_url: entry.download_url,
        expected_sha256: entry.sha256 ?? null,
        domain: entry.domain,
      },
    ])
    snackbar.show({
      message: t('onlineSources.market.installedToast', {
        imported: rep.imported_count,
        updated: rep.updated_count,
      }),
    })
    emit('installed')
    await refreshCatalogOnly()
  } catch (err) {
    snackbar.show({ message: extractApiError(err), tone: 'error' })
  } finally {
    setInstallingKey(key, false)
  }
}

async function handleUpdateAll(): Promise<void> {
  if (!props.adapter.installRepoPlugins || updatingAll.value) return
  const targets = updatablePlugins.value
  if (targets.length === 0) return
  updatingAll.value = true
  try {
    const rep = await props.adapter.installRepoPlugins(
      targets.map((entry) => ({
        download_url: entry.download_url,
        expected_sha256: entry.sha256 ?? null,
        domain: entry.domain,
      })),
    )
    snackbar.show({
      message: t('onlineSources.market.installedToast', {
        imported: rep.imported_count,
        updated: rep.updated_count,
      }),
    })
    emit('installed')
    await refreshCatalogOnly()
  } catch (err) {
    snackbar.show({ message: extractApiError(err), tone: 'error' })
  } finally {
    updatingAll.value = false
  }
}

function goManageRepos(): void {
  if (props.showRepoEditor) {
    showReposEditor.value = true
    return
  }
  void router.push(`/${props.adapter.domain}/settings/store`)
}

function toggleDomainScope(all: boolean): void {
  if (scopeAllDomains.value === all) return
  scopeAllDomains.value = all
  void refreshCatalogOnly()
}

watch(
  () => [props.active, props.adapter.domain] as const,
  ([isActive], prev) => {
    if (!isActive) return
    if (!prev || !prev[0] || prev[1] !== props.adapter.domain) {
      searchQuery.value = ''
      scopeAllDomains.value = false
      void loadReposAndCatalog()
    }
  },
)

onMounted(() => {
  if (props.active) {
    void loadReposAndCatalog()
  }
})

defineExpose({
  refresh: loadReposAndCatalog,
})
</script>

<template><div class="flex flex-col gap-3.5">
    <!-- Subscribed Repositories Collapsible Card (inline editor only when showRepoEditor=true) --><div v-if="showRepoEditor" class="rounded-lg bg-card px-4 py-3">
      <div class="flex items-center justify-between gap-2">
        <button
          type="button"
          class="flex min-w-0 flex-1 cursor-pointer items-center gap-2 text-left"
          @click="showReposEditor = !showReposEditor"
        >
          <LuGlobe class="h-4 w-4 shrink-0 text-primary" aria-hidden="true" /><span class="text-xs font-medium text-foreground">
            {{ t('onlineSources.market.reposSectionTitle') }} ({{ repos.length }})
          </span><component
            :is="showReposEditor ? LuChevronUp : LuChevronDown"
            class="h-4 w-4 text-muted-foreground"
            aria-hidden="true"
          />
        </button><button
          type="button"
          :disabled="loadingCatalog"
          class="inline-flex h-9 items-center justify-center gap-2 rounded-md px-3 text-sm font-medium hover:bg-accent hover:text-accent-foreground cursor-pointer disabled:opacity-50 h-8 px-2.5 text-xs"
          @click="refreshCatalogOnly"
        >
          <LuRefreshCw class="h-3.5 w-3.5" /><span>{{ t('onlineSources.market.refreshCatalogBtn') }}</span>
        </button>
      </div><div v-if="showReposEditor" class="mt-3 flex flex-col gap-2.5">
        <div v-if="repos.length > 0" class="flex flex-col gap-1.5">
          <div
            v-for="(repoUrl, idx) in repos"
            :key="`${repoUrl}-${idx}`"
            class="flex items-center justify-between gap-2 rounded-md bg-muted px-3 py-1.5"
          >
            <span class="truncate font-mono text-xs text-foreground">{{ repoUrl }}</span><button
              type="button"
              class="md-icon-btn h-7 w-7 shrink-0 text-muted-foreground hover:text-destructive"
              @click="handleRemoveRepo(idx)"
            >
              <LuTrash2 class="h-3.5 w-3.5" />
            </button>
          </div>
        </div><div class="flex flex-wrap items-center gap-2">
          <input
            v-model="newRepoInput"
            type="url"
            class="flex rounded-md border border-input bg-transparent px-3 py-1.5 text-sm shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50 h-9 min-w-[14rem] flex-1 text-xs"
            :placeholder="t('onlineSources.market.repoInputPlaceholder')"
            @keydown.enter.prevent="handleAddRepo"
          /><button
            type="button"
            class="inline-flex h-9 items-center justify-center gap-2 rounded-md bg-secondary px-4 text-sm font-medium text-secondary-foreground shadow-xs hover:bg-secondary/80 cursor-pointer disabled:opacity-50 h-9 px-3 text-xs"
            @click="handleAddRepo"
          >
            <LuPlus class="h-3.5 w-3.5" /><span>{{ t('onlineSources.market.addRepoBtn') }}</span>
          </button><button
            type="button"
            :disabled="savingRepos"
            class="inline-flex h-9 items-center justify-center gap-2 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground shadow-xs hover:bg-primary/90 cursor-pointer disabled:opacity-50 h-9 px-3.5 text-xs"
            @click="handleSaveRepos"
          >
            <span>{{ t('onlineSources.market.saveReposBtn') }}</span>
          </button>
        </div>
      </div>
    </div><!-- Search + Domain Filter + Batch Update --><div class="flex flex-wrap items-center justify-between gap-2">
      <div class="relative min-w-[13rem] flex-1">
        <LuSearch
          class="pointer-events-none absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-muted-foreground"
          aria-hidden="true"
        /><input
          v-model="searchQuery"
          type="search"
          class="flex rounded-md border border-input bg-transparent px-3 py-1.5 text-sm shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50 h-9 w-full pl-9 text-xs"
          :placeholder="t('onlineSources.market.searchPlaceholder')"
        />
      </div><div class="flex flex-wrap items-center gap-1.5">
        <button
          type="button"
          class="md-chip"
          :class="!scopeAllDomains ? 'md-chip-selected' : 'border-transparent bg-card text-muted-foreground'"
          @click="toggleDomainScope(false)"
        >
          {{ t(`app.domains.${adapter.domain}`) }}
        </button><button
          type="button"
          class="md-chip"
          :class="scopeAllDomains ? 'md-chip-selected' : 'border-transparent bg-card text-muted-foreground'"
          @click="toggleDomainScope(true)"
        >
          {{ t('onlineSources.market.scopeAllDomains') }}
        </button><button
          v-if="!showRepoEditor"
          type="button"
          class="inline-flex h-9 items-center justify-center gap-2 rounded-md px-3 text-sm font-medium hover:bg-accent hover:text-accent-foreground cursor-pointer disabled:opacity-50 h-8 px-2.5 text-xs"
          @click="goManageRepos"
        >
          <LuSettings2 class="h-3.5 w-3.5" /><span>{{ t('onlineSources.market.reposSectionTitle') }} ({{ repos.length }})</span>
        </button><button
          v-if="updatablePlugins.length > 0"
          type="button"
          :disabled="updatingAll"
          class="inline-flex h-9 items-center justify-center gap-2 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground shadow-xs hover:bg-primary/90 cursor-pointer disabled:opacity-50 h-8 px-3 text-xs"
          @click="handleUpdateAll"
        >
          <LuDownload class="h-3.5 w-3.5" /><span>
            {{ t('onlineSources.market.updateAllBtn', { count: updatablePlugins.length }) }}
          </span>
        </button>
      </div>
    </div><!-- Fetch Errors --><div v-if="catalogErrors.length > 0" class="flex flex-col gap-1.5">
      <div
        v-for="err in catalogErrors"
        :key="err.repo_url"
        role="alert"
        class="flex items-start gap-2 rounded-md bg-destructive/15/80 px-3 py-2 text-xs text-destructive"
      >
        <LuAlertCircle class="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" /><span class="break-all">
          {{ t('onlineSources.market.repoErrorPrefix', { url: err.repo_url, error: err.error }) }}
        </span>
      </div>
    </div><!-- Catalog List --><div
      v-if="loadingCatalog && catalogPlugins.length === 0"
      class="space-y-2"
    >
      <Skeleton :style="{ height: '72px' }" v-for="i in 5" :key="`cat-sk-${i}`" />
    </div><div
      v-else-if="filteredPlugins.length === 0"
      class="rounded-lg bg-card py-10 text-center text-sm text-muted-foreground"
    >
      {{ t('onlineSources.market.emptyCatalog') }}
    </div><div
      v-else
      class="flex flex-col gap-2"
      :class="compactList ? 'max-h-[52vh] overflow-y-auto pr-0.5' : ''"
    >
      <div
        v-for="entry in filteredPlugins"
        :key="pluginKey(entry)"
        class="flex items-start justify-between gap-3 rounded-lg bg-card px-4 py-3.5 transition-colors hover:bg-muted"
      >
        <div class="min-w-0 flex-1">
          <div class="flex flex-wrap items-center gap-1.5">
            <span class="text-sm font-medium text-foreground">{{ entry.name }}</span><span
              class="rounded-full bg-muted px-2 py-0.5 font-mono text-[11px] text-muted-foreground"
            >
              v{{ entry.version }}
            </span><span
              v-if="scopeAllDomains"
              class="rounded-full bg-secondary px-2 py-0.5 text-[11px] text-secondary-foreground"
            >
              {{ domainBadgeLabel(entry.domain) }}
            </span><span
              v-for="grp in parseSourceGroups(entry.group)"
              :key="grp"
              class="rounded-full bg-muted px-2 py-0.5 text-[11px] text-muted-foreground"
            >
              {{ grp }}
            </span><span
              v-if="entry.installed_source_id"
              class="inline-flex items-center gap-1 rounded-full bg-success/15/70 px-2 py-0.5 text-[11px] text-success"
            >
              <LuCheckCircle2 class="h-3 w-3" aria-hidden="true" /><span>
                {{
                  t('onlineSources.market.installedBadge', {
                    version: entry.installed_version || '1.0.0',
                  })
                }}
              </span>
            </span>
          </div><p class="mt-0.5 truncate font-mono text-xs text-muted-foreground">
            {{ entry.id }} · {{ entry.base_url }}
          </p><p
            v-if="entry.description"
            class="mt-1 line-clamp-2 text-xs text-muted-foreground"
          >
            {{ entry.description }}
          </p>
        </div><div class="shrink-0 pt-0.5">
          <button
            type="button"
            :disabled="installingKeys.has(pluginKey(entry)) || updatingAll"
            class="h-8 px-3 text-xs"
            :class="entry.has_update ? 'inline-flex h-9 items-center justify-center gap-2 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground shadow-xs hover:bg-primary/90 cursor-pointer disabled:opacity-50' : entry.installed_source_id ? 'inline-flex h-9 items-center justify-center gap-2 rounded-md px-3 text-sm font-medium hover:bg-accent hover:text-accent-foreground cursor-pointer disabled:opacity-50' : 'inline-flex h-9 items-center justify-center gap-2 rounded-md bg-secondary px-4 text-sm font-medium text-secondary-foreground shadow-xs hover:bg-secondary/80 cursor-pointer disabled:opacity-50'"
            @click="handleInstallSingle(entry)"
          >
            <LuDownload class="h-3.5 w-3.5" /><span>
              {{
                entry.has_update
                  ? t('onlineSources.market.updateBtn', { version: entry.version })
                  : entry.installed_source_id
                    ? t('onlineSources.market.reinstallBtn')
                    : t('onlineSources.market.installBtn')
              }}
            </span>
          </button>
        </div>
      </div>
    </div>
  </div></template>
