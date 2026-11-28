<script setup lang="ts">
import { computed, ref, useId, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { LuX } from 'vue-icons-plus/lu'
import { useEscapeStack } from '@/composables/useEscapeStack'
import { useFocusTrap } from '@/composables/useFocusTrap'
import { stripAriaModalOnLeave } from '@/utils/dom'
import MdIconButton from './MdIconButton.vue'

export type MdSheetSize = 'sm' | 'md' | 'lg'

const props = withDefaults(
  defineProps<{
    open: boolean
    title?: string
    subtitle?: string
    size?: MdSheetSize
    closeOnBackdrop?: boolean
    hideClose?: boolean
    darkScheme?: boolean
    teleportTo?: string | HTMLElement | null
  }>(),
  {
    title: '',
    subtitle: '',
    size: 'md',
    closeOnBackdrop: true,
    hideClose: false,
    darkScheme: false,
    teleportTo: 'body',
  },
)

const emit = defineEmits<{
  close: []
}>()

const { t } = useI18n()
const escapeStack = useEscapeStack()
const sheetRef = ref<HTMLElement | null>(null)
const titleId = useId()
const subtitleId = useId()

useFocusTrap(sheetRef, () => props.open)

escapeStack.register(
  () => props.open,
  () => emit('close'),
)

const sizeClass = computed(() => {
  switch (props.size) {
    case 'sm':
      return 'sm:w-[360px]'
    case 'lg':
      return 'sm:w-[640px]'
    case 'md':
    default:
      return 'sm:w-[440px]'
  }
})
const resolvedTeleportTo = computed<string | HTMLElement>(() => props.teleportTo || 'body')

const dragOffsetY = ref(0)
const isDraggingSheet = ref(false)
let backdropPressedOnSelf = false
let dragStartY = 0
let dragStartX = 0
let dragStartTs = 0
let dragTracking = false

watch(
  () => props.open,
  () => {
    dragOffsetY.value = 0
    isDraggingSheet.value = false
    dragTracking = false
  },
)

function onBackdropPointerDown(ev: PointerEvent): void {
  backdropPressedOnSelf = ev.target === ev.currentTarget
}

function onBackdropClick(ev: MouseEvent): void {
  if (backdropPressedOnSelf && ev.target === ev.currentTarget && props.closeOnBackdrop) {
    emit('close')
  }
  backdropPressedOnSelf = false
}

function onHeaderTouchStart(ev: TouchEvent): void {
  if (typeof window === 'undefined' || window.innerWidth >= 600 || ev.touches.length !== 1) return
  const target = ev.target as HTMLElement | null
  if (target?.closest('button, a, input, select, textarea, [role="button"]')) return
  const touch = ev.touches[0]
  if (!touch) return
  dragStartY = touch.clientY
  dragStartX = touch.clientX
  dragStartTs = Date.now()
  dragTracking = true
  isDraggingSheet.value = false
}

function onHeaderTouchMove(ev: TouchEvent): void {
  if (!dragTracking || ev.touches.length !== 1) return
  const touch = ev.touches[0]
  if (!touch) return
  const dy = touch.clientY - dragStartY
  const dx = Math.abs(touch.clientX - dragStartX)
  if (!isDraggingSheet.value) {
    if (dx > 10 && dx > Math.abs(dy)) {
      dragTracking = false
      return
    }
    if (dy > 6) {
      isDraggingSheet.value = true
    } else {
      return
    }
  }
  if (ev.cancelable) {
    ev.preventDefault()
  }
  dragOffsetY.value = Math.max(0, dy)
}

function onHeaderTouchEnd(): void {
  if (!dragTracking) return
  dragTracking = false
  if (!isDraggingSheet.value) {
    dragOffsetY.value = 0
    return
  }
  const dy = dragOffsetY.value
  const elapsed = Math.max(1, Date.now() - dragStartTs)
  const velocity = dy / elapsed
  isDraggingSheet.value = false
  dragOffsetY.value = 0
  if (dy > 72 || (dy > 28 && velocity > 0.55)) {
    emit('close')
  }
}

const sheetInlineStyle = computed(() => {
  if (dragOffsetY.value <= 0) return undefined
  return {
    transform: `translateY(${Math.round(dragOffsetY.value)}px)`,
    transition: isDraggingSheet.value ? 'none' : undefined,
  }
})

defineExpose({
  sheetRef,
})
</script>

<template>
  <Teleport :to="resolvedTeleportTo">
    <Transition name="md-fade" @before-leave="stripAriaModalOnLeave">
      <div
        v-if="open"
        class="fixed inset-0 z-[var(--z-sheet)] flex items-end justify-center bg-scrim/32 sm:items-stretch sm:justify-end"
        @pointerdown="onBackdropPointerDown"
        @click="onBackdropClick"
      >
        <Transition name="md-sheet-adaptive" appear @before-leave="stripAriaModalOnLeave">
          <aside
            ref="sheetRef"
            role="dialog"
            :aria-modal="open ? 'true' : undefined"
            tabindex="-1"
            :aria-labelledby="title ? titleId : undefined"
            :aria-describedby="subtitle ? subtitleId : undefined"
            :style="sheetInlineStyle"
            class="safe-pb flex max-h-[min(85dvh,calc(100dvh-var(--safe-area-top)-0.75rem))] w-full flex-col overflow-hidden rounded-t-corner-xl bg-surface-container-low text-on-surface shadow-elevation-1 outline-none sm:h-full sm:max-h-none sm:max-w-[calc(100vw-3rem)] sm:rounded-t-corner-none sm:rounded-l-corner-lg sm:pr-[var(--safe-area-right)] sm:pb-[var(--safe-area-bottom)]"
            :class="[sizeClass, darkScheme ? 'md-scheme-dark' : '']"
          >
            <!-- Compact (<600px) bottom sheet drag handle + swipe-to-dismiss header zone -->
            <div
              class="touch-none select-none sm:touch-auto"
              @touchstart.passive="onHeaderTouchStart"
              @touchmove="onHeaderTouchMove"
              @touchend="onHeaderTouchEnd"
              @touchcancel="onHeaderTouchEnd"
            >
              <div class="flex justify-center pt-3 pb-1 sm:hidden" aria-hidden="true">
                <span class="h-1 w-8 rounded-corner-full bg-on-surface-variant/40" />
              </div>

              <!-- Sheet Header -->
              <div
                class="flex items-start justify-between gap-3 px-6 pt-3 pb-4 sm:pt-[calc(var(--safe-area-top)+1.5rem)]"
              >
                <div class="min-w-0">
                  <h3 :id="titleId" class="text-title-large text-on-surface">
                    {{ title }}
                  </h3>
                  <p
                    v-if="subtitle"
                    :id="subtitleId"
                    class="text-body-small mt-1 text-on-surface-variant"
                  >
                    {{ subtitle }}
                  </p>
                </div>
                <div class="flex shrink-0 items-center gap-1">
                  <slot name="headerActions" />
                  <MdIconButton
                    v-if="!hideClose"
                    size="sm"
                    :icon="LuX"
                    :aria-label="t('common.close')"
                    @click="emit('close')"
                  />
                </div>
              </div>
            </div>

            <div v-if="$slots.subheader" class="px-6 pb-3">
              <slot name="subheader" />
            </div>

            <div class="flex-1 overflow-y-auto px-6 pb-6">
              <slot />
            </div>

            <div
              v-if="$slots.footer"
              class="flex items-center justify-end gap-2 bg-surface-container px-6 py-4"
            >
              <slot name="footer" />
            </div>
          </aside>
        </Transition>
      </div>
    </Transition>
  </Teleport>
</template>
