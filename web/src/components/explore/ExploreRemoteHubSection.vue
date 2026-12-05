<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuArrowDown,
  LuArrowDownToLine,
  LuArrowUp,
  LuArrowUpDown,
  LuArrowUpToLine,
  LuCheck,
  LuChevronRight,
  LuCloud,
  LuDatabase,
  LuGripVertical,
  LuLibrary,
  LuMoreVertical,
  LuSlidersHorizontal,
} from 'vue-icons-plus/lu'
import type { RemoteSourceSummaryDto } from '@/api/appHost'
import {
  ActionBottomSheet,
  Button,
  type ActionSheetItem,
} from '@/components/ui'
import { useLongPress } from '@/composables/useLongPress'
import { useSortableList } from '@/composables/useSortableList'
import { useAppClientStore } from '@/stores/appServers'
import type { CoreLibraryDto } from '@/types/api'

const props = withDefaults(
  defineProps<{
    remoteSources: readonly RemoteSourceSummaryDto[]
    poolLibraries: readonly CoreLibraryDto[]
    remoteProtocol?: 'opds' | 'subsonic' | 'jellyfin' | null
    isStandaloneApp: boolean
    reorderMode: boolean
    exploreOnly?: boolean
  }>(),
  {
    exploreOnly: false,
  },
)

const emit = defineEmits<{
  'update:reorderMode': [value: boolean]
  'enter-remote': [sourceId: string | null]
  'enter-pool': [libraryId: string | null]
  'manage-remote': []
}>()

const { t } = useI18n()
const appClientStore = useAppClientStore()

const remoteListRef = ref<HTMLElement | null>(null)
const actionSheetSource = ref<RemoteSourceSummaryDto | null>(null)

const remoteItemsRef = computed(() => props.remoteSources)
const canDragReorder = computed(() => props.reorderMode && props.remoteSources.length > 1)

const sortable = useSortableList<RemoteSourceSummaryDto>({
  containerRef: remoteListRef,
  items: remoteItemsRef,
  getId: (srv) => srv.id,
  enabled: canDragReorder,
  onCommit: (next) => {
    if (props.remoteProtocol) {
      appClientStore.reorderProtocolSources(
        props.remoteProtocol,
        next.map((s) => s.id),
      )
    }
  },
})

const longPress = useLongPress<RemoteSourceSummaryDto>(
  (srv) => {
    actionSheetSource.value = srv
  },
  {
    disabled: () => props.reorderMode || (props.exploreOnly && props.remoteSources.length <= 1),
  },
)

function toggleReorderMode(): void {
  if (props.reorderMode) {
    sortable.cancelDrag()
    emit('update:reorderMode', false)
  } else {
    emit('update:reorderMode', true)
  }
}

async function handleMove(srv: RemoteSourceSummaryDto, delta: -1 | 1): Promise<void> {
  if (!props.remoteProtocol) return
  const prev = [...props.remoteSources]
  const idx = prev.findIndex((s) => s.id === srv.id)
  const targetIdx = idx + delta
  if (idx < 0 || targetIdx < 0 || targetIdx >= prev.length) return
  const next = [...prev]
  const [moved] = next.splice(idx, 1)
  if (!moved) return
  next.splice(targetIdx, 0, moved)
  await sortable.animateMutation(() => {
    appClientStore.reorderProtocolSources(
      props.remoteProtocol!,
      next.map((s) => s.id),
    )
  })
}

async function handlePin(
  srv: RemoteSourceSummaryDto,
  position: 'top' | 'bottom',
): Promise<void> {
  if (!props.remoteProtocol) return
  const prev = [...props.remoteSources]
  const rest = prev.filter((s) => s.id !== srv.id)
  const next = position === 'top' ? [srv, ...rest] : [...rest, srv]
  await sortable.animateMutation(() => {
    appClientStore.reorderProtocolSources(
      props.remoteProtocol!,
      next.map((s) => s.id),
    )
  })
}

function handleRowClick(srv: RemoteSourceSummaryDto, ev: MouseEvent): void {
  if (longPress.consumeSuppressedClick(ev)) return
  emit('enter-remote', srv.id)
}

const actionSheetItems = computed<ActionSheetItem[]>(() => {
  const srv = actionSheetSource.value
  if (!srv) return []
  const idx = props.remoteSources.findIndex((item) => item.id === srv.id)
  const total = props.remoteSources.length
  const canMoveUp = idx > 0
  const canMoveDown = idx >= 0 && idx < total - 1
  const items: ActionSheetItem[] = []
  if (total > 1) {
    if (canMoveUp) {
      items.push({
        id: 'remote-move-up',
        label: t('onlineSources.menu.moveUp'),
        icon: LuArrowUp,
        onSelect: () => void handleMove(srv, -1),
      })
    }
    if (canMoveDown) {
      items.push({
        id: 'remote-move-down',
        label: t('onlineSources.menu.moveDown'),
        icon: LuArrowDown,
        onSelect: () => void handleMove(srv, 1),
      })
    }
    if (canMoveUp) {
      items.push({
        id: 'remote-pin-top',
        label: t('onlineSources.menu.pinTop'),
        icon: LuArrowUpToLine,
        onSelect: () => void handlePin(srv, 'top'),
      })
    }
    if (canMoveDown) {
      items.push({
        id: 'remote-pin-bottom',
        label: t('onlineSources.menu.pinBottom'),
        icon: LuArrowDownToLine,
        onSelect: () => void handlePin(srv, 'bottom'),
      })
    }
  }
  if (!props.exploreOnly) {
    items.push({
      id: 'remote-manage',
      label: t('common.manage'),
      icon: LuSlidersHorizontal,
      dividerBefore: items.length > 0,
      onSelect: () => emit('manage-remote'),
    })
  }
  return items
})

defineExpose({
  cancelDrag: () => sortable.cancelDrag(),
})
</script>

<template>
  <section class="flex flex-col gap-2.5">
    <div class="flex min-h-9 items-center justify-between gap-2 px-1">
      <div class="flex min-w-0 items-baseline gap-2">
        <h2 class="text-xs font-medium shrink-0 text-primary">
          {{ t('domainUi.exploreRemoteSectionTitle') }}
          <span v-if="remoteSources.length > 0" class="tabular-nums opacity-75">
            ({{ remoteSources.length }})
          </span>
        </h2>
        <span
          v-if="reorderMode"
          class="text-xs hidden truncate text-muted-foreground sm:inline"
        >
          {{ t('domainUi.exploreReorderHint') }}
        </span>
      </div>

      <div class="flex shrink-0 items-center gap-1.5">
        <Button v-if="reorderMode" size="sm" @click="toggleReorderMode"><LuCheck class="size-3.5" /><span>
          {{ t('common.done') }}
        </span></Button>

        <template v-else>
          <Button
            v-if="remoteSources.length > 1"
            variant="ghost"
            size="sm"
            @click="toggleReorderMode"
          >
            <LuArrowUpDown class="size-3.5" aria-hidden="true" />
            <span>{{ t('domainUi.exploreReorderBtn') }}</span>
          </Button>
          <Button
            v-if="!exploreOnly && isStandaloneApp && remoteProtocol"
            variant="ghost"
            size="sm"
            @click="emit('manage-remote')"
          >
            {{ t('common.manage') }}
          </Button>
        </template>
      </div>
    </div>

    <div class="overflow-visible rounded-lg bg-card">
      <!-- FIRST ITEM: All Remote Sources Aggregate Browse & Search -->
      <button
        v-if="!reorderMode && remoteSources.length > 0"
        type="button"
        class="flex min-h-13 w-full cursor-pointer items-center gap-3 rounded-t-lg border-b border-border px-4 py-2.5 text-left transition-colors hover:bg-muted"
        @click="emit('enter-remote', null)"
      >
        <span class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-primary/70 text-primary-foreground">
          <LuCloud class="h-4.5 w-4.5" aria-hidden="true" />
        </span>
        <span class="min-w-0 flex-1">
          <span class="text-sm font-medium block truncate text-foreground">
            {{ t('domainUi.exploreAllRemoteSources', { count: remoteSources.length }) }}
          </span>
          <span class="text-xs block truncate text-muted-foreground">
            {{ t('domainUi.exploreAggregateRemoteHint') }}
          </span>
        </span>
        <LuChevronRight class="h-4 w-4 shrink-0 text-muted-foreground" aria-hidden="true" />
      </button>

      <!-- Standalone App Remote Protocol Servers (Long-press = More; Reorder Mode = Direct GPU Drag) -->
      <div
        v-if="remoteSources.length > 0"
        ref="remoteListRef"
        :data-sortable-active="reorderMode ? 'true' : undefined"
      >
        <div
          v-for="(srv, idx) in remoteSources"
          :key="`remote-${srv.id}`"
          :data-sortable-id="srv.id"
          class="group relative flex min-h-13 items-center gap-2 border-b px-4 py-2 select-none [-webkit-touch-callout:none]"
          :class="[
            idx === 0 && reorderMode ? 'rounded-t-lg' : '',
            idx === remoteSources.length - 1 && poolLibraries.length === 0
              ? 'rounded-b-lg'
              : '',
            sortable.isDragging(srv.id)
              ? 'rounded-lg border-transparent bg-muted shadow-lg ring-1 ring-primary/35'
              : [
                  'bg-card transition-colors hover:bg-muted',
                  idx < remoteSources.length - 1 || poolLibraries.length > 0
                    ? 'border-border'
                    : 'border-transparent',
                ],
          ]"
          @click.capture="longPress.onClickCapture"
          @touchstart.passive="longPress.onTouchStart(srv, $event)"
          @touchmove.passive="longPress.onTouchMove($event)"
          @touchend="longPress.onTouchEnd()"
          @touchcancel="longPress.onTouchCancel()"
          @contextmenu="reorderMode ? $event.preventDefault() : longPress.onContextMenu(srv, $event)"
        >
          <!-- Reorder Mode: Entire row body (grip + info) acts as a touch-safe drag handle -->
          <div
            v-if="reorderMode"
            data-sortable-handle
            role="button"
            tabindex="0"
            :aria-label="t('domainUi.exploreDragRemoteHandleLabel')"
            :title="t('domainUi.exploreDragRemoteHandleLabel')"
            class="flex min-w-0 flex-1 touch-none cursor-grab items-center gap-2.5 py-0.5 text-left active:cursor-grabbing select-none"
            @touchstart.stop
            @pointerdown.prevent="sortable.startDrag(srv, $event)"
          >
            <span class="flex h-9 w-7 shrink-0 items-center justify-center rounded-md text-muted-foreground">
              <LuGripVertical class="h-4.5 w-4.5" aria-hidden="true" />
            </span>
            <span class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-muted text-primary">
              <LuCloud class="h-4.5 w-4.5" aria-hidden="true" />
            </span>
            <span class="min-w-0 flex-1">
              <span class="text-sm font-medium block truncate text-foreground">
                {{ srv.name }}
              </span>
              <span class="text-xs block truncate text-muted-foreground">
                {{ srv.protocol.toUpperCase() }} · {{ srv.url }}
              </span>
            </span>
          </div>

          <!-- Normal Mode: Tap to browse, long-press for More actions -->
          <button
            v-else
            type="button"
            class="flex min-w-0 flex-1 cursor-pointer items-center gap-3 py-0.5 text-left"
            @click="handleRowClick(srv, $event)"
          >
            <span class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-muted text-primary">
              <LuCloud class="h-4.5 w-4.5" aria-hidden="true" />
            </span>
            <span class="min-w-0 flex-1">
              <span class="text-sm font-medium block truncate text-foreground">
                {{ srv.name }}
              </span>
              <span class="text-xs block truncate text-muted-foreground">
                {{ srv.protocol.toUpperCase() }} · {{ srv.url }}
              </span>
            </span>
          </button>

          <!-- Reorder Mode Trailing Up/Down Buttons -->
          <div v-if="reorderMode" class="flex shrink-0 items-center gap-0.5">
            <Button variant="ghost" size="icon-xs"
              :disabled="idx === 0"
              :aria-label="t('onlineSources.menu.moveUp')"
              :tooltip="t('onlineSources.menu.moveUp')"
              @click.stop="handleMove(srv, -1)"
            ><LuArrowUp class="size-3.5" /></Button>
            <Button variant="ghost" size="icon-xs"
              :disabled="idx === remoteSources.length - 1"
              :aria-label="t('onlineSources.menu.moveDown')"
              :tooltip="t('onlineSources.menu.moveDown')"
              @click.stop="handleMove(srv, 1)"
            ><LuArrowDown class="size-3.5" /></Button>
          </div>

          <!-- Normal Mode Trailing Actions -->
          <LuChevronRight
            v-else-if="exploreOnly"
            class="h-4 w-4 shrink-0 text-muted-foreground"
            aria-hidden="true"
          />
          <div v-else data-longpress-ignore class="flex shrink-0 items-center gap-0.5">
            <Button
              size="icon-sm"
              variant="ghost"
              :aria-label="t('common.moreActions')"
              :title="t('common.moreActions')"
              @click.stop="actionSheetSource = srv"
            >
              <LuMoreVertical class="size-4" aria-hidden="true" />
            </Button>
          </div>
        </div>
      </div>

      <!-- Server Shared Pool Libraries -->
      <template v-if="!reorderMode && poolLibraries.length > 0">
        <button
          v-if="poolLibraries.length > 1 && remoteSources.length === 0"
          type="button"
          class="flex min-h-13 w-full cursor-pointer items-center gap-3 rounded-t-lg border-b border-border px-4 py-2.5 text-left transition-colors hover:bg-muted"
          @click="emit('enter-pool', null)"
        >
          <span class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-secondary/70 text-secondary-foreground">
            <LuDatabase class="h-4.5 w-4.5" aria-hidden="true" />
          </span>
          <span class="min-w-0 flex-1">
            <span class="text-sm font-medium block truncate text-foreground">
              {{ t('domainUi.exploreAllPools') }} ({{ poolLibraries.length }})
            </span>
            <span class="text-xs block truncate text-muted-foreground">
              {{ t('domainUi.exploreAggregateRemoteHint') }}
            </span>
          </span>
          <LuChevronRight class="h-4 w-4 shrink-0 text-muted-foreground" aria-hidden="true" />
        </button>

        <button
          v-for="(lib, libIdx) in poolLibraries"
          :key="`pool-${lib.id}`"
          type="button"
          class="flex min-h-13 w-full cursor-pointer items-center gap-3 border-b px-4 py-2.5 text-left transition-colors hover:bg-muted"
          :class="[
            libIdx === 0 && remoteSources.length === 0 && poolLibraries.length === 1
              ? 'rounded-t-lg'
              : '',
            libIdx === poolLibraries.length - 1
              ? 'rounded-b-lg border-transparent'
              : 'border-border',
          ]"
          @click="emit('enter-pool', lib.id)"
        >
          <span class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-secondary/70 text-secondary-foreground">
            <LuLibrary class="h-4.5 w-4.5" aria-hidden="true" />
          </span>
          <span class="min-w-0 flex-1">
            <span class="text-sm font-medium block truncate text-foreground">
              {{ lib.name }}
            </span>
            <span class="text-xs block truncate text-muted-foreground">
              {{ t('domainUi.explorePoolGroup') }} · {{ lib.item_count }}
            </span>
          </span>
          <LuChevronRight class="h-4 w-4 shrink-0 text-muted-foreground" aria-hidden="true" />
        </button>
      </template>
    </div>

    <p
      v-if="reorderMode && remoteSources.length > 0"
      class="text-xs px-1 text-muted-foreground sm:hidden"
    >
      {{ t('domainUi.exploreReorderHint') }}
    </p>

    <!-- Remote Source Quick Actions -->
    <ActionBottomSheet
      v-if="actionSheetSource !== null"
      :open="actionSheetSource !== null"
      :title="actionSheetSource?.name || ''"
      :subtitle="actionSheetSource?.url || ''"
      :items="actionSheetItems"
      @close="actionSheetSource = null"
    />
  </section>
</template>
