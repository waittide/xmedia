<script setup lang="ts" generic="S extends OnlineSourceSummaryDto">
import { computed, ref, toRef } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuArrowDownToLine,
  LuArrowUpToLine,
  LuBan,
  LuCheckCircle2,
  LuDownload,
  LuFlaskConical,
  LuFolder,
  LuKeyRound,
  LuLoader2,
  LuPencil,
  LuPower,
  LuSearch,
  LuTrash2,
} from 'vue-icons-plus/lu'
import { ActionBottomSheet, type ActionSheetItem } from '@/components/ui'
import OnlineSourceCard from './OnlineSourceCard.vue'
import OnlineSourceLoginModal from './OnlineSourceLoginModal.vue'
import OnlineSourceOverflowMenu from './OnlineSourceOverflowMenu.vue'
import OnlineSourceRepoModal from './OnlineSourceRepoModal.vue'
import OnlineSourceToolbar from './OnlineSourceToolbar.vue'
import {
  hasSourceAuthOrSettings,
  type OnlineSourceManagerAdapter,
  type OnlineSourceSummaryDto,
} from './types'
import { useOnlineSourceManager } from './useOnlineSourceManager'

const props = withDefaults(
  defineProps<{
    sources: S[]
    adapter: OnlineSourceManagerAdapter<S>
    showRepoMarket?: boolean
  }>(),
  {
    showRepoMarket: false,
  },
)

const emit = defineEmits<{
  refresh: []
}>()

const { t } = useI18n()

const {
  domainLabel,
  showImportBox,
  importJsonText,
  subscriptionUrl,
  importing,
  urlImporting,
  importError,
  searchQuery,
  statusFilter,
  groupFilter,
  batchBusy,
  loginModalSource,
  editSheetSource,
  debugSheetSource,
  selectionMode,
  selectedIds,
  localSources,
  draggingId,
  dropTargetId,
  dropPosition,
  canReorder,
  openMenuSourceId,
  menuPos,
  openMenuSource,
  availableGroups,
  groupCounts,
  enabledCount,
  disabledCount,
  filteredSources,
  selectedCount,
  allFilteredSelected,
  isSourceBusy,
  closeMenu,
  toggleSelectionMode,
  toggleSelectItem,
  toggleSelectAllFiltered,
  invertSelectFiltered,
  toggleSourceMenu,
  handleDragStart,
  handleDragOver,
  handleDragLeave,
  handleDrop,
  handleDragEnd,
  handleBatchEnable,
  handleBatchSetGroup,
  handleBatchDelete,
  handleFileSelected,
  handleImportSubmit,
  handleUrlImportSubmit,
  handleToggleEnabled,
  handlePinSource,
  handleOpenLogin,
  handleSearchWithSource,
  handleOpenDebug,
  handleDeleteSource,
  handleSourceUpdated,
  handleSavedAndDebug,
  clearFilters,
} = useOnlineSourceManager(
  toRef(props, 'sources'),
  toRef(props, 'adapter'),
  () => emit('refresh'),
)

const menuExportUrl = computed(() =>
  openMenuSource.value ? props.adapter.exportSourceUrl(openMenuSource.value.id) : '',
)

const repoModalOpen = ref(false)
const actionSheetSource = ref<S | null>(null)
const hasRepoMarket = computed(
  () =>
    props.showRepoMarket &&
    Boolean(props.adapter.fetchRepoCatalog && props.adapter.installRepoPlugins),
)

const actionSheetItems = computed<ActionSheetItem[]>(() => {
  const src = actionSheetSource.value
  if (!src) return []
  const items: ActionSheetItem[] = [
    {
      id: 'toggle-enabled',
      label: src.enabled
        ? t('onlineSources.toolbar.disableBtn')
        : t('onlineSources.toolbar.enableBtn'),
      icon: LuPower,
      onSelect: () => handleToggleEnabled(src, !src.enabled),
    },
    {
      id: 'pin-top',
      label: t('onlineSources.menu.pinTop'),
      icon: LuArrowUpToLine,
      onSelect: () => handlePinSource(src, 'top'),
    },
    {
      id: 'pin-bottom',
      label: t('onlineSources.menu.pinBottom'),
      icon: LuArrowDownToLine,
      onSelect: () => handlePinSource(src, 'bottom'),
    },
  ]
  if (hasSourceAuthOrSettings(src)) {
    items.push({
      id: 'login',
      label: t('onlineSources.menu.login'),
      icon: LuKeyRound,
      onSelect: () => handleOpenLogin(src),
    })
  }
  items.push(
    {
      id: 'edit',
      label: t('onlineSources.menu.edit'),
      icon: LuPencil,
      onSelect: () => {
        editSheetSource.value = src
      },
    },
    {
      id: 'search',
      label: t('onlineSources.menu.search'),
      icon: LuSearch,
      onSelect: () => handleSearchWithSource(src),
    },
    {
      id: 'debug',
      label: t('onlineSources.menu.debug'),
      icon: LuFlaskConical,
      onSelect: () => handleOpenDebug(src),
    },
    {
      id: 'export',
      label: t('onlineSources.menu.exportJs'),
      icon: LuDownload,
      href: props.adapter.exportSourceUrl(src.id),
      download: `${src.name}.js`,
    },
    {
      id: 'delete',
      label: t('onlineSources.menu.delete'),
      icon: LuTrash2,
      destructive: true,
      dividerBefore: true,
      onSelect: () => handleDeleteSource(src),
    },
  )
  return items
})

function closeEditSheet(): void {
  editSheetSource.value = null
}

function closeDebugSheet(): void {
  debugSheetSource.value = null
}
</script>

<template>
  <!-- IMPORTANT: Avoid `.space-y-4` on outer wrapper so E2E `[role="dialog"], form, .space-y-4` never collides -->
  <div class="flex flex-col gap-4">
    <OnlineSourceToolbar
      :domain-label="domainLabel"
      :search-query="searchQuery"
      :status-filter="statusFilter"
      :group-filter="groupFilter"
      :available-groups="availableGroups"
      :group-counts="groupCounts"
      :total-count="localSources.length"
      :enabled-count="enabledCount"
      :disabled-count="disabledCount"
      :filtered-count="filteredSources.length"
      :selection-mode="selectionMode"
      :selected-count="selectedCount"
      :all-filtered-selected="allFilteredSelected"
      :can-reorder="canReorder"
      :batch-busy="batchBusy"
      :show-import-box="showImportBox"
      :import-json-text="importJsonText"
      :subscription-url="subscriptionUrl"
      :importing="importing"
      :url-importing="urlImporting"
      :import-error="importError"
      :has-repo-market="hasRepoMarket"
      @update:search-query="searchQuery = $event"
      @update:status-filter="statusFilter = $event"
      @update:group-filter="groupFilter = $event"
      @update:show-import-box="showImportBox = $event"
      @update:import-json-text="importJsonText = $event"
      @update:subscription-url="subscriptionUrl = $event"
      @toggle-selection-mode="toggleSelectionMode"
      @open-repo-market="repoModalOpen = true"
      @file-selected="handleFileSelected"
      @submit-import="handleImportSubmit"
      @submit-url-import="handleUrlImportSubmit"
      @toggle-select-all="toggleSelectAllFiltered"
      @invert-select="invertSelectFiltered"
      @batch-enable="handleBatchEnable"
      @batch-set-group="handleBatchSetGroup"
      @batch-delete="handleBatchDelete"
    />

    <!-- Empty State -->
    <div
      v-if="localSources.length === 0"
      class="rounded-corner-lg bg-surface-container-low py-14 text-center"
    >
      <p class="text-title-small text-on-surface">
        {{ t('onlineSources.panel.emptyTitle', { domain: domainLabel }) }}
      </p>
      <p class="text-body-small mt-1 text-on-surface-variant">
        {{ t('onlineSources.panel.emptyHint', { domain: domainLabel }) }}
      </p>
    </div>

    <!-- Empty Filter Result -->
    <div
      v-else-if="filteredSources.length === 0"
      class="rounded-corner-lg bg-surface-container-low py-12 text-center"
    >
      <p class="text-title-small text-on-surface">
        {{ t('onlineSources.panel.noMatchTitle', { domain: domainLabel }) }}
      </p>
      <button
        type="button"
        class="md-btn md-btn-text md-state mt-2"
        @click="clearFilters"
      >
        {{ t('onlineSources.panel.clearFiltersBtn') }}
      </button>
    </div>

    <!-- MD3 Spliced Column Group for Draggable / Selectable Sources -->
    <div
      v-else
      class="divide-y divide-outline-variant/25 overflow-hidden rounded-corner-xl bg-surface-container-low"
    >
      <OnlineSourceCard
        v-for="src in filteredSources"
        :key="src.id"
        :domain-label="domainLabel"
        :source="src"
        :total-count="localSources.length"
        :selection-mode="selectionMode"
        :selected="selectedIds.has(src.id)"
        :can-reorder="canReorder"
        :dragging="draggingId === src.id"
        :drop-indicator="dropTargetId === src.id ? dropPosition : null"
        :busy="isSourceBusy(src.id)"
        :menu-open="openMenuSourceId === src.id"
        @toggle-select="toggleSelectItem(src.id, $event)"
        @toggle-enabled="handleToggleEnabled(src, $event)"
        @toggle-menu="toggleSourceMenu(src, $event)"
        @open-actions="actionSheetSource = src"
        @drag-start="handleDragStart(src, $event)"
        @drag-over="handleDragOver(src, $event)"
        @drag-leave="handleDragLeave(src, $event)"
        @drop="handleDrop(src, $event)"
        @drag-end="handleDragEnd"
      />
    </div>

    <!-- Mobile Sticky Selection Action Dock (<600px) -->
    <div
      v-if="selectionMode && filteredSources.length > 0"
      class="sticky bottom-2 z-20 pt-1 sm:hidden"
    >
      <div
        class="grid grid-cols-4 gap-1.5 rounded-corner-xl border border-outline-variant/60 bg-surface-container-high/95 p-1.5 shadow-elevation-2 backdrop-blur-md"
      >
        <button
          type="button"
          :disabled="selectedCount === 0 || batchBusy"
          class="md-state text-label-medium flex h-11 cursor-pointer flex-col items-center justify-center gap-0.5 rounded-corner-lg bg-surface-container-lowest px-1 text-on-surface disabled:cursor-not-allowed disabled:opacity-45"
          @click="handleBatchEnable(true)"
        >
          <LuCheckCircle2 class="h-4 w-4 shrink-0 text-success" aria-hidden="true" />
          <span class="max-w-full truncate">{{ t('onlineSources.toolbar.enableBtn') }}</span>
        </button>

        <button
          type="button"
          :disabled="selectedCount === 0 || batchBusy"
          class="md-state text-label-medium flex h-11 cursor-pointer flex-col items-center justify-center gap-0.5 rounded-corner-lg bg-surface-container-lowest px-1 text-on-surface disabled:cursor-not-allowed disabled:opacity-45"
          @click="handleBatchEnable(false)"
        >
          <LuBan class="h-4 w-4 shrink-0 text-on-surface-variant" aria-hidden="true" />
          <span class="max-w-full truncate">{{ t('onlineSources.toolbar.disableBtn') }}</span>
        </button>

        <button
          type="button"
          :disabled="selectedCount === 0 || batchBusy"
          class="md-state text-label-medium flex h-11 cursor-pointer flex-col items-center justify-center gap-0.5 rounded-corner-lg bg-surface-container-lowest px-1 text-on-surface disabled:cursor-not-allowed disabled:opacity-45"
          @click="handleBatchSetGroup"
        >
          <LuFolder class="h-4 w-4 shrink-0 text-primary" aria-hidden="true" />
          <span class="max-w-full truncate">{{ t('onlineSources.toolbar.groupBtn') }}</span>
        </button>

        <button
          type="button"
          :disabled="selectedCount === 0 || batchBusy"
          class="md-state text-label-medium flex h-11 cursor-pointer flex-col items-center justify-center gap-0.5 rounded-corner-lg bg-error-container px-1 text-on-error-container disabled:cursor-not-allowed disabled:opacity-45"
          @click="handleBatchDelete"
        >
          <LuLoader2 v-if="batchBusy" class="h-4 w-4 shrink-0 animate-spin" aria-hidden="true" />
          <LuTrash2 v-else class="h-4 w-4 shrink-0" aria-hidden="true" />
          <span class="max-w-full truncate">{{ t('onlineSources.toolbar.deleteBtn') }}</span>
        </button>
      </div>
    </div>

    <OnlineSourceOverflowMenu
      :source="openMenuSource"
      :pos="menuPos"
      :export-url="menuExportUrl"
      @close="closeMenu"
      @pin="handlePinSource"
      @login="handleOpenLogin"
      @edit="
        closeMenu();
        editSheetSource = $event
      "
      @search="handleSearchWithSource"
      @debug="handleOpenDebug"
      @delete="handleDeleteSource"
    />

    <ActionBottomSheet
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
      :run-plugin-auth="adapter.runPluginAuth"
      :update-plugin-settings="adapter.updatePluginSettings"
      :build-proxy-image-url="adapter.buildProxyImageUrl"
      @close="loginModalSource = null"
      @updated="handleSourceUpdated"
    />

    <OnlineSourceRepoModal
      v-if="hasRepoMarket"
      :open="repoModalOpen"
      :domain-label="domainLabel"
      :adapter="adapter"
      @close="repoModalOpen = false"
      @installed="emit('refresh')"
    />

    <slot
      name="edit-sheet"
      :open="editSheetSource !== null"
      :source="editSheetSource"
      :close="closeEditSheet"
      :saved="() => emit('refresh')"
      :saved-and-debug="handleSavedAndDebug"
    />

    <slot
      name="debug-sheet"
      :open="debugSheetSource !== null"
      :source="debugSheetSource"
      :close="closeDebugSheet"
      :tested="() => emit('refresh')"
    />
  </div>
</template>
