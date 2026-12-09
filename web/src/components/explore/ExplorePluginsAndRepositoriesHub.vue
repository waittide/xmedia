<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuArrowDown,
  LuArrowDownToLine,
  LuArrowUp,
  LuArrowUpToLine,
} from 'vue-icons-plus/lu'
import type { RepositoryProtocol, RepositorySummaryDto } from '@/api/appHost'
import type {
  OnlineSourceManagerAdapter,
  OnlineSourceSummaryDto,
} from '@/components/online-sources/types'
import { ActionBottomSheet, Skeleton, type ActionSheetItem } from '@/components/ui'
import { useAppClientStore } from '@/stores/appServers'
import type { CoreLibraryDto } from '@/types/api'
import ExplorePluginHubSection from './ExplorePluginHubSection.vue'
import ExploreRepositoryHubSection from './ExploreRepositoryHubSection.vue'

const props = defineProps<{
  domainLabel: string
  adapter: OnlineSourceManagerAdapter
  onlineSources: readonly OnlineSourceSummaryDto[]
  remoteRepositories: readonly RepositorySummaryDto[]
  localRepositories: readonly CoreLibraryDto[]
  repositoryProtocol?: RepositoryProtocol | null
  hasStoreSupport: boolean
  loading: boolean
}>()

const emit = defineEmits<{
  'update:onlineSources': [next: OnlineSourceSummaryDto[]]
  'update:reordering': [value: boolean]
  'reload-sources': []
  'enter-plugin': [sourceId: string | null]
  'enter-remote-repository': [repositoryId: string | null]
  'enter-local-repository': [libraryId: string | null]
  'open-store': []
  'open-settings': []
}>()

const { t } = useI18n()
const appClientStore = useAppClientStore()

const reorderMode = ref(false)
const actionSheetSource = ref<OnlineSourceSummaryDto | null>(null)

const pluginHubRef = ref<InstanceType<typeof ExplorePluginHubSection> | null>(null)

const enabledOnlineSources = computed(() => props.onlineSources.filter((s) => s.enabled))

const hasRepositories = computed(
  () => props.localRepositories.length > 0 || props.remoteRepositories.length > 0,
)

watch(reorderMode, (isReordering) => {
  emit('update:reordering', isReordering)
})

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
  reorderMode.value = false
  actionSheetSource.value = null
}

onBeforeUnmount(() => {
  pluginHubRef.value?.cancelDrag()
})

defineExpose({ resetReorderState })
</script>

<template>
  <div class="space-y-5">
    <div
      v-if="loading && enabledOnlineSources.length === 0 && !hasRepositories"
      class="space-y-2.5"
    >
      <Skeleton v-for="i in 4" :key="`hub-sk-${i}`" class="h-[52px] w-full rounded-lg" />
    </div>

    <template v-else>
      <!-- Section 1: Repositories (Local + Remote, sorted by (type, name) with local first) -->
      <ExploreRepositoryHubSection
        v-if="hasRepositories"
        explore-only
        :local-repositories="localRepositories"
        :remote-repositories="remoteRepositories"
        :repository-protocol="repositoryProtocol ?? undefined"
        :is-standalone-app="appClientStore.isStandaloneApp"
        @enter-local-repository="emit('enter-local-repository', $event)"
        @enter-remote-repository="emit('enter-remote-repository', $event)"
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
        @update:reorder-mode="reorderMode = $event"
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
