import { computed, provide, ref, useTemplateRef, watchEffect, type InjectionKey, type Ref } from 'vue'

export const pageBackKey: InjectionKey<Readonly<Ref<boolean>>> = Symbol('pageBack')

/** Retain the same form, focus scope and history entry when a panel grows or rotates. */
export function useMobilePage(
  open: Ref<boolean>,
  mode: () => boolean | undefined,
  canClose: () => boolean,
) {
  const compact = ref(false)
  watchEffect(onCleanup => {
    if (!open.value || typeof window === 'undefined') return
    const query = window.matchMedia(
      '(max-width: 599.98px), (pointer: coarse) and (max-height: 500px) and (max-width: 959px)',
    )
    const update = () => { compact.value = query.matches }
    update()
    query.addEventListener('change', update)
    onCleanup(() => query.removeEventListener('change', update))
  })

  const pageAnchor = useTemplateRef<HTMLElement>('pageAnchor')
  const tall = ref(false)
  const page = computed(() => compact.value && (mode() ?? tall.value))
  provide(pageBackKey, computed(() => page.value && canClose()))

  watchEffect(onCleanup => {
    const panel = pageAnchor.value?.parentElement
    if (!open.value || !compact.value || !panel) {
      tall.value = false
      return
    }
    if (mode() !== undefined || tall.value) return
    // Keep the page stable when a section is collapsed or the keyboard opens.
    const measure = () => {
      const available = window.visualViewport?.height ?? window.innerHeight
      if (
        panel.offsetHeight >= available * 0.75 &&
        panel.querySelector(':scope > [data-slot="dialog-header"], :scope > [data-slot="sheet-header"]')
      ) {
        tall.value = true
      }
    }
    const observer = new ResizeObserver(measure)
    observer.observe(panel)
    window.visualViewport?.addEventListener('resize', measure)
    window.addEventListener('resize', measure)
    measure()
    onCleanup(() => {
      observer.disconnect()
      window.visualViewport?.removeEventListener('resize', measure)
      window.removeEventListener('resize', measure)
    })
  }, { flush: 'post' })
  return page
}
