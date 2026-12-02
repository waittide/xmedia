<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuArrowDown,
  LuArrowUp,
  LuArrowUpDown,
  LuCheck,
  LuChevronRight,
  LuCode2,
  LuFileUp,
  LuGlobe,
  LuGripVertical,
  LuLink,
  LuMoreVertical,
  LuPlus,
  LuSlidersHorizontal,
  LuSparkles,
  LuStore,
  LuX,
} from 'vue-icons-plus/lu'
import { parseSourceGroups } from '@/components/online-sources/sourceGroups'
import {
  extractApiError,
  isSafeHttpUrl,
  type OnlineSourceManagerAdapter,
  type OnlineSourceSummaryDto,
} from '@/components/online-sources/types'
import {
  MdButton,
  MdEmptyState,
  MdIconButton,
  MdMenu,
  MdMenuItem,
  MdTextField,
} from '@/components/ui'
import { useLongPress } from '@/composables/useLongPress'
import { useSortableList } from '@/composables/useSortableList'
import { useSnackbarStore } from '@/stores/snackbar'

const MAX_SCRIPT_BYTES = 2 * 1024 * 1024

const props = defineProps<{
  sources: readonly OnlineSourceSummaryDto[]
  adapter: OnlineSourceManagerAdapter
  busySourceId: string | null
  hasStoreSupport: boolean
  reorderMode: boolean
}>()

const emit = defineEmits<{
  'update:reorderMode': [value: boolean]
  'update:sources': [next: OnlineSourceSummaryDto[]]
  'reload-sources': []
  'enter-plugin': [sourceId: string | null]
  'open-quick-settings': [src: OnlineSourceSummaryDto]
  'open-more': [src: OnlineSourceSummaryDto]
  'open-store': []
}>()

const { t } = useI18n()
const snackbar = useSnackbarStore()

const fileInputRef = ref<HTMLInputElement | null>(null)
const pluginListRef = ref<HTMLElement | null>(null)
const showImportBox = ref(false)
const importMode = ref<'paste' | 'url'>('paste')
const importScriptText = ref('')
const subscriptionUrl = ref('')
const importing = ref(false)
const importError = ref('')
let reorderSeq = 0

const orderedSources = computed(() => props.sources)
const enabledSources = computed(() => props.sources.filter((s) => s.enabled))
const canDragReorder = computed(
  () => props.reorderMode && props.sources.length > 1 && props.busySourceId === null,
)

const longPress = useLongPress<OnlineSourceSummaryDto>(
  (src) => {
    emit('open-more', src)
  },
  {
    disabled: () => props.busySourceId !== null || props.reorderMode,
  },
)

async function persistPluginOrder(
  nextList: OnlineSourceSummaryDto[],
  prevList: OnlineSourceSummaryDto[],
  animate = false,
): Promise<void> {
  if (
    nextList.length === prevList.length &&
    nextList.every((item, idx) => item.id === prevList[idx]?.id)
  ) {
    return
  }
  const seq = ++reorderSeq
  if (animate) {
    await sortable.animateMutation(() => {
      emit('update:sources', nextList)
    })
  } else {
    emit('update:sources', nextList)
  }
  try {
    const saved = await props.adapter.reorderSources(nextList.map((s) => s.id))
    if (seq === reorderSeq && Array.isArray(saved) && saved.length > 0) {
      emit('update:sources', saved)
    }
  } catch (err) {
    if (seq === reorderSeq) {
      emit('update:sources', prevList)
    }
    snackbar.show({ message: extractApiError(err), tone: 'error' })
  }
}

const sortable = useSortableList<OnlineSourceSummaryDto>({
  containerRef: pluginListRef,
  items: orderedSources,
  getId: (src) => src.id,
  enabled: canDragReorder,
  onCommit: (next, prev) => persistPluginOrder(next, prev),
})

function toggleReorderMode(): void {
  if (props.reorderMode) {
    sortable.cancelDrag()
    emit('update:reorderMode', false)
  } else {
    showImportBox.value = false
    emit('update:reorderMode', true)
  }
}

async function moveSource(
  src: OnlineSourceSummaryDto,
  delta: -1 | 1,
): Promise<void> {
  const prev = [...props.sources]
  const idx = prev.findIndex((s) => s.id === src.id)
  const targetIdx = idx + delta
  if (idx < 0 || targetIdx < 0 || targetIdx >= prev.length) return
  const next = [...prev]
  const [moved] = next.splice(idx, 1)
  if (!moved) return
  next.splice(targetIdx, 0, moved)
  await persistPluginOrder(next, prev, true)
}

async function pinSource(
  src: OnlineSourceSummaryDto,
  position: 'top' | 'bottom',
): Promise<void> {
  const prev = [...props.sources]
  const rest = prev.filter((s) => s.id !== src.id)
  const next = position === 'top' ? [src, ...rest] : [...rest, src]
  await persistPluginOrder(next, prev, true)
}

function handleRowClick(src: OnlineSourceSummaryDto, ev: MouseEvent): void {
  if (longPress.consumeSuppressedClick(ev)) return
  if (!src.enabled) {
    emit('open-more', src)
    return
  }
  emit('enter-plugin', src.id)
}

function triggerImportFile(): void {
  fileInputRef.value?.click()
}

function openImportBox(mode: 'paste' | 'url'): void {
  importMode.value = mode
  importError.value = ''
  showImportBox.value = true
}

function closeImportBox(): void {
  showImportBox.value = false
  importError.value = ''
}

async function handleImportFileChange(ev: Event): Promise<void> {
  const input = ev.target as HTMLInputElement
  const files = input.files ? Array.from(input.files) : []
  input.value = ''
  if (files.length === 0) return
  importing.value = true
  importError.value = ''
  try {
    let importedTotal = 0
    let updatedTotal = 0
    for (const file of files) {
      const content = await file.text()
      const rep = await props.adapter.importSources(content)
      importedTotal += rep.imported_count
      updatedTotal += rep.updated_count
    }
    snackbar.show(
      t('onlineSources.manager.importSuccess', {
        imported: importedTotal,
        updated: updatedTotal,
      }),
    )
    emit('reload-sources')
  } catch (err) {
    const msg = extractApiError(err)
    importError.value = msg
    snackbar.show({ message: msg, tone: 'error' })
  } finally {
    importing.value = false
  }
}

async function handleImportSubmit(): Promise<void> {
  if (importing.value) return
  importError.value = ''
  if (importMode.value === 'url') {
    const url = subscriptionUrl.value.trim()
    if (!url || !isSafeHttpUrl(url)) {
      importError.value = t('onlineSources.market.invalidRepoUrl')
      return
    }
    importing.value = true
    const controller = new AbortController()
    const timeoutId = setTimeout(() => controller.abort(), 15_000)
    try {
      const res = await fetch(url, {
        method: 'GET',
        mode: 'cors',
        credentials: 'omit',
        referrerPolicy: 'no-referrer',
        headers: { Accept: 'text/javascript, text/plain, */*' },
        signal: controller.signal,
      })
      if (!res.ok) {
        throw new Error(`HTTP ${res.status} ${res.statusText}`.trim())
      }
      const declaredLen = Number(res.headers.get('content-length') || '0')
      if (Number.isFinite(declaredLen) && declaredLen > MAX_SCRIPT_BYTES) {
        throw new Error(
          `Script exceeds maximum size limit (${Math.round(MAX_SCRIPT_BYTES / 1024 / 1024)} MB)`,
        )
      }
      const text = await res.text()
      if (new Blob([text]).size > MAX_SCRIPT_BYTES) {
        throw new Error(
          `Script exceeds maximum size limit (${Math.round(MAX_SCRIPT_BYTES / 1024 / 1024)} MB)`,
        )
      }
      const trimmed = text.trim()
      if (!trimmed) {
        throw new Error(t('onlineSources.edit.jsonEmptyError'))
      }
      const rep = await props.adapter.importSources(trimmed)
      snackbar.show(
        t('onlineSources.manager.importSuccess', {
          imported: rep.imported_count,
          updated: rep.updated_count,
        }),
      )
      subscriptionUrl.value = ''
      showImportBox.value = false
      emit('reload-sources')
    } catch (err) {
      if (err instanceof TypeError) {
        importError.value = `${extractApiError(err)} (CORS or network blocked)`
      } else {
        importError.value = extractApiError(err)
      }
    } finally {
      clearTimeout(timeoutId)
      importing.value = false
    }
    return
  }

  const raw = importScriptText.value.trim()
  if (!raw) return
  importing.value = true
  try {
    const rep = await props.adapter.importSources(raw)
    snackbar.show(
      t('onlineSources.manager.importSuccess', {
        imported: rep.imported_count,
        updated: rep.updated_count,
      }),
    )
    importScriptText.value = ''
    showImportBox.value = false
    emit('reload-sources')
  } catch (err) {
    importError.value = extractApiError(err)
  } finally {
    importing.value = false
  }
}

defineExpose({
  cancelDrag: () => sortable.cancelDrag(),
  closeImportBox,
  moveSource,
  pinSource,
})
</script>

<template>
  <section class="flex flex-col gap-2.5">
    <div class="flex min-h-9 items-center justify-between gap-2 px-1">
      <div class="flex min-w-0 items-baseline gap-2">
        <h2 class="text-label-large shrink-0 text-primary">
          {{ t('domainUi.explorePluginsSectionTitle') }}
          <span v-if="sources.length > 0" class="tabular-nums opacity-75">
            ({{ enabledSources.length }}/{{ sources.length }})
          </span>
        </h2>
        <span
          v-if="reorderMode"
          class="text-body-small hidden truncate text-on-surface-variant sm:inline"
        >
          {{ t('domainUi.exploreReorderHint') }}
        </span>
      </div>

      <div class="flex shrink-0 items-center gap-1.5">
        <MdButton
          v-if="reorderMode"
          variant="filled"
          size="sm"
          :icon="LuCheck"
          @click="toggleReorderMode"
        >
          {{ t('common.done') }}
        </MdButton>

        <template v-else>
          <MdButton
            v-if="orderedSources.length > 1"
            variant="text"
            size="sm"
            :icon="LuArrowUpDown"
            @click="toggleReorderMode"
          >
            {{ t('domainUi.exploreReorderBtn') }}
          </MdButton>

          <input
            ref="fileInputRef"
            type="file"
            multiple
            accept=".js,.mjs,text/javascript"
            class="hidden"
            @change="handleImportFileChange"
          />
          <MdMenu
            placement="bottom-end"
            :min-width="180"
            :aria-label="t('onlineSources.toolbar.importJsonBtn')"
          >
            <template #trigger="{ toggle, triggerAttrs }">
              <MdButton
                v-bind="triggerAttrs"
                variant="tonal"
                size="sm"
                :icon="LuPlus"
                @click="toggle"
              >
                {{ t('onlineSources.toolbar.importJsonBtn') }}
              </MdButton>
            </template>
            <MdMenuItem
              :icon="LuFileUp"
              :label="t('onlineSources.toolbar.uploadFileOption')"
              @select="triggerImportFile"
            />
            <MdMenuItem
              :icon="LuCode2"
              :label="t('onlineSources.toolbar.pasteJsonOption')"
              @select="openImportBox('paste')"
            />
            <MdMenuItem
              :icon="LuLink"
              :label="t('onlineSources.toolbar.subscribeUrlOption')"
              @select="openImportBox('url')"
            />
          </MdMenu>
        </template>
      </div>
    </div>

    <!-- Inline Import Box (Paste JS / Subscribe URL) -->
    <div
      v-if="showImportBox"
      data-plugin-import-box
      class="space-y-3 rounded-corner-xl bg-surface-container-low p-4"
    >
      <div class="flex items-center justify-between gap-2">
        <span class="text-title-small text-on-surface">
          {{
            importMode === 'url'
              ? t('onlineSources.toolbar.subscribeUrlOption')
              : t('onlineSources.toolbar.pasteJsonOption')
          }}
        </span>
        <MdIconButton
          size="sm"
          variant="standard"
          :icon="LuX"
          :aria-label="t('common.close')"
          @click="showImportBox = false"
        />
      </div>

      <div
        v-if="importError"
        role="alert"
        class="text-body-small rounded-corner-md bg-error-container px-3 py-2 text-on-error-container"
      >
        {{ importError }}
      </div>

      <MdTextField
        v-if="importMode === 'url'"
        v-model="subscriptionUrl"
        type="url"
        size="sm"
        :placeholder="t('onlineSources.toolbar.subscribeUrlPlaceholder')"
        @keydown.enter.prevent="handleImportSubmit"
      />

      <textarea
        v-else
        v-model="importScriptText"
        rows="5"
        class="md-input w-full resize-y font-mono text-xs"
        :placeholder="t('onlineSources.toolbar.pasteJsonPlaceholder')"
      />

      <div class="flex justify-end gap-2">
        <MdButton variant="text" size="sm" @click="showImportBox = false">
          {{ t('common.cancel') }}
        </MdButton>
        <MdButton
          variant="filled"
          size="sm"
          :disabled="importing"
          @click="handleImportSubmit"
        >
          {{ t('onlineSources.toolbar.confirmImportBtn') }}
        </MdButton>
      </div>
    </div>

    <div
      v-if="orderedSources.length > 0"
      class="overflow-visible rounded-corner-xl bg-surface-container-low"
    >
      <!-- FIRST ITEM: All Plugins Aggregate Explore (hidden while sorting) -->
      <button
        v-if="!reorderMode && enabledSources.length > 0"
        type="button"
        class="md-state flex min-h-13 w-full cursor-pointer items-center gap-3 rounded-t-corner-xl border-b border-outline-variant/25 px-4 py-2.5 text-left transition-colors hover:bg-surface-container"
        @click="emit('enter-plugin', null)"
      >
        <span class="flex h-9 w-9 shrink-0 items-center justify-center rounded-corner-full bg-secondary-container/70 text-on-secondary-container">
          <LuGlobe class="h-4.5 w-4.5" aria-hidden="true" />
        </span>
        <span class="min-w-0 flex-1">
          <span class="text-body-large block truncate text-on-surface">
            {{ t('onlineSearch.allSources', { count: enabledSources.length }) }}
          </span>
          <span class="text-body-small block truncate text-on-surface-variant">
            {{ t('domainUi.exploreAggregateSearchHint') }}
          </span>
        </span>
        <LuChevronRight class="h-4 w-4 shrink-0 text-on-surface-variant" aria-hidden="true" />
      </button>

      <!-- Individual Installed Plugins (Long-press = More; Reorder Mode = Direct GPU Drag) -->
      <div
        ref="pluginListRef"
        :data-sortable-active="reorderMode ? 'true' : undefined"
      >
        <div
          v-for="(src, idx) in orderedSources"
          :key="`plugin-${src.id}`"
          data-plugin-row
          :data-sortable-id="src.id"
          class="group relative flex min-h-13 items-center gap-2 border-b px-4 py-2 select-none [-webkit-touch-callout:none]"
          :class="[
            !src.enabled ? 'opacity-60' : '',
            idx === 0 && (reorderMode || enabledSources.length === 0)
              ? 'rounded-t-corner-xl'
              : '',
            idx === orderedSources.length - 1 ? 'rounded-b-corner-xl' : '',
            sortable.isDragging(src.id)
              ? 'rounded-corner-lg border-transparent bg-surface-container-high shadow-elevation-3 ring-1 ring-primary/35'
              : [
                  'bg-surface-container-low transition-colors hover:bg-surface-container',
                  idx < orderedSources.length - 1
                    ? 'border-outline-variant/25'
                    : 'border-transparent',
                ],
          ]"
          @click.capture="longPress.onClickCapture"
          @touchstart.passive="longPress.onTouchStart(src, $event)"
          @touchmove.passive="longPress.onTouchMove($event)"
          @touchend="longPress.onTouchEnd()"
          @touchcancel="longPress.onTouchCancel()"
          @contextmenu="reorderMode ? $event.preventDefault() : longPress.onContextMenu(src, $event)"
        >
          <!-- Reorder Mode: Entire row body (grip + info) acts as a touch-safe drag handle -->
          <div
            v-if="reorderMode"
            data-sortable-handle
            role="button"
            tabindex="0"
            :aria-label="t('domainUi.exploreDragHandleLabel')"
            :title="t('domainUi.exploreDragHandleLabel')"
            class="flex min-w-0 flex-1 touch-none cursor-grab items-center gap-2.5 py-0.5 text-left active:cursor-grabbing select-none"
            @touchstart.stop
            @pointerdown.prevent="sortable.startDrag(src, $event)"
          >
            <span class="flex h-9 w-7 shrink-0 items-center justify-center rounded-corner-sm text-on-surface-variant">
              <LuGripVertical class="h-4.5 w-4.5" aria-hidden="true" />
            </span>
            <span class="flex h-9 w-9 shrink-0 items-center justify-center rounded-corner-full bg-surface-container-high text-primary">
              <LuSparkles class="h-4.5 w-4.5" aria-hidden="true" />
            </span>
            <span class="min-w-0 flex-1">
              <span class="flex items-center gap-1.5">
                <span class="text-body-large truncate text-on-surface">
                  {{ src.name }}
                </span>
                <span
                  v-if="!src.enabled"
                  class="text-label-small shrink-0 rounded-corner-xs bg-surface-container-highest px-1.5 py-0.25 text-on-surface-variant"
                >
                  {{ t('onlineSources.toolbar.disabledLabel') }}
                </span>
              </span>
            </span>
          </div>

          <!-- Normal Mode: Tap to browse, long-press for More actions -->
          <button
            v-else
            type="button"
            class="flex min-w-0 flex-1 cursor-pointer items-center gap-3 py-0.5 text-left"
            @click="handleRowClick(src, $event)"
          >
            <span class="flex h-9 w-9 shrink-0 items-center justify-center rounded-corner-full bg-surface-container-high text-primary">
              <LuSparkles class="h-4.5 w-4.5" aria-hidden="true" />
            </span>
            <span class="min-w-0 flex-1">
              <span class="flex items-center gap-1.5">
                <span class="text-body-large truncate text-on-surface">
                  {{ src.name }}
                </span>
                <span
                  v-if="!src.enabled"
                  class="text-label-small shrink-0 rounded-corner-xs bg-surface-container-highest px-1.5 py-0.25 text-on-surface-variant"
                >
                  {{ t('onlineSources.toolbar.disabledLabel') }}
                </span>
              </span>
              <span
                v-if="parseSourceGroups(src.group_name).length > 0"
                class="mt-0.5 flex flex-wrap items-center gap-1"
              >
                <span
                  v-for="grp in parseSourceGroups(src.group_name)"
                  :key="grp"
                  class="text-label-small rounded-corner-xs bg-surface-container-highest px-1.5 py-0.25 text-on-surface-variant"
                >
                  {{ grp }}
                </span>
              </span>
            </span>
          </button>

          <!-- Reorder Mode Trailing Up/Down Buttons -->
          <div v-if="reorderMode" class="flex shrink-0 items-center gap-0.5">
            <MdIconButton
              size="sm"
              variant="standard"
              :icon="LuArrowUp"
              :disabled="idx === 0"
              :aria-label="t('onlineSources.menu.moveUp')"
              :tooltip="t('onlineSources.menu.moveUp')"
              @click.stop="moveSource(src, -1)"
            />
            <MdIconButton
              size="sm"
              variant="standard"
              :icon="LuArrowDown"
              :disabled="idx === orderedSources.length - 1"
              :aria-label="t('onlineSources.menu.moveDown')"
              :tooltip="t('onlineSources.menu.moveDown')"
              @click.stop="moveSource(src, 1)"
            />
          </div>

          <!-- Normal Mode Trailing Settings & More Actions -->
          <div v-else data-longpress-ignore class="flex shrink-0 items-center gap-0.5">
            <MdIconButton
              size="sm"
              variant="standard"
              :icon="LuSlidersHorizontal"
              :aria-label="t('onlineSources.menu.login')"
              :tooltip="t('onlineSources.menu.login')"
              @click.stop="emit('open-quick-settings', src)"
            />
            <MdIconButton
              size="sm"
              variant="standard"
              :icon="LuMoreVertical"
              :aria-label="t('common.moreActions')"
              :tooltip="t('common.moreActions')"
              @click.stop="emit('open-more', src)"
            />
          </div>
        </div>
      </div>
    </div>

    <p
      v-if="reorderMode && orderedSources.length > 0"
      class="text-body-small px-1 text-on-surface-variant sm:hidden"
    >
      {{ t('domainUi.exploreReorderHint') }}
    </p>

    <MdEmptyState
      v-if="orderedSources.length === 0"
      compact
      :icon="LuGlobe"
      :title="t('domainUi.exploreNoPluginsTitle')"
      :description="t('domainUi.exploreNoPluginsHint')"
    >
      <template #action>
        <div class="flex flex-wrap items-center justify-center gap-2">
          <MdButton
            v-if="hasStoreSupport"
            variant="filled"
            :icon="LuStore"
            @click="emit('open-store')"
          >
            {{ t('domainUi.exploreGoStoreBtn') }}
          </MdButton>
          <MdButton
            variant="tonal"
            :icon="LuPlus"
            @click="openImportBox('paste')"
          >
            {{ t('onlineSources.toolbar.importJsonBtn') }}
          </MdButton>
        </div>
      </template>
    </MdEmptyState>
  </section>
</template>
