<script setup lang="ts">
import {
  computed,
  onBeforeUnmount,
  onMounted,
  ref,
  shallowRef,
  watch,
  type Component,
} from 'vue'
import { useI18n } from 'vue-i18n'
import { LuArrowLeft } from 'vue-icons-plus/lu'
import { Button, Sheet, SheetContent, SheetDescription, SheetFooter, SheetHeader, SheetTitle } from '@/components/ui'
type MdSheetSize = 'sm' | 'md' | 'lg' | 'xl'
import { useEscapeStack } from '@/composables/useEscapeStack'
import {
  usePageFocusOwnership,
  type PageFocusClaimCause,
} from '@/composables/usePageFocusOwnership'

export type ImmersiveTapMode = 'center-zone' | 'full-stage' | 'disabled'

const INTERACTIVE_SELECTOR =
  'button, a, input, select, textarea, label, [role="button"], [role="combobox"], [role="slider"], [role="menuitem"], [role="tab"], [data-immersive-ignore]'

const props = withDefaults(
  defineProps<{
    title?: string
    subtitle?: string
    /** Apply `.md-scheme-dark` to stage & HUD (e.g. cinema video player). */
    darkScheme?: boolean
    /** Render inside a parent container (e.g. portrait 16:9 video box) instead of fixed full-viewport. */
    contained?: boolean
    stageBgClass?: string
    /** Controlled HUD visibility. Omit for internal auto-hide management. */
    hudVisible?: boolean
    autoHide?: boolean
    /** Auto-hide delay in ms (MD3 immersive spec: 2500–3000ms). */
    autoHideDelayMs?: number
    /** Externally lock HUD visible (e.g. while paused, buffering, or menu open). */
    lockHud?: boolean
    /** Hide mouse cursor on stage while HUD is hidden (ideal for video playback). */
    hideCursorWhenIdle?: boolean
    showBack?: boolean
    backLabel?: string
    /** Tap behavior on stage: `center-zone` (25% prev / 50% HUD / 25% next), `full-stage` (toggle HUD), or `disabled`. */
    centerTapMode?: ImmersiveTapMode
    /** Single mutually-exclusive active sheet key (e.g. `'toc' | 'settings' | 'episodes' | null`). */
    activeSheet?: string | null
    sheetTitle?: string
    sheetSubtitle?: string
    sheetSize?: MdSheetSize
    sheetTeleportTo?: string | HTMLElement | null
    /** Controlled transient centered OSD message. */
    osdText?: string | null
    osdIcon?: Component
    /** Register Escape handler with priority: close sheet -> hide HUD -> exit. */
    escapeToExit?: boolean
  }>(),
  {
    title: '',
    subtitle: '',
    darkScheme: false,
    contained: false,
    stageBgClass: '',
    hudVisible: undefined,
    autoHide: true,
    autoHideDelayMs: 2800,
    lockHud: false,
    hideCursorWhenIdle: false,
    showBack: true,
    backLabel: '',
    centerTapMode: 'center-zone',
    activeSheet: null,
    sheetTitle: '',
    sheetSubtitle: '',
    sheetSize: 'md',
    sheetTeleportTo: undefined,
    osdText: null,
    osdIcon: undefined,
    escapeToExit: true,
  },
)

const emit = defineEmits<{
  back: []
  exit: []
  'update:hudVisible': [visible: boolean]
  'update:activeSheet': [sheet: string | null]
  'tap-prev': []
  'tap-next': []
  'stage-tap': [ev: MouseEvent]
}>()

const { t } = useI18n()
const escapeStack = useEscapeStack()

const stageRef = ref<HTMLElement | null>(null)
const headerRef = ref<HTMLElement | null>(null)
const footerRef = ref<HTMLElement | null>(null)

const internalHudVisible = ref(true)
const pointerInHud = ref(false)
const internalOsdText = ref<string | null>(null)
const internalOsdIcon = shallowRef<Component | undefined>(undefined)

let hideTimer: ReturnType<typeof setTimeout> | null = null
let osdTimer: ReturnType<typeof setTimeout> | null = null

const isControlledHud = computed(() => props.hudVisible !== undefined)
const isHudVisible = computed(() =>
  isControlledHud.value ? Boolean(props.hudVisible) : internalHudVisible.value,
)
const isSheetOpen = computed(() => Boolean(props.activeSheet))

const { reclaimFocus: reclaimStageFocus } = usePageFocusOwnership(stageRef, {
  isBlocked: () => isSheetOpen.value,
})

function reclaimFocus(cause: PageFocusClaimCause = 'manual'): void {
  reclaimStageFocus(cause)
}

const resolvedBackLabel = computed(() => props.backLabel || t('common.back'))

const resolvedStageBgClass = computed(() => {
  if (props.stageBgClass) return props.stageBgClass
  return props.darkScheme ? 'bg-black text-white' : 'bg-muted text-foreground'
})

const hudBarClass = computed(() =>
  props.darkScheme
    ? 'bg-black/75 text-white border-white/10 backdrop-blur-md'
    : 'bg-background/95 text-foreground border-border shadow-xs backdrop-blur-md',
)

const activeOsdText = computed(() => props.osdText || internalOsdText.value)
const activeOsdIcon = computed(() => (props.osdText ? props.osdIcon : internalOsdIcon.value))

const cursorHidden = computed(
  () => props.hideCursorWhenIdle && !isHudVisible.value && !isSheetOpen.value,
)

function hasOpenHudPopup(): boolean {
  const checkContainer = (el: HTMLElement | null): boolean =>
    Boolean(el?.querySelector('[aria-expanded="true"]'))
  return checkContainer(headerRef.value) || checkContainer(footerRef.value)
}

const isHudLocked = computed(() => props.lockHud || pointerInHud.value || isSheetOpen.value)

function clearHideTimer(): void {
  if (hideTimer !== null) {
    clearTimeout(hideTimer)
    hideTimer = null
  }
}

function setHudVisible(next: boolean): void {
  if (!isControlledHud.value) {
    internalHudVisible.value = next
  }
  emit('update:hudVisible', next)
}

function scheduleAutoHide(): void {
  clearHideTimer()
  if (!props.autoHide || !isHudVisible.value || isHudLocked.value) return
  const delay = Math.max(800, props.autoHideDelayMs)
  hideTimer = setTimeout(() => {
    hideTimer = null
    if (!props.autoHide || isHudLocked.value || hasOpenHudPopup()) {
      scheduleAutoHide()
      return
    }
    setHudVisible(false)
  }, delay)
}

function showHud(): void {
  setHudVisible(true)
  scheduleAutoHide()
}

function hideHud(): void {
  clearHideTimer()
  setHudVisible(false)
}

function toggleHud(): void {
  if (isHudVisible.value) {
    hideHud()
  } else {
    showHud()
  }
}

function resetHudTimer(): void {
  if (isHudVisible.value) {
    scheduleAutoHide()
  }
}

function closeSheet(): void {
  if (props.activeSheet !== null) {
    emit('update:activeSheet', null)
  }
}

function showOsd(
  text: string,
  opts?: {
    icon?: Component
    durationMs?: number
  },
): void {
  if (osdTimer !== null) {
    clearTimeout(osdTimer)
    osdTimer = null
  }
  internalOsdText.value = text
  internalOsdIcon.value = opts?.icon
  osdTimer = setTimeout(() => {
    osdTimer = null
    internalOsdText.value = null
    internalOsdIcon.value = undefined
  }, opts?.durationMs ?? 1200)
}

function handleHudPointerEnter(ev: PointerEvent): void {
  if (ev.pointerType !== 'mouse') {
    scheduleAutoHide()
    return
  }
  pointerInHud.value = true
  clearHideTimer()
}

function handleHudPointerLeave(ev: PointerEvent): void {
  if (ev.pointerType !== 'mouse') return
  pointerInHud.value = false
  scheduleAutoHide()
}

function handleStagePointerMove(ev: PointerEvent): void {
  if (ev.pointerType !== 'mouse' || !props.autoHide) return
  if (!isHudVisible.value) {
    showHud()
  } else {
    scheduleAutoHide()
  }
}

function handleStageClick(ev: MouseEvent): void {
  if (props.centerTapMode === 'disabled') return
  const target = ev.target as HTMLElement | null
  if (!target) return
  if (
    headerRef.value?.contains(target) ||
    footerRef.value?.contains(target) ||
    target.closest(INTERACTIVE_SELECTOR)
  ) {
    return
  }
  const activeSelection = target.ownerDocument?.getSelection?.()?.toString().trim()
  if (activeSelection && activeSelection.length > 0) {
    return
  }

  emit('stage-tap', ev)

  if (props.centerTapMode === 'full-stage') {
    toggleHud()
    return
  }

  const stage = stageRef.value
  if (!stage) {
    toggleHud()
    return
  }
  const rect = stage.getBoundingClientRect()
  if (rect.width <= 0) {
    toggleHud()
    return
  }
  const ratio = (ev.clientX - rect.left) / rect.width
  if (ratio < 0.25) {
    emit('tap-prev')
  } else if (ratio > 0.75) {
    emit('tap-next')
  } else {
    toggleHud()
  }
}

function handleBackClick(): void {
  emit('back')
}

watch(
  [isHudVisible, isHudLocked, () => props.autoHide, () => props.autoHideDelayMs],
  ([visible, locked, auto], prev) => {
    if (visible && auto && !locked) {
      scheduleAutoHide()
    } else {
      clearHideTimer()
    }
    const wasVisible = prev?.[0]
    if (!visible && wasVisible && typeof document !== 'undefined') {
      const active = document.activeElement
      if (
        active instanceof HTMLElement &&
        (headerRef.value?.contains(active) || footerRef.value?.contains(active))
      ) {
        reclaimStageFocus('hud-hide')
      }
    }
  },
  { immediate: true },
)

onMounted(() => {
  // Lowest priority inside the immersive view: MdSheet/MdMenu/MdDialog push above this when open.
  escapeStack.push(() => {
    if (isSheetOpen.value) {
      closeSheet()
      return true
    }
    if (isHudVisible.value && props.autoHide) {
      hideHud()
      return true
    }
    if (props.escapeToExit) {
      emit('exit')
      emit('back')
      return true
    }
    return false
  }, { syncHistory: false })
})

onBeforeUnmount(() => {
  clearHideTimer()
  if (osdTimer !== null) {
    clearTimeout(osdTimer)
    osdTimer = null
  }
})

defineExpose({
  showHud,
  hideHud,
  toggleHud,
  resetHudTimer,
  showOsd,
  closeSheet,
  reclaimFocus,
})
</script>

<template>
  <div
    ref="stageRef"
    tabindex="-1"
    class="relative flex flex-col overflow-hidden outline-none select-none"
    :class="[
      contained ? 'h-full w-full' : 'h-dvh w-screen',
      darkScheme ? 'dark md-scheme-dark' : '',
      resolvedStageBgClass,
      cursorHidden ? 'cursor-none' : '',
    ]"
    @pointermove="handleStagePointerMove"
    @click="handleStageClick"
  >
    <!-- Content Stage -->
    <div class="relative h-full w-full flex-1 overflow-hidden">
      <slot :hud-visible="isHudVisible" :toggle-hud="toggleHud" :show-hud="showHud" />
    </div>

    <!-- Floating Top HUD Bar (budget <= 5 controls; keeps <header> mounted for combobox/title queries) -->
    <header
      ref="headerRef"
      :aria-hidden="!isHudVisible"
      :inert="!isHudVisible"
      class="right-0 left-0 top-0 z-[var(--z-base-overlay)] transition-[opacity,transform] duration-200"
      :class="[
        contained
          ? 'absolute bg-gradient-to-b from-black/80 via-black/40 to-transparent text-white'
          : ['safe-pt safe-px fixed', hudBarClass],
        isHudVisible
          ? 'translate-y-0 opacity-100'
          : 'pointer-events-none -translate-y-2 opacity-0',
      ]"
      @pointerenter="handleHudPointerEnter"
      @pointerleave="handleHudPointerLeave"
      @click.stop
    >
      <div
        class="flex items-center justify-between"
        :class="contained ? 'h-11 gap-2 px-2' : 'h-14 gap-3 px-3 sm:px-4'"
      >
        <div class="flex min-w-0 items-center gap-2">
          <Button
            v-if="showBack"
            variant="ghost"
            size="sm"
            :aria-label="resolvedBackLabel"
            class="shrink-0 px-2 sm:px-3"
            @click="handleBackClick"
          >
            <LuArrowLeft class="size-4" />
            <span class="hidden sm:inline">{{ resolvedBackLabel }}</span>
          </Button>

          <div v-if="title || subtitle || $slots['header-meta']" class="min-w-0">
            <div class="flex items-center gap-2">
              <span v-if="title" class="text-sm font-semibold truncate text-foreground">
                {{ title }}
              </span>
              <slot name="header-meta" />
            </div>
            <p v-if="subtitle && !contained" class="text-xs truncate text-muted-foreground">
              {{ subtitle }}
            </p>
          </div>
        </div>

        <!-- Right HUD Controls (<= 4 items; supports header button[role="combobox"]) -->
        <div
          v-if="$slots['header-controls']"
          class="flex shrink-0 items-center gap-1.5"
        >
          <slot name="header-controls" :hide-hud="hideHud" :reset-timer="resetHudTimer" />
        </div>
      </div>
    </header>

    <!-- Floating Bottom HUD Bar (budget <= 6 controls) -->
    <footer
      v-if="$slots.footer"
      ref="footerRef"
      :aria-hidden="!isHudVisible"
      :inert="!isHudVisible"
      class="right-0 bottom-0 left-0 z-[var(--z-base-overlay)] transition-[opacity,transform] duration-200"
      :class="[
        contained
          ? 'absolute bg-gradient-to-t from-black/85 via-black/45 to-transparent text-white'
          : ['safe-pb safe-px fixed', hudBarClass],
        isHudVisible
          ? 'translate-y-0 opacity-100'
          : 'pointer-events-none translate-y-2 opacity-0',
      ]"
      @pointerenter="handleHudPointerEnter"
      @pointerleave="handleHudPointerLeave"
      @click.stop
    >
      <div :class="contained ? 'px-2.5 pb-1.5 pt-2' : 'px-3 py-2.5 sm:px-4'">
        <slot name="footer" :hide-hud="hideHud" :reset-timer="resetHudTimer" />
      </div>
    </footer>

    <!-- Transient Centered OSD Feedback (seek / volume / speed / page) -->
    <Transition name="md-fade">
      <div
        v-if="activeOsdText"
        role="status"
        aria-live="polite"
        class="pointer-events-none top-1/2 left-1/2 z-[var(--z-base-overlay)] flex -translate-x-1/2 -translate-y-1/2 items-center gap-2 rounded-full bg-popover/95 border border-border px-4 py-2 text-popover-foreground shadow-md"
        :class="contained ? 'absolute' : 'fixed'"
      >
        <component :is="activeOsdIcon" v-if="activeOsdIcon" class="h-4 w-4 shrink-0" aria-hidden="true" />
        <span class="text-xs font-medium whitespace-nowrap tabular-nums">{{ activeOsdText }}</span>
      </div>
    </Transition>

    <!-- Optional Stage Overlay (buffering / error / playback prompt) -->
    <slot name="overlay" />

    <!-- Single Mutually-Exclusive Sheet (Side Sheet >=600px / Bottom Sheet <600px) -->
    <Sheet v-if="$slots.sheet" :open="isSheetOpen" @update:open="(v) => { if (!v) closeSheet() }">
      <SheetContent
        side="responsive"
        :to="sheetTeleportTo ?? undefined"
        class="p-0"
        :class="[
          darkScheme ? 'dark md-scheme-dark' : '',
          sheetSize === 'sm' ? 'sm:max-w-sm' : sheetSize === 'lg' ? 'sm:max-w-xl' : sheetSize === 'xl' ? 'sm:max-w-2xl' : 'sm:max-w-md',
        ]"
      >
        <SheetHeader v-if="sheetTitle || sheetSubtitle || $slots['sheet-header-actions']" class="flex-row items-center justify-between gap-2 pr-10">
          <div class="min-w-0">
            <SheetTitle v-if="sheetTitle" class="truncate">{{ sheetTitle }}</SheetTitle>
            <SheetDescription v-if="sheetSubtitle" class="truncate">{{ sheetSubtitle }}</SheetDescription>
          </div>
          <div v-if="$slots['sheet-header-actions']" class="flex shrink-0 items-center gap-1">
            <slot name="sheet-header-actions" :active-sheet="activeSheet" :close="closeSheet" />
          </div>
        </SheetHeader>
        <div v-if="$slots['sheet-subheader']" class="border-b border-border px-5 py-2.5 shrink-0">
          <slot name="sheet-subheader" :active-sheet="activeSheet" :close="closeSheet" />
        </div>
        <div class="flex-1 overflow-y-auto p-5">
          <slot name="sheet" :active-sheet="activeSheet" :close="closeSheet" />
        </div>
        <SheetFooter v-if="$slots['sheet-footer']">
          <slot name="sheet-footer" :active-sheet="activeSheet" :close="closeSheet" />
        </SheetFooter>
      </SheetContent>
    </Sheet>
  </div>
</template>
