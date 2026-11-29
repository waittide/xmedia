<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuBan,
  LuCheck,
  LuCheckCircle2,
  LuChevronDown,
  LuClipboardPaste,
  LuFileCode,
  LuFolder,
  LuLink2,
  LuListChecks,
  LuLoader2,
  LuPlus,
  LuSearch,
  LuStore,
  LuTrash2,
  LuUpload,
  LuX,
} from 'vue-icons-plus/lu'
import { MdButton, MdMenu, MdMenuItem, MdSheet } from '@/components/ui'

const DESKTOP_INLINE_GROUP_LIMIT = 4

const props = defineProps<{
  domainLabel: string
  searchQuery: string
  statusFilter: 'all' | 'enabled' | 'disabled'
  groupFilter: string
  availableGroups: string[]
  groupCounts?: Record<string, number>
  totalCount: number
  enabledCount: number
  disabledCount: number
  filteredCount: number
  selectionMode: boolean
  selectedCount: number
  allFilteredSelected: boolean
  canReorder: boolean
  batchBusy: boolean
  showImportBox: boolean
  importJsonText: string
  subscriptionUrl: string
  importing: boolean
  urlImporting: boolean
  importError: string | null
  hasRepoMarket?: boolean
}>()

const emit = defineEmits<{
  'update:searchQuery': [value: string]
  'update:statusFilter': [value: 'all' | 'enabled' | 'disabled']
  'update:groupFilter': [value: string]
  'update:showImportBox': [value: boolean]
  'update:importJsonText': [value: string]
  'update:subscriptionUrl': [value: string]
  'toggle-selection-mode': []
  'open-repo-market': []
  'file-selected': [ev: Event]
  'submit-import': []
  'submit-url-import': []
  'toggle-select-all': []
  'invert-select': []
  'batch-enable': [enabled: boolean]
  'batch-set-group': []
  'batch-delete': []
}>()

const { t } = useI18n()
const fileInputRef = ref<HTMLInputElement | null>(null)
const urlInputRef = ref<HTMLInputElement | null>(null)
const importMenuOpen = ref(false)
const groupSheetOpen = ref(false)
const groupSearchQuery = ref('')

watch(groupSheetOpen, (isOpen) => {
  if (!isOpen) {
    groupSearchQuery.value = ''
  }
})

const desktopInlineGroups = computed(() => {
  const head = props.availableGroups.slice(0, DESKTOP_INLINE_GROUP_LIMIT)
  if (
    props.groupFilter !== '__all__' &&
    props.availableGroups.includes(props.groupFilter) &&
    !head.includes(props.groupFilter)
  ) {
    return [...head.slice(0, Math.max(0, DESKTOP_INLINE_GROUP_LIMIT - 1)), props.groupFilter]
  }
  return head
})

const hiddenDesktopGroupCount = computed(() =>
  Math.max(0, props.availableGroups.length - desktopInlineGroups.value.length),
)

const filteredSheetGroups = computed(() => {
  const q = groupSearchQuery.value.trim().toLowerCase()
  if (!q) return props.availableGroups
  return props.availableGroups.filter((grp) => grp.toLowerCase().includes(q))
})

function selectGroupFromSheet(grp: string): void {
  emit('update:groupFilter', grp)
  groupSheetOpen.value = false
}

function openPasteImportBox(): void {
  importMenuOpen.value = false
  emit('update:showImportBox', true)
}

function openUrlImportBox(): void {
  importMenuOpen.value = false
  emit('update:showImportBox', true)
  void nextTick(() => {
    urlInputRef.value?.focus()
  })
}

function triggerFileImport(): void {
  importMenuOpen.value = false
  fileInputRef.value?.click()
}

function triggerRepoMarket(): void {
  importMenuOpen.value = false
  emit('open-repo-market')
}
</script>

<template>
  <div class="flex flex-col gap-3">
    <!-- Top Toolbar: Single-row Search + Multi-select + Import / Market -->
    <div class="flex items-center justify-between gap-2">
      <div class="relative min-w-0 flex-1 sm:max-w-xs">
        <LuSearch
          class="pointer-events-none absolute top-1/2 left-3.5 h-4 w-4 -translate-y-1/2 text-on-surface-variant"
          aria-hidden="true"
        />
        <input
          :value="searchQuery"
          type="text"
          :placeholder="t('onlineSources.toolbar.searchPlaceholder', { domain: domainLabel })"
          :aria-label="t('onlineSources.toolbar.searchPlaceholder', { domain: domainLabel })"
          class="sm:text-body-small h-10 w-full rounded-corner-full bg-surface-container-high pr-9 pl-9 text-base text-on-surface placeholder:text-on-surface-variant caret-primary outline-none transition-shadow duration-150 ease-standard focus:ring-2 focus:ring-primary"
          @input="emit('update:searchQuery', ($event.target as HTMLInputElement).value)"
        />
        <button
          v-if="searchQuery"
          type="button"
          :aria-label="t('common.clear') || t('common.cancel')"
          class="md-state md-touch-target absolute top-1/2 right-1.5 flex h-6 w-6 -translate-y-1/2 cursor-pointer items-center justify-center rounded-corner-full text-on-surface-variant hover:text-on-surface"
          @click="emit('update:searchQuery', '')"
        >
          <LuX class="h-3.5 w-3.5" aria-hidden="true" />
        </button>
      </div>

      <div class="flex shrink-0 items-center gap-1.5">
        <button
          v-if="totalCount > 0 && !selectionMode"
          type="button"
          class="md-icon-btn md-state"
          :title="t('onlineSources.toolbar.multiSelect')"
          :aria-label="t('onlineSources.toolbar.multiSelect')"
          @click="emit('toggle-selection-mode')"
        >
          <LuListChecks class="h-[18px] w-[18px]" />
        </button>

        <button
          v-else-if="totalCount > 0"
          type="button"
          class="md-btn md-btn-tonal md-state px-4"
          @click="emit('toggle-selection-mode')"
        >
          <LuListChecks class="h-4 w-4" />
          <span>{{ t('onlineSources.toolbar.exitMultiSelect') }}</span>
        </button>

        <input
          ref="fileInputRef"
          type="file"
          multiple
          accept=".js,.mjs,text/javascript"
          :aria-label="t('onlineSources.toolbar.importJsonFileOption')"
          class="hidden"
          @change="emit('file-selected', $event)"
        />

        <!-- Primary Import dropdown (MUST be first button matching /导入|import/i; hidden in selectionMode or when import box is open) -->
        <MdMenu
          v-if="!showImportBox && !selectionMode"
          v-model:open="importMenuOpen"
          placement="bottom-end"
          :min-width="192"
          :aria-label="t('onlineSources.toolbar.importJsonBtn')"
        >
          <template #trigger="{ open, toggle, triggerAttrs }">
            <button
              type="button"
              v-bind="triggerAttrs"
              class="md-btn md-btn-filled md-state px-3.5 sm:px-5"
              :title="t('onlineSources.toolbar.importJsonTitle', { domain: domainLabel })"
              @click="toggle"
            >
              <LuPlus class="h-4 w-4" />
              <span>{{ t('onlineSources.toolbar.importJsonBtn') }}</span>
              <LuChevronDown
                class="h-4 w-4 transition-transform duration-150 ease-standard"
                :class="open ? 'rotate-180' : ''"
                aria-hidden="true"
              />
            </button>
          </template>

          <MdMenuItem
            :icon="LuClipboardPaste"
            :label="t('onlineSources.toolbar.pasteJsonOption')"
            :title="t('onlineSources.toolbar.pasteJsonTitle', { domain: domainLabel })"
            @select="openPasteImportBox"
          />

          <MdMenuItem
            :icon="LuFileCode"
            :label="t('onlineSources.toolbar.importJsonFileOption')"
            :title="t('onlineSources.toolbar.uploadFileTitle', { domain: domainLabel })"
            @select="triggerFileImport"
          />

          <MdMenuItem
            :icon="LuLink2"
            :label="t('settings.urlImportTitle')"
            :title="t('settings.urlImportDesc')"
            @select="openUrlImportBox"
          />

          <MdMenuItem
            v-if="hasRepoMarket"
            :icon="LuStore"
            :label="t('onlineSources.toolbar.repoMarketOption')"
            :title="t('onlineSources.toolbar.repoMarketTitle')"
            @select="triggerRepoMarket"
          />
        </MdMenu>

        <!-- Marketplace: icon button on narrow mobile, labeled tonal button on >=600px -->
        <button
          v-if="hasRepoMarket && !selectionMode"
          type="button"
          class="md-icon-btn md-state sm:hidden"
          :title="t('onlineSources.toolbar.repoMarketBtn')"
          :aria-label="t('onlineSources.toolbar.repoMarketBtn')"
          @click="emit('open-repo-market')"
        >
          <LuStore class="h-[18px] w-[18px]" />
        </button>

        <button
          v-if="hasRepoMarket && !selectionMode"
          type="button"
          class="md-btn md-btn-tonal md-state hidden sm:inline-flex"
          :title="t('onlineSources.toolbar.repoMarketTitle')"
          @click="emit('open-repo-market')"
        >
          <LuStore class="h-4 w-4" />
          <span>{{ t('onlineSources.toolbar.repoMarketBtn') }}</span>
        </button>
      </div>
    </div>

    <!-- Single-Row Filter Strip (Status + Responsive Group Sheet Trigger) -->
    <div
      v-if="totalCount > 0 && !selectionMode"
      role="group"
      :aria-label="t('onlineSources.toolbar.searchPlaceholder', { domain: domainLabel })"
      class="scroll-x-strip flex items-center gap-1.5 py-0.5"
    >
      <button
        type="button"
        :aria-pressed="statusFilter === 'all' && groupFilter === '__all__'"
        class="md-chip md-state shrink-0"
        :class="
          statusFilter === 'all' && groupFilter === '__all__'
            ? 'md-chip-selected'
            : 'border-transparent bg-surface-container-low text-on-surface-variant hover:text-on-surface'
        "
        @click="
          emit('update:statusFilter', 'all');
          emit('update:groupFilter', '__all__')
        "
      >
        {{ t('onlineSources.toolbar.allCount', { count: totalCount }) }}
      </button>
      <button
        type="button"
        :aria-pressed="statusFilter === 'enabled'"
        class="md-chip md-state shrink-0"
        :class="
          statusFilter === 'enabled'
            ? 'md-chip-selected'
            : 'border-transparent bg-surface-container-low text-on-surface-variant hover:text-on-surface'
        "
        @click="emit('update:statusFilter', statusFilter === 'enabled' ? 'all' : 'enabled')"
      >
        {{ t('onlineSources.toolbar.enabledCount', { count: enabledCount }) }}
      </button>
      <button
        type="button"
        :aria-pressed="statusFilter === 'disabled'"
        class="md-chip md-state shrink-0"
        :class="
          statusFilter === 'disabled'
            ? 'md-chip-selected'
            : 'border-transparent bg-surface-container-low text-on-surface-variant hover:text-on-surface'
        "
        @click="emit('update:statusFilter', statusFilter === 'disabled' ? 'all' : 'disabled')"
      >
        {{ t('onlineSources.toolbar.disabledCount', { count: disabledCount }) }}
      </button>

      <!-- Mobile (<600px): Single Group Sheet Chip regardless of how many groups exist -->
      <button
        v-if="availableGroups.length > 0"
        type="button"
        class="md-chip md-state max-w-44 shrink-0 sm:hidden"
        :class="
          groupFilter !== '__all__'
            ? 'md-chip-selected'
            : 'border-transparent bg-surface-container-low text-on-surface-variant hover:text-on-surface'
        "
        @click="groupSheetOpen = true"
      >
        <LuFolder class="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
        <span class="truncate">
          {{
            groupFilter === '__all__'
              ? t('onlineSources.toolbar.groupFilterBtn', { count: availableGroups.length })
              : groupFilter
          }}
        </span>
        <LuChevronDown class="h-3.5 w-3.5 shrink-0 opacity-75" aria-hidden="true" />
      </button>

      <!-- Desktop (>=600px): Up to 4 inline chips + overflow sheet button when >4 groups -->
      <button
        v-for="grp in desktopInlineGroups"
        :key="grp"
        type="button"
        :aria-pressed="groupFilter === grp"
        class="md-chip md-state hidden max-w-44 shrink-0 truncate sm:inline-flex"
        :class="
          groupFilter === grp
            ? 'md-chip-selected'
            : 'border-transparent bg-surface-container-low text-on-surface-variant hover:text-on-surface'
        "
        @click="emit('update:groupFilter', groupFilter === grp ? '__all__' : grp)"
      >
        <span class="truncate">{{ grp }}</span>
      </button>

      <button
        v-if="hiddenDesktopGroupCount > 0"
        type="button"
        class="md-chip md-state hidden shrink-0 border-transparent bg-surface-container-low text-on-surface-variant hover:text-on-surface sm:inline-flex"
        @click="groupSheetOpen = true"
      >
        <LuFolder class="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
        <span>{{ t('onlineSources.toolbar.moreGroupsBtn', { count: hiddenDesktopGroupCount }) }}</span>
        <LuChevronDown class="h-3.5 w-3.5 shrink-0 opacity-75" aria-hidden="true" />
      </button>
    </div>

    <!-- Group Picker Bottom Sheet / Dialog -->
    <MdSheet
      :open="groupSheetOpen"
      :title="t('onlineSources.toolbar.groupSheetTitle')"
      @close="groupSheetOpen = false"
    >
      <div class="flex flex-col gap-3">
        <div v-if="availableGroups.length > 5" class="relative">
          <LuSearch
            class="pointer-events-none absolute top-1/2 left-3.5 h-4 w-4 -translate-y-1/2 text-on-surface-variant"
            aria-hidden="true"
          />
          <input
            v-model="groupSearchQuery"
            type="text"
            :placeholder="t('onlineSources.toolbar.groupSearchPlaceholder')"
            :aria-label="t('onlineSources.toolbar.groupSearchPlaceholder')"
            class="sm:text-body-small h-10 w-full rounded-corner-full bg-surface-container-high pr-9 pl-9 text-base text-on-surface placeholder:text-on-surface-variant caret-primary outline-none focus:ring-2 focus:ring-primary"
          />
          <button
            v-if="groupSearchQuery"
            type="button"
            :aria-label="t('common.clear') || t('common.cancel')"
            class="md-state md-touch-target absolute top-1/2 right-1.5 flex h-6 w-6 -translate-y-1/2 cursor-pointer items-center justify-center rounded-corner-full text-on-surface-variant hover:text-on-surface"
            @click="groupSearchQuery = ''"
          >
            <LuX class="h-3.5 w-3.5" aria-hidden="true" />
          </button>
        </div>

        <div class="flex max-h-[52dvh] flex-col gap-1 overflow-y-auto pr-0.5">
          <button
            v-if="!groupSearchQuery.trim()"
            type="button"
            class="md-state flex min-h-11 w-full cursor-pointer items-center justify-between gap-3 rounded-corner-md px-3.5 py-2.5 text-left transition-colors"
            :class="
              groupFilter === '__all__'
                ? 'bg-secondary-container text-on-secondary-container'
                : 'text-on-surface hover:bg-surface-container'
            "
            @click="selectGroupFromSheet('__all__')"
          >
            <span class="text-body-medium font-medium">
              {{ t('onlineSources.toolbar.allGroups') }}
            </span>
            <div class="flex shrink-0 items-center gap-2">
              <span class="text-label-small tabular-nums text-on-surface-variant">
                {{ totalCount }}
              </span>
              <LuCheck v-if="groupFilter === '__all__'" class="h-4 w-4 shrink-0" aria-hidden="true" />
            </div>
          </button>

          <button
            v-for="grp in filteredSheetGroups"
            :key="`sheet-${grp}`"
            type="button"
            class="md-state flex min-h-11 w-full cursor-pointer items-center justify-between gap-3 rounded-corner-md px-3.5 py-2.5 text-left transition-colors"
            :class="
              groupFilter === grp
                ? 'bg-secondary-container text-on-secondary-container'
                : 'text-on-surface hover:bg-surface-container'
            "
            @click="selectGroupFromSheet(grp)"
          >
            <span class="text-body-medium min-w-0 flex-1 truncate">{{ grp }}</span>
            <div class="flex shrink-0 items-center gap-2">
              <span
                v-if="groupCounts && groupCounts[grp] !== undefined"
                class="text-label-small tabular-nums text-on-surface-variant"
              >
                {{ groupCounts[grp] }}
              </span>
              <LuCheck v-if="groupFilter === grp" class="h-4 w-4 shrink-0" aria-hidden="true" />
            </div>
          </button>

          <p
            v-if="filteredSheetGroups.length === 0"
            class="text-body-small py-8 text-center text-on-surface-variant"
          >
            {{ t('onlineSources.toolbar.noMatchingGroups') }}
          </p>
        </div>
      </div>

      <template #footer>
        <MdButton variant="text" @click="groupSheetOpen = false">
          {{ t('common.close') }}
        </MdButton>
      </template>
    </MdSheet>

    <!-- Multi-Select Header Bar (Single-row on mobile; inline bulk actions on >=600px) -->
    <div
      v-if="selectionMode"
      class="text-body-small flex flex-wrap items-center justify-between gap-2 rounded-corner-lg bg-secondary-container px-3.5 py-2 text-on-secondary-container"
    >
      <div class="flex min-w-0 flex-1 items-center justify-between gap-2 sm:justify-start">
        <span class="truncate font-semibold tabular-nums">
          {{
            t('onlineSources.toolbar.selectedCount', {
              selected: selectedCount,
              filtered: filteredCount,
            })
          }}
        </span>
        <div class="flex shrink-0 items-center gap-0.5">
          <button
            type="button"
            class="md-state text-label-medium inline-flex h-8 cursor-pointer items-center rounded-corner-full px-2.5 text-on-secondary-container"
            @click="emit('toggle-select-all')"
          >
            {{
              allFilteredSelected
                ? t('onlineSources.toolbar.deselectAll')
                : t('onlineSources.toolbar.selectAll')
            }}
          </button>
          <button
            type="button"
            class="md-state text-label-medium inline-flex h-8 cursor-pointer items-center rounded-corner-full px-2.5 text-on-secondary-container"
            @click="emit('invert-select')"
          >
            {{ t('onlineSources.toolbar.invertSelect') }}
          </button>
        </div>
      </div>

      <div class="hidden items-center gap-1.5 sm:flex">
        <button
          type="button"
          :disabled="selectedCount === 0 || batchBusy"
          class="md-btn md-state h-9 bg-surface-container-lowest px-3.5 text-on-surface disabled:opacity-45"
          @click="emit('batch-enable', true)"
        >
          <LuCheckCircle2 class="h-4 w-4 text-success" />
          <span>{{ t('onlineSources.toolbar.enableBtn') }}</span>
        </button>

        <button
          type="button"
          :disabled="selectedCount === 0 || batchBusy"
          class="md-btn md-state h-9 bg-surface-container-lowest px-3.5 text-on-surface disabled:opacity-45"
          @click="emit('batch-enable', false)"
        >
          <LuBan class="h-4 w-4 text-on-surface-variant" />
          <span>{{ t('onlineSources.toolbar.disableBtn') }}</span>
        </button>

        <button
          type="button"
          :disabled="selectedCount === 0 || batchBusy"
          class="md-btn md-state h-9 bg-surface-container-lowest px-3.5 text-on-surface disabled:opacity-45"
          @click="emit('batch-set-group')"
        >
          <LuFolder class="h-4 w-4 text-primary" />
          <span>{{ t('onlineSources.toolbar.groupBtn') }}</span>
        </button>

        <button
          type="button"
          :disabled="selectedCount === 0 || batchBusy"
          class="md-btn md-state h-9 bg-error-container px-3.5 text-on-error-container disabled:opacity-45"
          @click="emit('batch-delete')"
        >
          <LuLoader2 v-if="batchBusy" class="h-4 w-4 animate-spin" />
          <LuTrash2 v-else class="h-4 w-4" />
          <span>{{ t('onlineSources.toolbar.deleteBtn') }}</span>
        </button>
      </div>
    </div>

    <!-- Paste JSON Import Form (matches `[role="dialog"], form, .space-y-4` deterministically) -->
    <form
      v-if="showImportBox"
      class="flex flex-col gap-3 rounded-corner-lg bg-surface-container-low p-4"
      @submit.prevent="emit('submit-import')"
    >
      <div
        v-if="importError"
        role="alert"
        class="text-body-small rounded-corner-md bg-error-container px-3 py-2 text-on-error-container"
      >
        {{ importError }}
      </div>

      <div class="flex items-center gap-2">
        <div class="relative min-w-0 flex-1">
          <LuLink2
            class="pointer-events-none absolute top-1/2 left-3.5 h-4 w-4 -translate-y-1/2 text-on-surface-variant"
            aria-hidden="true"
          />
          <input
            ref="urlInputRef"
            :value="subscriptionUrl"
            type="url"
            inputmode="url"
            placeholder="https://example.com/plugin.js"
            :aria-label="t('settings.urlImportTitle')"
            :disabled="importing || urlImporting"
            class="sm:text-body-small h-10 w-full rounded-corner-full bg-surface-container-highest pr-3.5 pl-9 text-base text-on-surface placeholder:text-on-surface-variant caret-primary outline-none focus:ring-2 focus:ring-primary disabled:opacity-50"
            @input="emit('update:subscriptionUrl', ($event.target as HTMLInputElement).value)"
            @keydown.enter.prevent="emit('submit-url-import')"
          />
        </div>
        <button
          type="button"
          :disabled="!subscriptionUrl.trim() || importing || urlImporting"
          class="md-btn md-btn-tonal md-state shrink-0"
          @click="emit('submit-url-import')"
        >
          <LuLoader2 v-if="urlImporting" class="h-4 w-4 animate-spin" />
          <span>{{ t('settings.fetchAndAddBtn') }}</span>
        </button>
      </div>

      <textarea
        :value="importJsonText"
        rows="7"
        :placeholder="t('onlineSources.toolbar.importPlaceholder', { domain: domainLabel })"
        :aria-label="t('onlineSources.toolbar.importPlaceholder', { domain: domainLabel })"
        :disabled="importing || urlImporting"
        class="sm:text-body-small w-full rounded-corner-xs bg-surface-container-highest px-3.5 py-2.5 font-mono text-base text-on-surface placeholder:text-on-surface-variant caret-primary outline-none focus:ring-2 focus:ring-primary disabled:opacity-50"
        @input="emit('update:importJsonText', ($event.target as HTMLTextAreaElement).value)"
      />
      <div class="flex flex-wrap items-center justify-between gap-2">
        <button
          type="button"
          :disabled="importing || urlImporting"
          class="md-btn md-btn-text md-state"
          @click="triggerFileImport"
        >
          <LuUpload class="h-4 w-4" />
          <span>{{ t('onlineSources.toolbar.uploadFileBtn') }}</span>
        </button>

        <div class="flex items-center gap-2">
          <button
            type="button"
            :disabled="importing || urlImporting"
            class="md-btn md-btn-text md-state"
            @click="emit('update:showImportBox', false)"
          >
            {{ t('common.cancel') }}
          </button>
          <button
            type="submit"
            :disabled="!importJsonText.trim() || importing || urlImporting"
            class="md-btn md-btn-filled md-state"
          >
            <LuLoader2 v-if="importing" class="h-4 w-4 animate-spin" />
            <span>
              {{
                importing
                  ? t('onlineSources.toolbar.importingBtn')
                  : t('onlineSources.toolbar.confirmImportBtn')
              }}
            </span>
          </button>
        </div>
      </div>
    </form>
  </div>
</template>
