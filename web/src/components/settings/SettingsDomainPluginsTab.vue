<script setup lang="ts">
import {
  computed,
  defineAsyncComponent,
  onMounted,
  ref,
  watch,
  type Component,
} from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import {
  LuArrowDown,
  LuArrowDownToLine,
  LuArrowUp,
  LuArrowUpToLine,
  LuDownload,
  LuFlaskConical,
  LuKeyRound,
  LuPencil,
  LuPower,
  LuTrash2,
} from 'vue-icons-plus/lu'
import ExplorePluginHubSection from '@/components/explore/ExplorePluginHubSection.vue'
import OnlineSourceLoginModal from '@/components/online-sources/OnlineSourceLoginModal.vue'
import {
  extractApiError,
  hasSourceAuthOrSettings,
  type OnlineSourceSummaryDto,
} from '@/components/online-sources/types'
import {
  ActionBottomSheet,
  Skeleton,
  type ActionSheetItem,
} from '@/components/ui'
import { clearOnlineBrowseSnapshot } from '@/composables/useBrowseSessionCache'
import { useDelayedLoading } from '@/composables/useDelayedLoading'
import { getDomainPlugin } from '@/sources'
import { useDialogStore } from '@/stores/dialog'
import { useSnackbarStore } from '@/stores/snackbar'
import type { MediaKind } from '@/types/api'

const props = defineProps<{
  domain: MediaKind
}>()

const emit = defineEmits<{
  error: [message: string]
}>()

const asyncEditSheetCache = new Map<MediaKind, Component>()
const asyncDebugSheetCache = new Map<MediaKind, Component>()

const { t } = useI18n()
const router = useRouter()
const dialogStore = useDialogStore()
const snackbar = useSnackbarStore()

const domainLabel = computed(() => t(`onlineSources.domainLabel.${props.domain}`))
const activePlugin = computed(() => getDomainPlugin(props.domain))
const activeAdapter = computed(() => activePlugin.value.onlineSources.getAdapter())
const hasStoreSupport = computed(
  () =>
    typeof activeAdapter.value.fetchRepoCatalog === 'function' &&
    typeof activeAdapter.value.installRepoPlugins === 'function',
)

function getAsyncEditSheet(kind: MediaKind): Component {
  let cached = asyncEditSheetCache.get(kind)
  if (!cached) {
    cached = defineAsyncComponent(getDomainPlugin(kind).onlineSources.loadEditSheet)
    asyncEditSheetCache.set(kind, cached)
  }
  return cached
}

function getAsyncDebugSheet(kind: MediaKind): Component {
  let cached = asyncDebugSheetCache.get(kind)
  if (!cached) {
    cached = defineAsyncComponent(getDomainPlugin(kind).onlineSources.loadDebugSheet)
    asyncDebugSheetCache.set(kind, cached)
  }
  return cached
}

const activeEditSheet = computed(() => getAsyncEditSheet(props.domain))
const activeDebugSheet = computed(() => getAsyncDebugSheet(props.domain))

const loading = ref(false)
const showSkeleton = useDelayedLoading(loading)
const sources = ref<OnlineSourceSummaryDto[]>([])
const busySourceId = ref<string | null>(null)
const reorderMode = ref(false)

const actionSheetSource = ref<OnlineSourceSummaryDto | null>(null)
const loginModalSource = ref<OnlineSourceSummaryDto | null>(null)
const editSheetSource = ref<OnlineSourceSummaryDto | null>(null)
const debugSheetSource = ref<OnlineSourceSummaryDto | null>(null)

const pluginHubRef = ref<InstanceType<typeof ExplorePluginHubSection> | null>(null)

let loadSeq = 0

async function loadSources(): Promise<void> {
  const seq = ++loadSeq
  emit('error', '')
  loading.value = true
  try {
    const list = await activeAdapter.value.listSources()
    if (seq !== loadSeq) return
    sources.value = list
  } catch (err) {
    if (seq !== loadSeq) return
    emit('error', extractApiError(err))
  } finally {
    if (seq === loadSeq) {
      loading.value = false
    }
  }
}

function handleEnterPlugin(sourceId: string | null): void {
  const query = sourceId ? { scope: 'online', source: sourceId } : { scope: 'online', all: '1' }
  void router.push({ path: `/${props.domain}/explore`, query })
}

function openPluginQuickSettings(src: OnlineSourceSummaryDto): void {
  if (hasSourceAuthOrSettings(src)) {
    loginModalSource.value = src
  } else {
    editSheetSource.value = src
  }
}

function openStoreSection(): void {
  void router.push(`/${props.domain}/settings/store`)
}

async function handleToggleSourceEnabled(
  src: OnlineSourceSummaryDto,
  enabled: boolean,
): Promise<void> {
  if (busySourceId.value) return
  busySourceId.value = src.id
  try {
    const updated = await activeAdapter.value.updateSource(src.id, { enabled })
    sources.value = sources.value.map((item) => (item.id === updated.id ? updated : item))
  } catch (err) {
    snackbar.show({ message: extractApiError(err), tone: 'error' })
  } finally {
    busySourceId.value = null
  }
}

async function persistOrderFallback(
  nextList: OnlineSourceSummaryDto[],
  prevList: OnlineSourceSummaryDto[],
): Promise<void> {
  sources.value = nextList
  try {
    const saved = await activeAdapter.value.reorderSources(nextList.map((s) => s.id))
    if (Array.isArray(saved) && saved.length > 0) {
      sources.value = saved
    }
  } catch (err) {
    sources.value = prevList
    snackbar.show({ message: extractApiError(err), tone: 'error' })
  }
}

async function handleMoveSource(src: OnlineSourceSummaryDto, delta: -1 | 1): Promise<void> {
  if (pluginHubRef.value) {
    await pluginHubRef.value.moveSource(src, delta)
    return
  }
  const prev = [...sources.value]
  const idx = prev.findIndex((s) => s.id === src.id)
  const targetIdx = idx + delta
  if (idx < 0 || targetIdx < 0 || targetIdx >= prev.length) return
  const next = [...prev]
  const [moved] = next.splice(idx, 1)
  if (!moved) return
  next.splice(targetIdx, 0, moved)
  await persistOrderFallback(next, prev)
}

async function handlePinSource(
  src: OnlineSourceSummaryDto,
  position: 'top' | 'bottom',
): Promise<void> {
  if (pluginHubRef.value) {
    await pluginHubRef.value.pinSource(src, position)
    return
  }
  const prev = [...sources.value]
  const rest = prev.filter((s) => s.id !== src.id)
  const next = position === 'top' ? [src, ...rest] : [...rest, src]
  await persistOrderFallback(next, prev)
}

async function handleDeleteSource(src: OnlineSourceSummaryDto): Promise<void> {
  const confirmed = await dialogStore.confirm({
    title: t('onlineSources.menu.delete'),
    message: t('onlineSources.manager.deleteConfirm', { name: src.name }),
    confirmText: t('onlineSources.menu.delete'),
    danger: true,
  })
  if (!confirmed) return
  busySourceId.value = src.id
  try {
    await activeAdapter.value.deleteSource(src.id)
    sources.value = sources.value.filter((s) => s.id !== src.id)
    snackbar.show(t('common.deleted'))
  } catch (err) {
    snackbar.show({ message: extractApiError(err), tone: 'error' })
  } finally {
    busySourceId.value = null
  }
}

function handleSourceUpdated(updated: OnlineSourceSummaryDto): void {
  sources.value = sources.value.map((s) => (s.id === updated.id ? updated : s))
  if (loginModalSource.value?.id === updated.id) {
    loginModalSource.value = updated
  }
  clearOnlineBrowseSnapshot(props.domain)
}

function handleSavedAndDebug(src: OnlineSourceSummaryDto): void {
  editSheetSource.value = null
  debugSheetSource.value = src
  void loadSources()
}

const actionSheetItems = computed<ActionSheetItem[]>(() => {
  const src = actionSheetSource.value
  if (!src) return []
  const srcIndex = sources.value.findIndex((item) => item.id === src.id)
  const totalSources = sources.value.length
  const canMoveUp = srcIndex > 0
  const canMoveDown = srcIndex >= 0 && srcIndex < totalSources - 1
  const items: ActionSheetItem[] = []
  if (hasSourceAuthOrSettings(src)) {
    items.push({
      id: 'login',
      label: t('onlineSources.menu.login'),
      icon: LuKeyRound,
      onSelect: () => {
        loginModalSource.value = src
      },
    })
  }
  items.push(
    {
      id: 'toggle-enabled',
      label: src.enabled
        ? t('onlineSources.toolbar.disableBtn')
        : t('onlineSources.toolbar.enableBtn'),
      icon: LuPower,
      onSelect: () => void handleToggleSourceEnabled(src, !src.enabled),
    },
    {
      id: 'edit',
      label: t('onlineSources.menu.edit'),
      icon: LuPencil,
      onSelect: () => {
        editSheetSource.value = src
      },
    },
    {
      id: 'debug',
      label: t('onlineSources.menu.debug'),
      icon: LuFlaskConical,
      onSelect: () => {
        debugSheetSource.value = src
      },
    },
  )
  if (totalSources > 1) {
    let addedDivider = false
    if (canMoveUp) {
      items.push({
        id: 'move-up',
        label: t('onlineSources.menu.moveUp'),
        icon: LuArrowUp,
        dividerBefore: !addedDivider,
        onSelect: () => void handleMoveSource(src, -1),
      })
      addedDivider = true
    }
    if (canMoveDown) {
      items.push({
        id: 'move-down',
        label: t('onlineSources.menu.moveDown'),
        icon: LuArrowDown,
        dividerBefore: !addedDivider,
        onSelect: () => void handleMoveSource(src, 1),
      })
      addedDivider = true
    }
    if (canMoveUp) {
      items.push({
        id: 'pin-top',
        label: t('onlineSources.menu.pinTop'),
        icon: LuArrowUpToLine,
        dividerBefore: !addedDivider,
        onSelect: () => void handlePinSource(src, 'top'),
      })
      addedDivider = true
    }
    if (canMoveDown) {
      items.push({
        id: 'pin-bottom',
        label: t('onlineSources.menu.pinBottom'),
        icon: LuArrowDownToLine,
        dividerBefore: !addedDivider,
        onSelect: () => void handlePinSource(src, 'bottom'),
      })
    }
  }
  items.push(
    {
      id: 'export',
      label: t('onlineSources.menu.exportJs'),
      icon: LuDownload,
      href: activeAdapter.value.exportSourceUrl(src.id),
      download: `${src.name}.js`,
    },
    {
      id: 'delete',
      label: t('onlineSources.menu.delete'),
      icon: LuTrash2,
      destructive: true,
      dividerBefore: true,
      onSelect: () => void handleDeleteSource(src),
    },
  )
  return items
})

watch(
  () => props.domain,
  () => {
    reorderMode.value = false
    actionSheetSource.value = null
    loginModalSource.value = null
    editSheetSource.value = null
    debugSheetSource.value = null
    void loadSources()
  },
)

onMounted(() => {
  void loadSources()
})
</script>

<template>
  <div class="space-y-4">
    <div v-if="showSkeleton && sources.length === 0" class="space-y-2.5">
      <Skeleton v-for="i in 4" :key="`plug-sk-${i}`" class="h-[52px] w-full rounded-lg" />
    </div>

    <ExplorePluginHubSection
      v-else
      ref="pluginHubRef"
      v-model:reorder-mode="reorderMode"
      :sources="sources"
      :adapter="activeAdapter"
      :busy-source-id="busySourceId"
      :has-store-support="hasStoreSupport"
      @update:sources="sources = $event"
      @reload-sources="loadSources"
      @enter-plugin="handleEnterPlugin"
      @open-quick-settings="openPluginQuickSettings"
      @open-more="actionSheetSource = $event"
      @open-store="openStoreSection"
    />

    <ActionBottomSheet
      v-if="actionSheetSource !== null"
      :open="actionSheetSource !== null"
      :title="actionSheetSource?.name || ''"
      :subtitle="actionSheetSource?.group_name || domainLabel"
      :items="actionSheetItems"
      @close="actionSheetSource = null"
    />

    <OnlineSourceLoginModal
      :open="loginModalSource !== null"
      :domain-label="domainLabel"
      :source="loginModalSource"
      :run-plugin-auth="activeAdapter.runPluginAuth"
      :update-plugin-settings="activeAdapter.updatePluginSettings"
      :build-proxy-image-url="activeAdapter.buildProxyImageUrl"
      @close="loginModalSource = null"
      @updated="handleSourceUpdated"
    />

    <component
      :is="activeEditSheet"
      :open="editSheetSource !== null"
      :source="editSheetSource"
      @close="editSheetSource = null"
      @saved="loadSources"
      @saved-and-debug="handleSavedAndDebug"
    />

    <component
      :is="activeDebugSheet"
      :open="debugSheetSource !== null"
      :source="debugSheetSource"
      @close="debugSheetSource = null"
      @tested="loadSources"
    />
  </div>
</template>
