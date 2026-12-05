<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuArrowDown,
  LuArrowDownToLine,
  LuArrowUp,
  LuArrowUpToLine,
  LuGlobe,
  LuKeyRound,
  LuPower,
  LuSlidersHorizontal,
  LuStore,
  LuTrash2,
} from 'vue-icons-plus/lu'
import type { RemoteSourceSummaryDto } from '@/api/appHost'
import OnlineSourceStorePanel from '@/components/online-sources/OnlineSourceStorePanel.vue'
import {
  extractApiError,
  hasSourceAuthOrSettings,
  type OnlineSourceManagerAdapter,
  type OnlineSourceSummaryDto,
} from '@/components/online-sources/types'
import { ActionBottomSheet, Skeleton, type ActionSheetItem } from '@/components/ui'
import { useAppClientStore } from '@/stores/appServers'
import { useDialogStore } from '@/stores/dialog'
import { useSnackbarStore } from '@/stores/snackbar'
import type { CoreLibraryDto } from '@/types/api'
import ExplorePluginHubSection from './ExplorePluginHubSection.vue'
import ExploreRemoteHubSection from './ExploreRemoteHubSection.vue'

type ExploreHubTab = 'plugins' | 'store'

const props = defineProps<{
  domainLabel: string
  adapter: OnlineSourceManagerAdapter
  onlineSources: readonly OnlineSourceSummaryDto[]
  remoteSources: readonly RemoteSourceSummaryDto[]
  poolLibraries: readonly CoreLibraryDto[]
  remoteProtocol?: 'opds' | 'subsonic' | 'jellyfin' | null
  hasStoreSupport: boolean
  loading: boolean
}>()

const emit = defineEmits<{
  'update:onlineSources': [next: OnlineSourceSummaryDto[]]
  'reload-sources': []
  'enter-plugin': [sourceId: string | null]
  'enter-remote': [sourceId: string | null]
  'enter-pool': [libraryId: string | null]
  'manage-remote': []
  'open-quick-settings': [src: OnlineSourceSummaryDto]
}>()

const { t } = useI18n()
const appClientStore = useAppClientStore()
const dialogStore = useDialogStore()
const snackbar = useSnackbarStore()

const activeHubTab = ref<ExploreHubTab>('plugins')
const reorderMode = ref(false)
const remoteReorderMode = ref(false)
const busySourceId = ref<string | null>(null)
const actionSheetSource = ref<OnlineSourceSummaryDto | null>(null)

const pluginHubRef = ref<InstanceType<typeof ExplorePluginHubSection> | null>(null)
const remoteHubRef = ref<InstanceType<typeof ExploreRemoteHubSection> | null>(null)
const storePanelRef = ref<{ refresh?: () => Promise<void> } | null>(null)

const hasRemoteOrPoolSources = computed(
  () => props.poolLibraries.length > 0 || props.remoteSources.length > 0,
)

function selectHubTab(tab: ExploreHubTab): void {
  if (tab === 'store' && !props.hasStoreSupport) return
  reorderMode.value = false
  remoteReorderMode.value = false
  activeHubTab.value = tab
}

async function handleToggleEnabled(src: OnlineSourceSummaryDto): Promise<void> {
  if (busySourceId.value) return
  busySourceId.value = src.id
  try {
    const updated = await props.adapter.updateSource(src.id, { enabled: !src.enabled })
    emit(
      'update:onlineSources',
      props.onlineSources.map((item) => (item.id === updated.id ? updated : item)),
    )
  } catch (err) {
    snackbar.show({ message: extractApiError(err), tone: 'error' })
  } finally {
    busySourceId.value = null
  }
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
    await props.adapter.deleteSource(src.id)
    emit(
      'update:onlineSources',
      props.onlineSources.filter((item) => item.id !== src.id),
    )
    snackbar.show(t('common.deleted'))
  } catch (err) {
    snackbar.show({ message: extractApiError(err), tone: 'error' })
  } finally {
    busySourceId.value = null
  }
}

const actionSheetItems = computed<ActionSheetItem[]>(() => {
  const src = actionSheetSource.value
  if (!src) return []
  const idx = props.onlineSources.findIndex((s) => s.id === src.id)
  const total = props.onlineSources.length
  const items: ActionSheetItem[] = []

  if (hasSourceAuthOrSettings(src)) {
    items.push({
      id: 'settings',
      label: t('onlineSources.menu.login'),
      icon: LuKeyRound,
      onSelect: () => emit('open-quick-settings', src),
    })
  } else {
    items.push({
      id: 'settings',
      label: t('domainUi.manageSourcesEntry'),
      icon: LuSlidersHorizontal,
      onSelect: () => emit('open-quick-settings', src),
    })
  }

  items.push({
    id: 'toggle',
    label: src.enabled ? t('onlineSources.menu.disable') : t('onlineSources.menu.enable'),
    icon: LuPower,
    onSelect: () => void handleToggleEnabled(src),
  })

  if (idx > 0) {
    items.push({
      id: 'move-up',
      label: t('onlineSources.menu.moveUp'),
      icon: LuArrowUp,
      onSelect: () => void pluginHubRef.value?.moveSource(src, -1),
    })
    items.push({
      id: 'pin-top',
      label: t('onlineSources.menu.pinTop'),
      icon: LuArrowUpToLine,
      onSelect: () => void pluginHubRef.value?.pinSource(src, 'top'),
    })
  }
  if (idx >= 0 && idx < total - 1) {
    items.push({
      id: 'move-down',
      label: t('onlineSources.menu.moveDown'),
      icon: LuArrowDown,
      onSelect: () => void pluginHubRef.value?.moveSource(src, 1),
    })
    items.push({
      id: 'pin-bottom',
      label: t('onlineSources.menu.pinBottom'),
      icon: LuArrowDownToLine,
      onSelect: () => void pluginHubRef.value?.pinSource(src, 'bottom'),
    })
  }

  items.push({
    id: 'delete',
    label: t('onlineSources.menu.delete'),
    icon: LuTrash2,
    destructive: true,
    dividerBefore: true,
    onSelect: () => void handleDeleteSource(src),
  })

  return items
})

async function refresh(): Promise<void> {
  if (activeHubTab.value === 'store') {
    await storePanelRef.value?.refresh?.()
  } else {
    emit('reload-sources')
  }
}

onBeforeUnmount(() => {
  pluginHubRef.value?.cancelDrag()
  remoteHubRef.value?.cancelDrag()
})

defineExpose({ refresh })
</script>

<template>
  <div class="space-y-4">
    <!-- Equal-Width 50% / 50% Plugins & Store Tab Switcher -->
    <div
      role="tablist"
      :aria-label="t('nav.explore')"
      class="grid w-full grid-cols-2 gap-1 rounded-lg bg-muted p-1 select-none"
    >
      <button
        type="button"
        role="tab"
        :aria-selected="activeHubTab === 'plugins'"
        class="inline-flex h-8 cursor-pointer items-center justify-center gap-2 rounded-md text-sm font-medium transition-colors"
        :class="
          activeHubTab === 'plugins'
            ? 'bg-background font-medium text-foreground shadow-2xs'
            : 'text-muted-foreground hover:text-foreground'
        "
        @click="selectHubTab('plugins')"
      >
        <LuGlobe class="h-4 w-4 shrink-0" aria-hidden="true" />
        <span>{{ t('domainUi.exploreTabPlugins') }}</span>
      </button>

      <button
        type="button"
        role="tab"
        :aria-selected="activeHubTab === 'store'"
        :disabled="!hasStoreSupport"
        class="inline-flex h-8 cursor-pointer items-center justify-center gap-2 rounded-md text-sm font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-40"
        :class="
          activeHubTab === 'store'
            ? 'bg-background font-medium text-foreground shadow-2xs'
            : 'text-muted-foreground hover:text-foreground'
        "
        @click="selectHubTab('store')"
      >
        <LuStore class="h-4 w-4 shrink-0" aria-hidden="true" />
        <span>{{ t('domainUi.exploreTabStore') }}</span>
      </button>
    </div>

    <!-- TAB 1: PLUGINS + REMOTE SOURCES -->
    <div v-if="activeHubTab === 'plugins'" class="space-y-5">
      <div
        v-if="loading && onlineSources.length === 0 && !hasRemoteOrPoolSources"
        class="space-y-2.5"
      >
        <Skeleton v-for="i in 4" :key="`hub-sk-${i}`" class="h-[52px] w-full rounded-lg" />
      </div>

      <template v-else>
        <!-- Section 1: Remote Sources & Shared Pool Libraries -->
        <ExploreRemoteHubSection
          v-if="hasRemoteOrPoolSources"
          ref="remoteHubRef"
          :reorder-mode="remoteReorderMode"
          :remote-sources="remoteSources"
          :pool-libraries="poolLibraries"
          :remote-protocol="remoteProtocol ?? undefined"
          :is-standalone-app="appClientStore.isStandaloneApp"
          @update:reorder-mode="
            (v) => {
              remoteReorderMode = v
              if (v) {
                pluginHubRef?.cancelDrag()
                reorderMode = false
              }
            }
          "
          @enter-remote="emit('enter-remote', $event)"
          @enter-pool="emit('enter-pool', $event)"
          @manage-remote="emit('manage-remote')"
        />

        <!-- Section 2: Installed Plugins List & Direct Settings -->
        <ExplorePluginHubSection
          ref="pluginHubRef"
          :reorder-mode="reorderMode"
          :sources="onlineSources"
          :adapter="adapter"
          :busy-source-id="busySourceId"
          :has-store-support="hasStoreSupport"
          @update:reorder-mode="
            (v) => {
              reorderMode = v
              if (v) {
                remoteHubRef?.cancelDrag()
                remoteReorderMode = false
              }
            }
          "
          @update:sources="emit('update:onlineSources', $event)"
          @reload-sources="emit('reload-sources')"
          @enter-plugin="emit('enter-plugin', $event)"
          @open-quick-settings="emit('open-quick-settings', $event)"
          @open-more="actionSheetSource = $event"
          @open-store="selectHubTab('store')"
        />
      </template>
    </div>

    <!-- TAB 2: PLUGIN STORE -->
    <OnlineSourceStorePanel
      v-else-if="hasStoreSupport"
      ref="storePanelRef"
      :domain-label="domainLabel"
      :adapter="adapter"
      :active="activeHubTab === 'store'"
      @installed="emit('reload-sources')"
    />

    <ActionBottomSheet
      v-if="actionSheetSource !== null"
      :open="actionSheetSource !== null"
      :title="actionSheetSource?.name || ''"
      :subtitle="actionSheetSource?.group_name || domainLabel"
      :items="actionSheetItems"
      @close="actionSheetSource = null"
    />
  </div>
</template>
