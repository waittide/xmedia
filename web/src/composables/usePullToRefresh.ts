import { computed, ref, type Ref } from 'vue'

function findNearestScrollContainer(el: HTMLElement | null): HTMLElement | null {
  let node: HTMLElement | null = el
  while (node && node !== document.body) {
    const style = window.getComputedStyle(node)
    if (/(auto|scroll)/.test(style.overflowY)) {
      return node
    }
    node = node.parentElement
  }
  return document.scrollingElement instanceof HTMLElement ? document.scrollingElement : null
}

/**
 * Touch pull-to-refresh composable with horizontal-swipe lock, MD3 rubber-band
 * damping, and subtle haptic feedback on release.
 */
export function usePullToRefresh(
  anchorEl: Ref<HTMLElement | null>,
  refreshing: Ref<boolean>,
  onRefresh: () => Promise<void> | void,
  options?: {
    enabled?: Ref<boolean>
    threshold?: number
  },
) {
  const threshold = options?.threshold ?? 64
  const pullDistance = ref(0)
  const pulling = ref(false)

  let startX = 0
  let startY = 0
  let tracking = false
  let lockedHorizontal = false
  let activeScrollEl: HTMLElement | null = null

  const progress = computed(() => Math.min(1, pullDistance.value / threshold))
  const readyToRelease = computed(() => pullDistance.value >= threshold)

  function isEnabled(): boolean {
    return options?.enabled ? options.enabled.value : true
  }

  function hasScrolledNestedAncestor(target: Element | null, boundary: HTMLElement | null): boolean {
    let cur = target
    while (cur && cur !== boundary && cur !== document.body) {
      if (cur instanceof HTMLElement) {
        const style = window.getComputedStyle(cur)
        if (/(auto|scroll)/.test(style.overflowY) && cur.scrollHeight > cur.clientHeight + 1 && cur.scrollTop > 1) {
          return true
        }
      }
      cur = cur.parentElement
    }
    return false
  }

  function onTouchStart(ev: TouchEvent): void {
    if (!isEnabled() || refreshing.value || ev.touches.length !== 1) return
    if (typeof document !== 'undefined' && document.querySelector('[aria-modal="true"]')) return
    const target = ev.target instanceof Element ? ev.target : null
    if (
      target?.closest(
        '[data-sortable-handle], [data-sortable-active="true"], [role="slider"], input, textarea, select, [contenteditable="true"]',
      )
    ) {
      return
    }
    if (hasScrolledNestedAncestor(target, anchorEl.value)) return
    const scroller = findNearestScrollContainer(anchorEl.value)
    if (!scroller || scroller.scrollTop > 1) return

    activeScrollEl = scroller
    startX = ev.touches[0]!.clientX
    startY = ev.touches[0]!.clientY
    tracking = true
    lockedHorizontal = false
    pulling.value = false
    pullDistance.value = 0
  }

  function onTouchMove(ev: TouchEvent): void {
    if (!tracking || refreshing.value || ev.touches.length !== 1) return
    if (!activeScrollEl || activeScrollEl.scrollTop > 1) {
      tracking = false
      pulling.value = false
      pullDistance.value = 0
      return
    }

    const touch = ev.touches[0]!
    const dx = Math.abs(touch.clientX - startX)
    const dy = touch.clientY - startY

    if (!pulling.value) {
      if (dx > 12 && dx > Math.abs(dy)) {
        lockedHorizontal = true
        tracking = false
        return
      }
      if (dy <= 6) return
    }
    if (lockedHorizontal) return

    if (dy > 0) {
      pulling.value = true
      const damped = Math.min(112, dy * 0.48)
      pullDistance.value = damped
      if (damped > 8 && ev.cancelable) {
        ev.preventDefault()
      }
    } else {
      pulling.value = false
      pullDistance.value = 0
    }
  }

  function onTouchEnd(): void {
    if (!tracking && !pulling.value) return
    const shouldTrigger = pullDistance.value >= threshold && !refreshing.value && isEnabled()
    tracking = false
    pulling.value = false
    pullDistance.value = 0
    activeScrollEl = null

    if (shouldTrigger) {
      if (typeof navigator !== 'undefined' && typeof navigator.vibrate === 'function') {
        navigator.vibrate(10)
      }
      void onRefresh()
    }
  }

  return {
    pullDistance,
    pulling,
    progress,
    readyToRelease,
    onTouchStart,
    onTouchMove,
    onTouchEnd,
  }
}
