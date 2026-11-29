<script setup lang="ts" generic="S extends OnlineSourceSummaryDto">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuAlertCircle,
  LuCheckCircle2,
  LuChevronDown,
  LuChevronUp,
  LuDownload,
  LuGlobe,
  LuLoader2,
  LuPlus,
  LuRefreshCw,
  LuSearch,
  LuStore,
  LuTrash2,
} from 'vue-icons-plus/lu'
import MdDialog from '@/components/ui/MdDialog.vue'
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

const props = defineProps<{
  open: boolean
  domainLabel: string
  adapter: OnlineSourceManagerAdapter<S>
}>()

const emit = defineEmits<{
  close: []
  installed: []
}>()

const { t } = useI18n()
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
      if (seq !== loadSeq || !props.open) return
      repos.value = [...(repoRes.repos ?? [])]
    }
    const cat = await props.adapter.fetchRepoCatalog({
      domain: scopeAllDomains.value ? null : props.adapter.domain,
    })
    if (seq !== loadSeq || !props.open) return
    catalogPlugins.value = cat.plugins ?? []
    catalogErrors.value = cat.errors ?? []
  } catch (err) {
    if (seq !== loadSeq || !props.open) return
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
    if (seq !== loadSeq || !props.open) return
    catalogPlugins.value = cat.plugins ?? []
    catalogErrors.value = cat.errors ?? []
  } catch (err) {
    if (seq !== loadSeq || !props.open) return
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
    snackbar.show({ message: t('onlineSources.login.blockedExternalUrl'), tone: 'error' })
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

function toggleDomainScope(all: boolean): void {
  if (scopeAllDomains.value === all) return
  scopeAllDomains.value = all
  void refreshCatalogOnly()
}

watch(
  () => props.open,
  (isOpen) => {
    if (!isOpen) {
      loadSeq += 1
      return
    }
    searchQuery.value = ''
    scopeAllDomains.value = false
    void loadReposAndCatalog()
  },
  { immediate: true },
)
</script>

<template>
  <MdDialog :open="open" size="lg" @close="emit('close')">
    <template #header>
      <div class="flex min-w-0 flex-1 items-start gap-3">
        <div
          class="flex h-10 w-10 shrink-0 items-center justify-center rounded-corner-full bg-primary-container text-on-primary-container"
        >
          <LuStore class="h-5 w-5" aria-hidden="true" />
        </div>
        <div class="min-w-0 flex-1">
          <h2 class="text-title-large truncate text-on-surface">
            {{ t('onlineSources.market.title') }}
          </h2>
          <p class="text-body-small mt-0.5 text-on-surface-variant">
            {{ t('onlineSources.market.subtitle') }}
          </p>
        </div>
      </div>
    </template>

    <div class="flex flex-col gap-3.5 py-1">
      <!-- Subscribed Repositories Collapsible Card -->
      <div class="rounded-corner-lg bg-surface-container px-3.5 py-2.5">
        <div class="flex items-center justify-between gap-2">
          <button
            type="button"
            class="flex min-w-0 flex-1 cursor-pointer items-center gap-2 text-left"
            @click="showReposEditor = !showReposEditor"
          >
            <LuGlobe class="h-4 w-4 shrink-0 text-primary" aria-hidden="true" />
            <span class="text-label-large text-on-surface">
              {{ t('onlineSources.market.reposSectionTitle') }} ({{ repos.length }})
            </span>
            <component
              :is="showReposEditor ? LuChevronUp : LuChevronDown"
              class="h-4 w-4 text-on-surface-variant"
              aria-hidden="true"
            />
          </button>

          <button
            type="button"
            :disabled="loadingCatalog"
            class="md-btn md-btn-text md-state h-8 px-2.5 text-xs"
            @click="refreshCatalogOnly"
          >
            <LuRefreshCw class="h-3.5 w-3.5" :class="loadingCatalog ? 'animate-spin' : ''" />
            <span>{{ t('onlineSources.market.refreshCatalogBtn') }}</span>
          </button>
        </div>

        <div v-if="showReposEditor" class="mt-3 flex flex-col gap-2.5">
          <div v-if="repos.length > 0" class="flex flex-col gap-1.5">
            <div
              v-for="(repoUrl, idx) in repos"
              :key="`${repoUrl}-${idx}`"
              class="flex items-center justify-between gap-2 rounded-corner-md bg-surface-container-high px-3 py-1.5"
            >
              <span class="truncate font-mono text-xs text-on-surface">{{ repoUrl }}</span>
              <button
                type="button"
                class="md-icon-btn md-state h-7 w-7 shrink-0 text-on-surface-variant hover:text-error"
                @click="handleRemoveRepo(idx)"
              >
                <LuTrash2 class="h-3.5 w-3.5" />
              </button>
            </div>
          </div>

          <div class="flex flex-wrap items-center gap-2">
            <input
              v-model="newRepoInput"
              type="url"
              class="md-input h-9 min-w-[14rem] flex-1 font-mono text-xs"
              :placeholder="t('onlineSources.market.repoInputPlaceholder')"
              @keydown.enter.prevent="handleAddRepo"
            />
            <button
              type="button"
              :disabled="!newRepoInput.trim()"
              class="md-btn md-btn-tonal md-state h-9 px-3 text-xs"
              @click="handleAddRepo"
            >
              <LuPlus class="h-3.5 w-3.5" />
              <span>{{ t('onlineSources.market.addRepoBtn') }}</span>
            </button>
            <button
              type="button"
              :disabled="savingRepos"
              class="md-btn md-btn-filled md-state h-9 px-3.5 text-xs"
              @click="handleSaveRepos"
            >
              <LuLoader2 v-if="savingRepos" class="h-3.5 w-3.5 animate-spin" />
              <span>{{ t('onlineSources.market.saveReposBtn') }}</span>
            </button>
          </div>
        </div>
      </div>

      <!-- Search + Domain Filter + Batch Update -->
      <div class="flex flex-wrap items-center justify-between gap-2">
        <div class="relative min-w-[13rem] flex-1">
          <LuSearch
            class="pointer-events-none absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-on-surface-variant"
            aria-hidden="true"
          />
          <input
            v-model="searchQuery"
            type="search"
            class="md-input h-9 w-full pl-9 text-xs"
            :placeholder="t('onlineSources.market.searchPlaceholder')"
          />
        </div>

        <div class="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            class="md-chip md-state"
            :class="
              !scopeAllDomains
                ? 'md-chip-selected'
                : 'border-transparent bg-surface-container-low text-on-surface-variant'
            "
            @click="toggleDomainScope(false)"
          >
            {{ t('onlineSources.market.scopeCurrentDomain', { domain: domainLabel }) }}
          </button>
          <button
            type="button"
            class="md-chip md-state"
            :class="
              scopeAllDomains
                ? 'md-chip-selected'
                : 'border-transparent bg-surface-container-low text-on-surface-variant'
            "
            @click="toggleDomainScope(true)"
          >
            {{ t('onlineSources.market.scopeAllDomains') }}
          </button>

          <button
            v-if="updatablePlugins.length > 0"
            type="button"
            :disabled="updatingAll"
            class="md-btn md-btn-filled md-state h-8 px-3 text-xs"
            @click="handleUpdateAll"
          >
            <LuLoader2 v-if="updatingAll" class="h-3.5 w-3.5 animate-spin" />
            <LuDownload v-else class="h-3.5 w-3.5" />
            <span>
              {{ t('onlineSources.market.updateAllBtn', { count: updatablePlugins.length }) }}
            </span>
          </button>
        </div>
      </div>

      <!-- Fetch Errors -->
      <div v-if="catalogErrors.length > 0" class="flex flex-col gap-1.5">
        <div
          v-for="err in catalogErrors"
          :key="err.repo_url"
          role="alert"
          class="flex items-start gap-2 rounded-corner-md bg-error-container/80 px-3 py-2 text-xs text-on-error-container"
        >
          <LuAlertCircle class="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
          <span class="break-all">
            {{ t('onlineSources.market.repoErrorPrefix', { url: err.repo_url, error: err.error }) }}
          </span>
        </div>
      </div>

      <!-- Catalog List -->
      <div
        v-if="loadingCatalog && catalogPlugins.length === 0"
        class="flex items-center justify-center gap-2 py-12 text-sm text-on-surface-variant"
      >
        <LuLoader2 class="h-5 w-5 animate-spin text-primary" />
        <span>{{ t('onlineSources.market.loadingCatalog') }}</span>
      </div>

      <div
        v-else-if="filteredPlugins.length === 0"
        class="rounded-corner-lg bg-surface-container-low py-10 text-center text-sm text-on-surface-variant"
      >
        {{ t('onlineSources.market.emptyCatalog') }}
      </div>

      <div v-else class="flex max-h-[52vh] flex-col gap-2 overflow-y-auto pr-0.5">
        <div
          v-for="entry in filteredPlugins"
          :key="pluginKey(entry)"
          class="flex items-start justify-between gap-3 rounded-corner-lg bg-surface-container px-3.5 py-3"
        >
          <div class="min-w-0 flex-1">
            <div class="flex flex-wrap items-center gap-1.5">
              <span class="text-title-small text-on-surface">{{ entry.name }}</span>
              <span
                class="rounded-corner-full bg-surface-container-highest px-2 py-0.5 font-mono text-[11px] text-on-surface-variant"
              >
                v{{ entry.version }}
              </span>
              <span
                v-if="scopeAllDomains"
                class="rounded-corner-full bg-secondary-container px-2 py-0.5 text-[11px] text-on-secondary-container"
              >
                {{ domainBadgeLabel(entry.domain) }}
              </span>
              <span
                v-for="grp in parseSourceGroups(entry.group)"
                :key="grp"
                class="rounded-corner-full bg-surface-container-high px-2 py-0.5 text-[11px] text-on-surface-variant"
              >
                {{ grp }}
              </span>
              <span
                v-if="entry.installed_source_id"
                class="inline-flex items-center gap-1 rounded-corner-full bg-success-container/70 px-2 py-0.5 text-[11px] text-on-success-container"
              >
                <LuCheckCircle2 class="h-3 w-3" aria-hidden="true" />
                <span>
                  {{
                    t('onlineSources.market.installedBadge', {
                      version: entry.installed_version || '1.0.0',
                    })
                  }}
                </span>
              </span>
            </div>

            <p class="mt-0.5 truncate font-mono text-xs text-on-surface-variant">
              {{ entry.id }} · {{ entry.base_url }}
            </p>
            <p
              v-if="entry.description"
              class="mt-1 line-clamp-2 text-xs text-on-surface-variant"
            >
              {{ entry.description }}
            </p>
          </div>

          <div class="shrink-0 pt-0.5">
            <button
              type="button"
              :disabled="installingKeys.has(pluginKey(entry)) || updatingAll"
              class="md-btn md-state h-8 px-3 text-xs"
              :class="
                entry.has_update
                  ? 'md-btn-filled'
                  : entry.installed_source_id
                    ? 'md-btn-text'
                    : 'md-btn-tonal'
              "
              @click="handleInstallSingle(entry)"
            >
              <LuLoader2
                v-if="installingKeys.has(pluginKey(entry))"
                class="h-3.5 w-3.5 animate-spin"
              />
              <LuDownload v-else class="h-3.5 w-3.5" />
              <span>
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
    </div>

    <template #footer>
      <div class="flex w-full items-center justify-end">
        <button type="button" class="md-btn md-btn-tonal md-state" @click="emit('close')">
          {{ t('onlineSources.login.doneBtn') }}
        </button>
      </div>
    </template>
  </MdDialog>
</template>
