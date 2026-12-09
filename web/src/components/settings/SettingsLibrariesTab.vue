<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import {
  LuFolderOpen,
  LuLibrary,
  LuLock,
  LuPencil,
  LuPlus,
  LuRefreshCw,
  LuSlidersHorizontal,
  LuTrash2,
} from 'vue-icons-plus/lu'
import { api } from '@/api/client'
import { localizeApiErrorMessage } from '@/i18n/apiErrors'
import LocalizedNamesFields from '@/components/common/LocalizedNamesFields.vue'
import {
  Button,
  Card,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FormField,
  MdEmptyState,
  RefreshButton,
  SimpleSelect,
  Switch,
} from '@/components/ui'
import { invalidateSwr } from '@/composables/useSwrCache'
import { useAuthStore } from '@/stores/auth'
import { useDialogStore } from '@/stores/dialog'
import { useDomainStore } from '@/stores/domain'
import { useEventsStore } from '@/stores/events'
import { useSnackbarStore } from '@/stores/snackbar'
import type {
  CoreLibraryDto,
  CoreLibrarySettingsDto,
  LibraryWatchMode,
  MediaKind,
} from '@/types/api'
import { DOMAIN_ICONS, resolveLibraryRoute } from './sections'
import {
  areLocalizedNamesEqual,
  resolveLocalizedName,
  sanitizeLocalizedNames,
} from '@/utils/localizedName'

const props = withDefaults(
  defineProps<{
    filterDomain?: 'all' | MediaKind
    lockedDomain?: MediaKind
  }>(),
  {
    filterDomain: 'all',
    lockedDomain: undefined,
  },
)

const emit = defineEmits<{
  error: [message: string]
  'update:filterDomain': [value: 'all' | MediaKind]
}>()

const { t, locale } = useI18n()
const router = useRouter()
const authStore = useAuthStore()
const dialogStore = useDialogStore()
const domainStore = useDomainStore()
const eventsStore = useEventsStore()
const snackbarStore = useSnackbarStore()

const effectiveFilterDomain = computed<'all' | MediaKind>(
  () => props.lockedDomain ?? props.filterDomain,
)

const allLibraries = ref<CoreLibraryDto[]>([])
const loading = ref(false)
const scanningId = ref<string | null>(null)
const scanningAll = ref(false)

// Add Library Dialog state
const addDialogOpen = ref(false)
const libKind = ref<MediaKind>(
  props.lockedDomain ??
    (props.filterDomain !== 'all' ? props.filterDomain : domainStore.activeDomain),
)
const libName = ref('')
const libLocalizedNames = ref<Record<string, string>>({})
const libPath = ref('')
const scanNow = ref(true)
const mounting = ref(false)
const dialogError = ref('')

// Rename Library Dialog state
const renameDialogOpen = ref(false)
const renameTarget = ref<CoreLibraryDto | null>(null)
const renameValue = ref('')
const renameLocalizedNames = ref<Record<string, string>>({})
const renaming = ref(false)
const renameError = ref('')

// Library Policy Dialog state (sidecar write-back + NAS auto-discovery + auto-scrape)
const policyDialogOpen = ref(false)
const policyTarget = ref<CoreLibraryDto | null>(null)
const savingPolicy = ref(false)
const policyError = ref('')
const policyWriteSidecar = ref(true)
const policyWatchMode = ref<LibraryWatchMode>('manual')
const policyDebounceSecs = ref('45')
const policyIntervalHours = ref('12')
const policyAutoScrape = ref(false)
const policyAutoFillMissing = ref(true)

const watchModeOptions = computed(() => [
  { value: 'manual', label: t('scraper.libWatchManual') },
  { value: 'realtime', label: t('scraper.libWatchRealtime') },
  { value: 'periodic', label: t('scraper.libWatchPeriodic') },
])

const enabledDomains = computed<MediaKind[]>(() => authStore.enabledModules)

const domainSelectOptions = computed(() =>
  enabledDomains.value.map((k) => ({
    value: k,
    label: t(`app.domains.${k}`),
  })),
)

const enabledLibraries = computed(() =>
  allLibraries.value.filter((l) => authStore.hasModule(l.media_kind)),
)

const countsByDomain = computed<Record<MediaKind, number>>(() => {
  const counts: Record<MediaKind, number> = { book: 0, comic: 0, music: 0, video: 0 }
  for (const lib of enabledLibraries.value) {
    counts[lib.media_kind] = (counts[lib.media_kind] ?? 0) + 1
  }
  return counts
})

const filteredLibraries = computed(() => {
  if (effectiveFilterDomain.value === 'all') return enabledLibraries.value
  return enabledLibraries.value.filter((l) => l.media_kind === effectiveFilterDomain.value)
})

const hasLocalMountInView = computed(() =>
  filteredLibraries.value.some((lib) => lib.kind.type === 'local_mount'),
)
function displayLibraryName(lib: CoreLibraryDto): string {
  return resolveLocalizedName(lib.name, lib.localized_names, String(locale.value))
}

async function refreshAdminLibraries(): Promise<void> {
  if (!authStore.isAdmin) return
  loading.value = true
  try {
    allLibraries.value = await api.listLibraries()
  } finally {
    loading.value = false
  }
}

onMounted(() => {
  if (!authStore.isAdmin) return
  void refreshAdminLibraries().catch((err) => {
    emit('error', err instanceof Error ? err.message : String(err))
  })
})

watch(
  () => [
    eventsStore.domainRefreshTick.book,
    eventsStore.domainRefreshTick.comic,
    eventsStore.domainRefreshTick.music,
    eventsStore.domainRefreshTick.video,
  ],
  () => {
    if (!authStore.isAdmin) return
    void refreshAdminLibraries().catch(() => {})
  },
)

watch(
  () => props.lockedDomain,
  (next) => {
    if (next) {
      libKind.value = next
    }
  },
)

function inferNameFromPath(pathStr: string): string {
  const clean = pathStr.trim().replace(/[\\/]+$/, '')
  if (!clean) return ''
  const parts = clean.split(/[\\/]/).filter(Boolean)
  return parts[parts.length - 1] ?? ''
}

function openAddDialog(): void {
  dialogError.value = ''
  libKind.value =
    props.lockedDomain ??
    (props.filterDomain !== 'all'
      ? props.filterDomain
      : authStore.hasModule(domainStore.activeDomain)
        ? domainStore.activeDomain
        : (enabledDomains.value[0] ?? 'book'))
  libName.value = ''
  libLocalizedNames.value = {}
  libPath.value = ''
  scanNow.value = true
  addDialogOpen.value = true
}

async function handleMountLibrary(): Promise<void> {
  dialogError.value = ''
  emit('error', '')
  const trimmedPath = libPath.value.trim()
  const cleanedLocalized = sanitizeLocalizedNames(libLocalizedNames.value)
  const localizedFallback =
    cleanedLocalized[String(locale.value)] ?? Object.values(cleanedLocalized)[0] ?? ''
  const resolvedName = libName.value.trim() || localizedFallback || inferNameFromPath(trimmedPath)
  if (!trimmedPath || !resolvedName) {
    dialogError.value = t('admin.libraryPathPlaceholder')
    return
  }
  mounting.value = true
  try {
    const created = await api.createLibrary({
      name: resolvedName,
      media_kind: libKind.value,
      root_path: trimmedPath,
      localized_names: cleanedLocalized,
    })
    if (scanNow.value) {
      await api.scanLibrary(created.id)
    }
    addDialogOpen.value = false
    libName.value = ''
    libLocalizedNames.value = {}
    libPath.value = ''
    eventsStore.bumpDomain(created.media_kind)
    invalidateSwr(`explore:sources:${created.media_kind}`)
    await refreshAdminLibraries()
    snackbarStore.show(t('settings.libraryMountedMsg', { name: displayLibraryName(created) }))
  } catch (err) {
    dialogError.value = err instanceof Error ? err.message : String(err)
  } finally {
    mounting.value = false
  }
}

async function handleRescan(lib: CoreLibraryDto): Promise<void> {
  emit('error', '')
  scanningId.value = lib.id
  try {
    await Promise.all([
      (async () => {
        await api.scanLibrary(lib.id)
        eventsStore.bumpDomain(lib.media_kind)
        await refreshAdminLibraries()
      })(),
      new Promise((resolve) => setTimeout(resolve, 450)),
    ])
  } catch (err) {
    emit('error', err instanceof Error ? err.message : String(err))
  } finally {
    scanningId.value = null
  }
}

async function handleScanAll(): Promise<void> {
  emit('error', '')
  scanningAll.value = true
  try {
    const targets = filteredLibraries.value.filter(
      (lib) => lib.kind.type === 'local_mount' && lib.scan_status.state !== 'scanning',
    )
    const [results] = await Promise.all([
      Promise.allSettled(
        targets.map(async (lib) => {
          await api.scanLibrary(lib.id)
          eventsStore.bumpDomain(lib.media_kind)
        }),
      ),
      new Promise((resolve) => setTimeout(resolve, 450)),
    ])
    const firstErr = results.find((r): r is PromiseRejectedResult => r.status === 'rejected')
    if (firstErr) {
      emit(
        'error',
        firstErr.reason instanceof Error ? firstErr.reason.message : String(firstErr.reason),
      )
    }
    await refreshAdminLibraries()
  } catch (err) {
    emit('error', err instanceof Error ? err.message : String(err))
  } finally {
    scanningAll.value = false
  }
}

function openPolicyDialog(lib: CoreLibraryDto): void {
  const s = lib.settings
  policyTarget.value = lib
  policyWriteSidecar.value = s ? s.write_sidecar_on_scrape : true
  policyWatchMode.value = s?.watch_mode ?? 'manual'
  policyDebounceSecs.value = String(s?.watch_debounce_secs ?? 45)
  policyIntervalHours.value = String(s?.scan_interval_hours ?? 12)
  policyAutoScrape.value = s?.auto_scrape_on_scan ?? false
  policyAutoFillMissing.value = s ? s.only_fill_missing_on_auto_scrape : true
  policyError.value = ''
  policyDialogOpen.value = true
}

async function handleSavePolicy(): Promise<void> {
  const target = policyTarget.value
  if (!target || savingPolicy.value) return
  savingPolicy.value = true
  policyError.value = ''
  try {
    const debounce = Math.max(5, Math.min(300, Number.parseInt(policyDebounceSecs.value, 10) || 45))
    const interval = Math.max(1, Math.min(168, Number.parseInt(policyIntervalHours.value, 10) || 12))
    const settings: CoreLibrarySettingsDto = {
      write_sidecar_on_scrape: policyWriteSidecar.value,
      watch_mode: target.kind.type === 'local_mount' ? policyWatchMode.value : 'manual',
      watch_debounce_secs: debounce,
      scan_interval_hours: interval,
      auto_scrape_on_scan: target.kind.type === 'local_mount' ? policyAutoScrape.value : false,
      only_fill_missing_on_auto_scrape: policyAutoFillMissing.value,
    }
    const updated = await api.updateLibrary(target.id, { settings })
    policyDialogOpen.value = false
    policyTarget.value = null
    await refreshAdminLibraries()
    snackbarStore.show(t('scraper.libPolicySavedToast', { name: displayLibraryName(updated) }))
  } catch (err) {
    policyError.value = err instanceof Error ? err.message : String(err)
  } finally {
    savingPolicy.value = false
  }
}

function openRenameDialog(lib: CoreLibraryDto): void {
  renameTarget.value = lib
  renameValue.value = lib.name
  renameLocalizedNames.value = { ...(lib.localized_names ?? {}) }
  renameError.value = ''
  renameDialogOpen.value = true
}

async function handleRenameLibrary(): Promise<void> {
  const target = renameTarget.value
  if (!target || renaming.value) return
  renameError.value = ''
  emit('error', '')
  const trimmed = renameValue.value.trim()
  const cleanedLocalized = sanitizeLocalizedNames(renameLocalizedNames.value)
  if (!trimmed) {
    renameError.value = t('admin.libraryNamePlaceholder')
    return
  }
  const nameUnchanged = trimmed === target.name
  const localizedUnchanged = areLocalizedNamesEqual(cleanedLocalized, target.localized_names)
  if (nameUnchanged && localizedUnchanged) {
    renameDialogOpen.value = false
    return
  }
  renaming.value = true
  try {
    const updated = await api.updateLibrary(target.id, {
      name: trimmed,
      localized_names: cleanedLocalized,
    })
    renameDialogOpen.value = false
    renameTarget.value = null
    eventsStore.bumpDomain(updated.media_kind)
    invalidateSwr(`explore:sources:${updated.media_kind}`)
    await refreshAdminLibraries()
    snackbarStore.show(t('admin.libraryRenamedMsg', { name: displayLibraryName(updated) }))
  } catch (err) {
    renameError.value = err instanceof Error ? err.message : String(err)
  } finally {
    renaming.value = false
  }
}

async function handleDeleteLibrary(lib: CoreLibraryDto): Promise<void> {
  const confirmed = await dialogStore.confirm({
    title: t('admin.deleteLibrary'),
    message: t('admin.confirmDeleteLibrary', { name: displayLibraryName(lib) }),
    danger: true,
  })
  if (!confirmed) return
  emit('error', '')
  try {
    await api.deleteLibrary(lib.id)
    eventsStore.bumpDomain(lib.media_kind)
    invalidateSwr(`explore:sources:${lib.media_kind}`)
    await refreshAdminLibraries()
  } catch (err) {
    emit('error', err instanceof Error ? err.message : String(err))
  }
}

function openLibraryInDomain(lib: CoreLibraryDto): void {
  void router.push(resolveLibraryRoute(router, lib.media_kind, { library: lib.id }))
}

function formatCompactScanBadge(lib: CoreLibraryDto): string {
  const s = lib.scan_status
  if (s.state === 'scanning') {
    if (s.total && s.total > 0) {
      const pct = Math.min(100, Math.round((s.scanned / s.total) * 100))
      return `${pct}%`
    }
    return `${s.scanned}…`
  }
  if (s.state === 'failed') {
    return t('transfers.statusFailed')
  }
  return ''
}

function formatScanTooltip(lib: CoreLibraryDto): string {
  const s = lib.scan_status
  if (s.state === 'failed') {
    return t('admin.scanFailed', { message: localizeApiErrorMessage(s.message) })
  }
  if (s.state === 'scanning') {
    return s.total && s.total > 0
      ? t('admin.scanningWithTotal', {
          scanned: s.scanned,
          total: s.total,
          pct: Math.min(100, Math.round((s.scanned / s.total) * 100)),
        })
      : t('admin.scanning', { scanned: s.scanned })
  }
  return ''
}
</script>

<template><!-- Admin-only Gate --><Card v-if="!authStore.isAdmin" class="p-6 py-14 text-center"><div
      class="mx-auto mb-3 flex h-12 w-12 items-center justify-center rounded-lg bg-muted text-muted-foreground"
    >
      <LuLock class="h-5 w-5" />
    </div><p class="text-base font-semibold text-foreground">
      {{ t('settings.librariesAdminOnly') }}
    </p></Card><div v-else class="flex flex-col gap-3">
    <!-- Filter Chips + Compact Single-Line Action Bar --><div class="flex items-center justify-between gap-2">
      <div
        v-if="!lockedDomain"
        class="no-scrollbar flex min-w-0 flex-1 flex-nowrap items-center gap-1.5 overflow-x-auto overflow-y-hidden py-0.5"
      >
        <Button size="xs" :variant="(effectiveFilterDomain === 'all') ? 'default' : 'outline'" @click="emit('update:filterDomain', 'all')" class="h-7 rounded-md text-xs"><span>{{ `${t('admin.libraryFilterAll')} (${enabledLibraries.length})` }}</span></Button><Button size="xs" :variant="(effectiveFilterDomain === kind) ? 'default' : 'outline'" v-for="kind in enabledDomains" :key="kind" @click="emit('update:filterDomain', effectiveFilterDomain === kind ? 'all' : kind)" class="h-7 rounded-md text-xs"><component :is="DOMAIN_ICONS[kind]" class="size-3.5 shrink-0" aria-hidden="true" /><span>{{ `${t(`app.domains.${kind}`)} (${countsByDomain[kind]})` }}</span></Button>
      </div><div v-else class="flex-1" /><div class="flex shrink-0 items-center gap-1.5">
        <RefreshButton :action="refreshAdminLibraries" /><Button variant="outline" size="sm" v-if="hasLocalMountInView" :loading="scanningAll" @click="handleScanAll"><component :is="LuRefreshCw" v-if="!(scanningAll)" class="size-4 shrink-0" aria-hidden="true" />{{ t('admin.scanAllBtn') }}</Button><Button size="sm" @click="openAddDialog"><component :is="LuPlus" class="size-4 shrink-0" aria-hidden="true" />{{ t('settings.addLibraryBtn') }}</Button>
      </div>
    </div><!-- Compact Single-Line Library List --><Card class="p-0 overflow-hidden"><MdEmptyState
        v-if="filteredLibraries.length === 0 && !loading"
        compact
        :icon="LuLibrary"
        :title="t('settings.librariesEmptyTitle')"
        :description="t('admin.mountLibraryDesc')"
      >
        <template #action>
          <Button size="sm" @click="openAddDialog"><component :is="LuPlus" class="size-4 shrink-0" aria-hidden="true" />{{ t('settings.addLibraryBtn') }}</Button>
        </template>
      </MdEmptyState><ul v-else class="divide-y divide-border/6">
        <li
          v-for="lib in filteredLibraries"
          :key="lib.id"
          class="flex h-12 items-center justify-between gap-2.5 px-4 transition-colors hover:bg-muted"
        >
          <div class="flex min-w-0 flex-1 items-center gap-2">
            <component
              :is="lockedDomain ? LuFolderOpen : DOMAIN_ICONS[lib.media_kind]"
              class="h-4 w-4 shrink-0 text-primary"
              aria-hidden="true"
            /><button
              type="button"
              :title="
                lib.kind.type === 'local_mount'
                  ? `${lib.name} (${lib.kind.root_path})`
                  : lib.name
              "
              class="text-sm min-w-0 cursor-pointer truncate text-left font-medium text-foreground transition-colors hover:text-primary"
              @click="openLibraryInDomain(lib)"
            >
              {{ displayLibraryName(lib) }}
            </button><span class="text-[11px] font-medium shrink-0 tabular-nums text-muted-foreground">
              {{ t('admin.itemsCountBadge', { count: lib.item_count }) }}
            </span><span
              v-if="lib.settings?.watch_mode === 'realtime'"
              class="hidden sm:inline-flex text-[10px] font-medium shrink-0 rounded-full bg-primary/10 px-2 py-0.5 text-primary"
            >
              {{ t('scraper.badgeWatchRealtime', { secs: lib.settings.watch_debounce_secs }) }}
            </span><span
              v-else-if="lib.settings?.watch_mode === 'periodic'"
              class="hidden sm:inline-flex text-[10px] font-medium shrink-0 rounded-full bg-primary/10 px-2 py-0.5 text-primary"
            >
              {{ t('scraper.badgeWatchPeriodic', { hours: lib.settings.scan_interval_hours }) }}
            </span><span
              v-if="lib.settings?.auto_scrape_on_scan"
              class="hidden md:inline-flex text-[10px] font-medium shrink-0 rounded-full bg-emerald-500/15 px-2 py-0.5 text-emerald-700 dark:text-emerald-300"
            >
              {{ t('scraper.badgeAutoScrape') }}
            </span><span
              v-if="lib.scan_status.state === 'scanning' || lib.scan_status.state === 'failed'"
              :title="formatScanTooltip(lib)"
              class="text-[11px] font-medium shrink-0 rounded-full px-2 py-0.5 tabular-nums"
              :class="lib.scan_status.state === 'failed' ? 'bg-destructive/15 text-destructive' : 'bg-primary text-primary-foreground'"
            >
              {{ formatCompactScanBadge(lib) }}
            </span>
          </div><div class="flex shrink-0 items-center gap-0.5">
            <Button variant="ghost" size="icon-sm" :title="t('admin.rescanBtn')" v-if="lib.kind.type === 'local_mount'" :loading="scanningId === lib.id || lib.scan_status.state === 'scanning'" :aria-label="t('admin.rescanBtn')" @click="handleRescan(lib)"><component :is="LuRefreshCw" v-if="!(scanningId === lib.id || lib.scan_status.state === 'scanning')" class="size-4" aria-hidden="true" /></Button><Button variant="ghost" size="icon-sm" :title="t('scraper.libPolicyBtn')" :aria-label="t('scraper.libPolicyBtn')" @click="openPolicyDialog(lib)"><component :is="LuSlidersHorizontal" class="size-4" aria-hidden="true" /></Button><Button variant="ghost" size="icon-sm" :title="t('admin.renameLibrary')" :aria-label="t('admin.renameLibrary')" @click="openRenameDialog(lib)"><component :is="LuPencil" class="size-4" aria-hidden="true" /></Button><Button variant="ghost" size="icon-sm" :title="t('admin.deleteLibrary')" v-if="lib.kind.type === 'local_mount'" :aria-label="t('admin.deleteLibrary')" @click="handleDeleteLibrary(lib)" class="hover:text-destructive"><component :is="LuTrash2" class="size-4" aria-hidden="true" /></Button>
          </div>
        </li>
      </ul></Card><!-- Add Library Dialog --><Dialog :open="addDialogOpen" @update:open="(v: boolean) => { if (!v) { !mounting && (addDialogOpen = false) } }"><DialogContent class="flex flex-col sm:max-w-sm"><DialogHeader class="flex-row items-start justify-between gap-3 pr-8"><div class="flex min-w-0 flex-col gap-1"><DialogTitle class="flex items-center gap-2"><LuLibrary class="h-5 w-5" /><span>{{ t('admin.mountLibraryTitle') }}</span></DialogTitle><DialogDescription>{{ t('admin.mountLibraryDesc') }}</DialogDescription></div></DialogHeader><form id="settings-add-library-form" class="flex flex-col gap-4 py-1" @submit.prevent="handleMountLibrary">
        <div
          v-if="dialogError"
          role="alert"
          class="text-xs rounded-md bg-destructive/15 px-3.5 py-2.5 text-destructive"
        >
          {{ dialogError }}
        </div><div v-if="!lockedDomain">
          <label class="text-xs font-medium mb-1.5 block text-muted-foreground">
            {{ t('admin.libraryKind') }}
          </label><SimpleSelect :model-value="libKind" :options="domainSelectOptions" :disabled="mounting" @update:model-value="libKind = $event as MediaKind" />
        </div><FormField v-model="libPath" required :disabled="mounting" :label="t('admin.libraryPath')" :placeholder="t('admin.libraryPathPlaceholder')" /><FormField :hint="t('settings.libraryNameAutoHint')" v-model="libName" :disabled="mounting" :label="t('admin.libraryName')" :placeholder="inferNameFromPath(libPath) || t('admin.libraryNamePlaceholder')" /><LocalizedNamesFields v-model="libLocalizedNames" :disabled="mounting" id-prefix="mount-library-localized" /><div class="rounded-md bg-muted px-4 py-2.5">
          <label class="inline-flex cursor-pointer items-center gap-2.5 text-sm font-medium text-foreground"><Switch v-model="scanNow" :disabled="mounting" /><span>{{ t('admin.scanAfterMountLabel') }}</span></label>
        </div>
      </form><DialogFooter><Button variant="ghost" :disabled="mounting" @click="addDialogOpen = false">{{ t('common.cancel') }}</Button><Button type="submit" form="settings-add-library-form" :loading="mounting" :disabled="!libPath.trim()"><component :is="LuLibrary" v-if="!(mounting)" class="size-4 shrink-0" aria-hidden="true" />{{ scanNow ? t('admin.mountAndScanBtn') : t('admin.mountOnlyBtn') }}</Button></DialogFooter></DialogContent></Dialog><!-- Rename Library Dialog --><Dialog :open="renameDialogOpen" @update:open="(v: boolean) => { if (!v) { !renaming && (renameDialogOpen = false) } }"><DialogContent class="flex flex-col sm:max-w-sm"><DialogHeader class="flex-row items-start justify-between gap-3 pr-8"><div class="flex min-w-0 flex-col gap-1"><DialogTitle class="flex items-center gap-2"><LuPencil class="h-5 w-5" /><span>{{ t('admin.renameLibraryTitle') }}</span></DialogTitle><DialogDescription>{{ t('admin.renameLibraryDesc') }}</DialogDescription></div></DialogHeader><form
        id="settings-rename-library-form"
        class="flex flex-col gap-4 py-1"
        @submit.prevent="handleRenameLibrary"
      >
        <div
          v-if="renameError"
          role="alert"
          class="text-xs rounded-md bg-destructive/15 px-3.5 py-2.5 text-destructive"
        >
          {{ renameError }}
        </div><p
          v-if="renameTarget?.kind.type === 'local_mount'"
          class="text-xs truncate rounded-md bg-muted px-3.5 py-2 font-mono text-muted-foreground"
          :title="renameTarget.kind.root_path"
        >
          {{ renameTarget.kind.root_path }}
        </p><FormField v-model="renameValue" required autofocus :maxlength="128" :disabled="renaming" :label="t('admin.libraryName')" :placeholder="t('admin.libraryNamePlaceholder')" /><LocalizedNamesFields v-model="renameLocalizedNames" :disabled="renaming" id-prefix="rename-library-localized" />
      </form><DialogFooter><Button variant="ghost" :disabled="renaming" @click="renameDialogOpen = false">{{ t('common.cancel') }}</Button><Button type="submit" form="settings-rename-library-form" :loading="renaming" :disabled="!renameValue.trim()">{{ t('common.save') }}</Button></DialogFooter></DialogContent></Dialog><!-- Library Scrape & NAS Discovery Policy Dialog --><Dialog :open="policyDialogOpen" @update:open="(v: boolean) => { if (!v && !savingPolicy) policyDialogOpen = false }"><DialogContent class="flex flex-col sm:max-w-md"><DialogHeader class="pr-8"><DialogTitle class="flex items-center gap-2"><LuSlidersHorizontal class="h-5 w-5 text-primary" /><span class="truncate">{{ t('scraper.libPolicyTitle', { name: policyTarget?.name ?? '' }) }}</span></DialogTitle></DialogHeader><form id="settings-library-policy-form" class="flex flex-col gap-4 py-1" @submit.prevent="handleSavePolicy"><div v-if="policyError" role="alert" class="rounded-md bg-destructive/15 px-3.5 py-2 text-xs text-destructive">{{ policyError }}</div><div class="rounded-md bg-muted/60 p-3 space-y-1"><label class="inline-flex cursor-pointer items-center gap-2.5 text-sm font-medium text-foreground"><Switch v-model="policyWriteSidecar" :disabled="savingPolicy" /><span>{{ t('scraper.libWriteSidecarLabel') }}</span></label><p class="text-xs text-muted-foreground pl-11">{{ t('scraper.libWriteSidecarHint') }}</p></div><template v-if="policyTarget?.kind.type === 'local_mount'"><div><label class="mb-1.5 block text-xs font-medium text-muted-foreground">{{ t('scraper.libWatchModeLabel') }}</label><SimpleSelect :model-value="policyWatchMode" :options="watchModeOptions" :disabled="savingPolicy" @update:model-value="policyWatchMode = $event as LibraryWatchMode" /></div><FormField v-if="policyWatchMode === 'realtime'" v-model="policyDebounceSecs" type="number" :disabled="savingPolicy" :label="t('scraper.libDebounceLabel')" :hint="t('scraper.libDebounceHint')" /><FormField v-if="policyWatchMode === 'periodic'" v-model="policyIntervalHours" type="number" :disabled="savingPolicy" :label="t('scraper.libIntervalLabel')" /><div class="rounded-md bg-muted/60 p-3 space-y-2.5"><div class="space-y-1"><label class="inline-flex cursor-pointer items-center gap-2.5 text-sm font-medium text-foreground"><Switch v-model="policyAutoScrape" :disabled="savingPolicy" /><span>{{ t('scraper.libAutoScrapeLabel') }}</span></label><p class="text-xs text-muted-foreground pl-11">{{ t('scraper.libAutoScrapeHint') }}</p></div><label v-if="policyAutoScrape" class="inline-flex cursor-pointer items-center gap-2.5 text-xs font-medium text-foreground pl-1"><Switch v-model="policyAutoFillMissing" :disabled="savingPolicy" /><span>{{ t('scraper.libAutoFillMissingLabel') }}</span></label></div></template></form><DialogFooter><Button variant="ghost" :disabled="savingPolicy" @click="policyDialogOpen = false">{{ t('common.cancel') }}</Button><Button type="submit" form="settings-library-policy-form" :loading="savingPolicy">{{ t('common.save') }}</Button></DialogFooter></DialogContent></Dialog>
  </div></template>
