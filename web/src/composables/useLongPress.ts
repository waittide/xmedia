import { onBeforeUnmount } from 'vue'

export interface LongPressOptions {
  delay?: number
  moveThreshold?: number
  disabled?: () => boolean
}

/**
 * Unifies touch long-press (with movement cancel threshold & subtle haptic pulse)
 * and desktop right-click contextmenu into a single trigger handler.
 */
export function useLongPress<T = void>(
  onTrigger: (payload: T, ev: Event) => void,
  options: LongPressOptions = {},
) {
  const delay = options.delay ?? 460
  const moveThreshold = options.moveThreshold ?? 10

  let timer: ReturnType<typeof setTimeout> | null = null
  let startX = 0
  let startY = 0
  let suppressNextClick = false

  function clearTimer(): void {
    if (timer !== null) {
      clearTimeout(timer)
      timer = null
    }
  }

  function onTouchStart(payload: T, ev: TouchEvent): void {
    if (options.disabled?.() || ev.touches.length !== 1) return
    clearTimer()
    suppressNextClick = false
    const touch = ev.touches[0]!
    startX = touch.clientX
    startY = touch.clientY
    timer = setTimeout(() => {
      timer = null
      suppressNextClick = true
      if (typeof navigator !== 'undefined' && typeof navigator.vibrate === 'function') {
        navigator.vibrate(12)
      }
      onTrigger(payload, ev)
    }, delay)
  }

  function onTouchMove(ev: TouchEvent): void {
    if (timer === null || ev.touches.length !== 1) return
    const touch = ev.touches[0]!
    if (
      Math.abs(touch.clientX - startX) > moveThreshold ||
      Math.abs(touch.clientY - startY) > moveThreshold
    ) {
      clearTimer()
    }
  }

  function onTouchEnd(): void {
    clearTimer()
    if (suppressNextClick) {
      setTimeout(() => {
        suppressNextClick = false
      }, 360)
    }
  }

  function onContextMenu(payload: T, ev: MouseEvent): void {
    if (options.disabled?.()) return
    clearTimer()
    ev.preventDefault()
    ev.stopPropagation()
    onTrigger(payload, ev)
  }

  function consumeSuppressedClick(ev?: Event): boolean {
    if (!suppressNextClick) return false
    suppressNextClick = false
    ev?.preventDefault()
    ev?.stopPropagation()
    return true
  }

  onBeforeUnmount(() => {
    clearTimer()
  })

  return {
    onTouchStart,
    onTouchMove,
    onTouchEnd,
    onTouchCancel: onTouchEnd,
    onContextMenu,
    consumeSuppressedClick,
  }
}
