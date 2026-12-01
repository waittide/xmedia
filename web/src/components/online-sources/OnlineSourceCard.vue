<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { LuGripVertical, LuMoreVertical } from 'vue-icons-plus/lu'
import { useLongPress } from '@/composables/useLongPress'
import AppCheckbox from '@/components/ui/AppCheckbox.vue'
import MdSwitch from '@/components/ui/MdSwitch.vue'
import type { OnlineSourceSummaryDto } from './types'

const props = defineProps<{
  domainLabel: string
  source: OnlineSourceSummaryDto
  totalCount: number
  selectionMode: boolean
  selected: boolean
  canReorder: boolean
  dragging: boolean
  dropIndicator: 'before' | 'after' | null
  busy: boolean
  menuOpen: boolean
}>()

const emit = defineEmits<{
  'toggle-select': [shiftKey: boolean]
  'toggle-enabled': [enabled: boolean]
  'toggle-menu': [ev: MouseEvent]
  'open-actions': []
  'drag-start': [ev: DragEvent]
  'drag-over': [ev: DragEvent]
  'drag-leave': [ev: DragEvent]
  drop: [ev: DragEvent]
  'drag-end': []
}>()

const { t } = useI18n()

const longPress = useLongPress(
  () => {
    emit('open-actions')
  },
  {
    disabled: () => props.selectionMode || props.busy,
  },
)

function handleCardClick(ev: MouseEvent): void {
  if (longPress.consumeSuppressedClick(ev)) return
  if (props.selectionMode) {
    emit('toggle-select', ev.shiftKey)
  }
}
</script>

<template>
  <div
    :draggable="canReorder"
    class="relative flex h-12 items-center justify-between gap-2.5 px-4 transition-colors duration-150 ease-standard"
    :class="[
      selectionMode
        ? selected
          ? 'cursor-pointer select-none bg-secondary-container/45'
          : 'cursor-pointer select-none hover:bg-surface-container'
        : 'hover:bg-surface-container',
      !source.enabled && !selected ? 'opacity-60' : '',
      dragging ? 'opacity-40 bg-surface-container-high' : '',
    ]"
    @click="handleCardClick"
    @touchstart.passive="longPress.onTouchStart(undefined, $event)"
    @touchmove.passive="longPress.onTouchMove($event)"
    @touchend="longPress.onTouchEnd()"
    @touchcancel="longPress.onTouchCancel()"
    @contextmenu="longPress.onContextMenu(undefined, $event)"
    @dragstart="emit('drag-start', $event)"
    @dragover="emit('drag-over', $event)"
    @dragleave="emit('drag-leave', $event)"
    @drop="emit('drop', $event)"
    @dragend="emit('drag-end')"
  >
    <div
      v-if="dropIndicator === 'before'"
      class="pointer-events-none absolute top-0 right-3 left-3 h-0.5 rounded-corner-full bg-primary"
    />
    <div
      v-if="dropIndicator === 'after'"
      class="pointer-events-none absolute right-3 bottom-0 left-3 h-0.5 rounded-corner-full bg-primary"
    />

    <div class="flex min-w-0 flex-1 items-center gap-2.5">
      <div v-if="selectionMode" class="flex shrink-0 items-center">
        <AppCheckbox :model-value="selected" :aria-label="source.name" />
      </div>
      <div
        v-else-if="totalCount > 1"
        class="hidden h-7 w-5 shrink-0 items-center justify-center rounded-corner-xs text-on-surface-variant transition-colors sm:flex"
        :class="
          canReorder
            ? 'cursor-grab hover:text-on-surface active:cursor-grabbing'
            : 'cursor-not-allowed opacity-38'
        "
        :title="
          canReorder
            ? t('onlineSources.card.dragTitle', { domain: domainLabel })
            : t('onlineSources.card.dragDisabledTitle')
        "
      >
        <LuGripVertical class="h-4 w-4" aria-hidden="true" />
      </div>

      <span
        class="text-body-large min-w-0 flex-1 truncate text-on-surface"
        :title="source.name"
      >
        {{ source.name }}
      </span>
    </div>

    <div v-if="selectionMode" class="flex shrink-0 items-center">
      <MdSwitch
        :model-value="source.enabled"
        disabled
        class="pointer-events-none"
        :aria-label="source.name"
      />
    </div>

    <div v-else class="flex shrink-0 items-center gap-2" @mousedown.stop>
      <span class="h-5 w-px shrink-0 bg-outline-variant/45" aria-hidden="true" />

      <MdSwitch
        :model-value="source.enabled"
        :disabled="busy"
        :title="
          source.enabled
            ? t('onlineSources.card.disableAction', { domain: domainLabel })
            : t('onlineSources.card.enableAction', { domain: domainLabel })
        "
        :aria-label="
          `${source.name} · ${
            source.enabled
              ? t('onlineSources.card.disableAction', { domain: domainLabel })
              : t('onlineSources.card.enableAction', { domain: domainLabel })
          }`
        "
        @update:model-value="(val) => emit('toggle-enabled', val)"
      />

      <button
        type="button"
        class="md-icon-btn md-icon-btn-sm md-state"
        :aria-expanded="menuOpen"
        aria-haspopup="menu"
        :title="t('onlineSources.card.moreAction')"
        :aria-label="`${source.name} · ${t('onlineSources.card.moreAction')}`"
        @click.stop="emit('toggle-menu', $event)"
      >
        <LuMoreVertical class="h-4 w-4" aria-hidden="true" />
      </button>
    </div>
  </div>
</template>
