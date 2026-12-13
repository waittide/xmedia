<script setup lang="ts">
import { computed, inject, ref, useAttrs, type HTMLAttributes } from 'vue'
import { useI18n } from 'vue-i18n'
import { DialogClose, DialogContent, DialogOverlay, DialogPortal } from 'reka-ui'
import { DIALOG_OPEN_KEY } from '../dialog/context'
import { LuX } from 'vue-icons-plus/lu'
import { useMobilePage } from '../useMobilePage'
import { cn } from '@/lib/utils'

defineOptions({ inheritAttrs: false })

const props = withDefaults(
  defineProps<{
    side?: 'right' | 'left' | 'bottom' | 'top' | 'responsive'
    mobilePage?: boolean
    showCloseButton?: boolean
    disableClose?: boolean
    zClass?: string
    to?: string | HTMLElement | null
    class?: HTMLAttributes['class']
  }>(),
  { side: 'right', mobilePage: undefined, showCloseButton: true, disableClose: false, zClass: 'z-[var(--z-sheet)]', to: undefined },
)
const { t } = useI18n()
const isOpen = inject(DIALOG_OPEN_KEY, ref(true))
const page = useMobilePage(
  isOpen,
  () => props.side === 'responsive' ? props.mobilePage : false,
  () => !props.disableClose,
)
const attrs = useAttrs()
const forwardedAttrs = computed(() => {
  const { class: _cls, ...rest } = attrs
  return rest
})

const sideClasses: Record<string, string> = {
  right:
    'inset-y-0 right-0 h-full w-full sm:max-w-md border-l data-[state=closed]:slide-out-to-right data-[state=open]:slide-in-from-right',
  left:
    'inset-y-0 left-0 h-full w-3/4 max-w-xs border-r data-[state=closed]:slide-out-to-left data-[state=open]:slide-in-from-left',
  bottom:
    'inset-x-0 bottom-[var(--keyboard-inset,0px)] max-h-[min(88dvh,calc(100dvh-var(--keyboard-inset,0px)-var(--safe-area-top)-0.75rem))] border-t rounded-t-xl data-[state=closed]:slide-out-to-bottom data-[state=open]:slide-in-from-bottom',
  top:
    'inset-x-0 top-0 border-b data-[state=closed]:slide-out-to-top data-[state=open]:slide-in-from-top',
  responsive:
    'inset-x-0 bottom-[var(--keyboard-inset,0px)] max-h-[min(88dvh,calc(100dvh-var(--keyboard-inset,0px)-var(--safe-area-top)-0.75rem))] border-t rounded-t-xl sm:inset-x-auto sm:inset-y-0 sm:right-0 sm:bottom-0 sm:h-full sm:max-h-none sm:w-full sm:max-w-lg sm:rounded-none sm:border-t-0 sm:border-l',
}

// Applied AFTER props.class so caller utility overrides like `p-0` never wipe out
// Android/iOS notch, status bar, or gesture bar safe-area insets.
const safeAreaClasses: Record<string, string> = {
  right: 'pt-[var(--safe-area-top)] pb-[var(--safe-area-bottom)] pr-[var(--safe-area-right)]',
  left: 'pt-[var(--safe-area-top)] pb-[var(--safe-area-bottom)] pl-[var(--safe-area-left)]',
  bottom: 'pb-[var(--safe-area-bottom)] pl-[var(--safe-area-left)] pr-[var(--safe-area-right)]',
  top: 'pt-[var(--safe-area-top)] pl-[var(--safe-area-left)] pr-[var(--safe-area-right)]',
  responsive:
    'pb-[var(--safe-area-bottom)] pl-[var(--safe-area-left)] pr-[var(--safe-area-right)] sm:pt-[var(--safe-area-top)] sm:pl-0',
}

function handleOpenAutoFocus(ev: Event): void {
  if (typeof window !== 'undefined' && window.matchMedia?.('(pointer: coarse)').matches) {
    ev.preventDefault()
  }
}

const closeButtonTopClass = computed(() => {
  switch (props.side) {
    case 'left':
    case 'right':
    case 'top':
      return 'top-[calc(0.5rem+var(--safe-area-top))]'
    case 'responsive':
      return 'top-2 sm:top-[calc(0.5rem+var(--safe-area-top))]'
    default:
      return 'top-2'
  }
})
</script>

<template>
  <DialogPortal :to="to ?? undefined">
    <DialogOverlay
      v-if="!page"
      data-slot="sheet-overlay"
      :class="
        cn(
          'data-[state=open]:animate-in data-[state=closed]:animate-out data-[state=closed]:fade-out-0 data-[state=open]:fade-in-0 fixed inset-0 bg-black/50 backdrop-blur-[1px]',
          zClass,
        )
      "
    />
    <DialogContent
      v-bind="forwardedAttrs"
      data-slot="sheet-content"
      :data-mobile-page="page ? '' : undefined"
      :role="page ? 'main' : 'dialog'"
      :aria-modal="isOpen && !page ? 'true' : undefined"
      :aria-describedby="undefined"
      :class="
        cn(
          'bg-background text-foreground data-[state=open]:animate-in data-[state=closed]:animate-out fixed flex min-w-0 flex-col wrap-anywhere border-border shadow-lg transition ease-in-out data-[state=closed]:duration-150 data-[state=open]:duration-200 overflow-hidden',
          zClass,
          sideClasses[side],
          props.class,
          safeAreaClasses[side],
        )
      "
      @open-auto-focus="handleOpenAutoFocus"
      @pointer-down-outside="(e) => { if (page || disableClose) e.preventDefault() }"
      @interact-outside="(e) => { if (page || disableClose) e.preventDefault() }"
      @escape-key-down="(e) => { if (disableClose) e.preventDefault() }"
    >
      <slot />
      <span ref="pageAnchor" hidden />
      <DialogClose
        v-if="!page && showCloseButton && !disableClose"
        :class="
          cn(
            'ring-offset-background focus:ring-ring absolute right-[calc(0.5rem+var(--safe-area-right))] inline-flex size-10 items-center justify-center rounded-full hover:bg-muted opacity-70 transition-opacity hover:opacity-100 focus:ring-2 focus:ring-offset-2 focus:outline-hidden cursor-pointer',
            closeButtonTopClass,
          )
        "
        :aria-label="t('common.close')"
      >
        <LuX class="size-4" />
      </DialogClose>
    </DialogContent>
  </DialogPortal>
</template>
