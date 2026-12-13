<script setup lang="ts">
import { computed, inject, ref, useAttrs, type HTMLAttributes } from 'vue'
import { useI18n } from 'vue-i18n'
import { DialogClose, DialogContent, DialogOverlay, DialogPortal } from 'reka-ui'
import { DIALOG_OPEN_KEY } from './context'
import { LuX } from 'vue-icons-plus/lu'
import { useMobilePage } from '../useMobilePage'
import { cn } from '@/lib/utils'

defineOptions({ inheritAttrs: false })

const props = withDefaults(
  defineProps<{
    class?: HTMLAttributes['class']
    mobilePage?: boolean
    showCloseButton?: boolean
    disableClose?: boolean
    zClass?: string
    to?: string | HTMLElement | null
  }>(),
  { mobilePage: undefined, showCloseButton: true, disableClose: false, zClass: 'z-[var(--z-modal)]', to: undefined },
)
const { t } = useI18n()
const isOpen = inject(DIALOG_OPEN_KEY, ref(true))
const page = useMobilePage(
  isOpen,
  () => props.mobilePage,
  () => !props.disableClose,
)
const attrs = useAttrs()
const forwardedAttrs = computed(() => {
  const { class: _cls, ...rest } = attrs
  return rest
})

function handleOpenAutoFocus(ev: Event): void {
  if (typeof window !== 'undefined' && window.matchMedia?.('(pointer: coarse)').matches) {
    ev.preventDefault()
  }
}
</script>

<template>
  <DialogPortal :to="to ?? undefined">
    <DialogOverlay
      v-if="!page"
      data-slot="dialog-overlay"
      :class="
        cn(
          'data-[state=open]:animate-in data-[state=closed]:animate-out data-[state=closed]:fade-out-0 data-[state=open]:fade-in-0 fixed inset-0 bg-black/50 backdrop-blur-[1px]',
          zClass,
        )
      "
    />
    <DialogContent
      v-bind="forwardedAttrs"
      data-slot="dialog-content"
      :data-mobile-page="page ? '' : undefined"
      :role="page ? 'main' : 'dialog'"
      :aria-modal="isOpen && !page ? 'true' : undefined"
      :aria-describedby="undefined"
      :class="
        cn(
          'bg-background text-foreground data-[state=open]:animate-in data-[state=closed]:animate-out data-[state=closed]:fade-out-0 data-[state=open]:fade-in-0 data-[state=closed]:zoom-out-95 data-[state=open]:zoom-in-95 fixed top-[calc((100dvh-var(--keyboard-inset,0px)+var(--safe-area-top)-var(--safe-area-bottom))/2)] left-[calc((100%+var(--safe-area-left)-var(--safe-area-right))/2)] grid grid-cols-1 wrap-anywhere w-[calc(100%-var(--safe-area-left)-var(--safe-area-right)-2rem)] max-w-lg translate-x-[-50%] translate-y-[-50%] gap-4 rounded-lg border border-border p-4 sm:p-6 shadow-lg duration-150 max-h-[min(90dvh,calc(100dvh-var(--keyboard-inset,0px)-var(--safe-area-top)-var(--safe-area-bottom)-1.5rem))] overflow-y-auto overscroll-contain',
          zClass,
          showCloseButton && !disableClose && '[&>[data-slot=dialog-header]]:pr-10',
          props.class,
          page && 'translate-x-0 translate-y-0',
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
        class="ring-offset-background focus:ring-ring data-[state=open]:bg-accent data-[state=open]:text-muted-foreground absolute top-2 right-2 inline-flex size-10 items-center justify-center rounded-full hover:bg-muted opacity-70 transition-opacity hover:opacity-100 focus:ring-2 focus:ring-offset-2 focus:outline-hidden disabled:pointer-events-none cursor-pointer"
        :aria-label="t('common.close')"
      >
        <LuX class="size-4" />
      </DialogClose>
    </DialogContent>
  </DialogPortal>
</template>
