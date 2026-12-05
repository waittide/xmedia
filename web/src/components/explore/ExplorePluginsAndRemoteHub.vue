<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuArrowDown,
  LuArrowDownToLine,
  LuArrowUp,
  LuArrowUpToLine,
} from 'vue-icons-plus/lu'
import type { RemoteSourceSummaryDto } from '@/api/appHost'
import type {
  OnlineSourceManagerAdapter,
  OnlineSourceSummaryDto,
} from '@/components/online-sources/types'
import { ActionBottomSheet, Skeleton, type ActionSheetItem } from '@/components/ui'
import { useAppClientStore } from '@/stores/appServers'
import type { CoreLibraryDto } from '@/types/api'
import ExplorePluginHubSection from './ExplorePluginHubSection.vue'
import ExploreRemoteHubSection from './ExploreRemoteHubSection.vue'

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
  'update:reordering': [value: boolean]
  'reload-sources': []
  'enter-plugin': [sourceId: string | null]
  'enter-remote': [sourceId: string | null]
  'enter-pool': [libraryId: string | null]
  'open-store': []
  'open-settings': []
}>()

const { t } = useI18n()
const appClientStore = useAppClientStore()

const reorderMode = ref(false)
const remoteReorderMode = ref(false)
const actionSheetSource = ref<OnlineSourceSummaryDto | null>(null)

const pluginHubRef = ref<InstanceType<typeof ExplorePluginHubSection> | null>(null)
const remoteHubRef = ref<InstanceType<typeof ExploreRemoteHubSection> | null>(null)

const enabledOnlineSources = computed(() => props.onlineSources.filter((s) => s.enabled))

const hasRemoteOrPoolSources = computed(
  () => props.poolLibraries.length > 0 || props.remoteSources.length > 0,
)

watch(
  () => reorderMode.value || remoteReorderMode.value,
  (isReordering) => {
    emit('update:reordering', isReordering)
  },
)

const actionSheetItems = computed<ActionSheetItem[]>(() => {
  const src = actionSheetSource.value
  if (!src) return []
  const list = enabledOnlineSources.value
  const idx = list.findIndex((s) => s.id === src.id)
  const total = list.length
  const items: ActionSheetItem[] = []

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

  return items
})

function resetReorderState(): void {
  pluginHubRef.value?.cancelDrag()
  remoteHubRef.value?.cancelDrag()
  reorderMode.value = false
  remoteReorderMode.value = false
  actionSheetSource.value = null
}

onBeforeUnmount(() => {
  pluginHubRef.value?.cancelDrag()
  remoteHubRef.value?.cancelDrag()
})

defineExpose({ resetReorderState })
</script>

<template>
  <div class="space-y-5">
    <div
      v-if="loading && enabledOnlineSources.length === 0 && !hasRemoteOrPoolSources"
      class="space-y-2.5"
    >
      <Skeleton v-for="i in 4" :key="`hub-sk-${i}`" class="h-[52px] w-full rounded-lg" />
    </div>

    <template v-else>
      <!-- Section 1: Remote Sources & Shared Pool Libraries (Reorder & Enter) -->
      <ExploreRemoteHubSection
        v-if="hasRemoteOrPoolSources"
        ref="remoteHubRef"
        explore-only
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
      />

      <!-- Section 2: Enabled Plugins (Reorder & Enter Only; Management in Domain Settings) -->
      <ExplorePluginHubSection
        ref="pluginHubRef"
        explore-only
        :reorder-mode="reorderMode"
        :sources="onlineSources"
        :adapter="adapter"
        :busy-source-id="null"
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
        @open-more="actionSheetSource = $event"
        @open-store="emit('open-store')"
        @open-settings="emit('open-settings')"
      />
    </template>

    <!-- Long-Press Order Actions for Enabled Plugins -->
    <ActionBottomSheet
      v-if="actionSheetSource !== null && actionSheetItems.length > 0"
      :open="actionSheetSource !== null"
      :title="actionSheetSource?.name || ''"
      :subtitle="actionSheetSource?.group_name || domainLabel"
      :items="actionSheetItems"
      @close="actionSheetSource = null"
    />
  </div>
</template>
