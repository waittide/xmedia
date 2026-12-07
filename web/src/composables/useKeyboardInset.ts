/**
 * Tracks mobile virtual keyboard occlusion for browsers that keep the layout viewport
 * full-sized behind the IME (iOS Safari, Android WebView / Chrome in `resizes-visual` mode).
 *
 * When the host (Android native IME padding or Chromium `interactive-widget=resizes-content`)
 * already shrinks `window.innerHeight`, `window.innerHeight - visualViewport.height` stays ~0
 * so `--keyboard-inset` remains `0px` with zero double-counting.
 */

const KEYBOARD_MIN_INSET_PX = 80

let installed = false

export function installKeyboardInsetTracker(): void {
  if (installed || typeof window === 'undefined' || typeof document === 'undefined') {
    return
  }
  installed = true

  const root = document.documentElement
  const vv = window.visualViewport

  let lastAppliedPx = -1
  let rafId: number | null = null

  const apply = (): void => {
    rafId = null
    if (!vv) {
      if (lastAppliedPx !== 0) {
        lastAppliedPx = 0
        root.style.setProperty('--keyboard-inset', '0px')
        root.removeAttribute('data-keyboard-open')
      }
      return
    }

    const rawOccluded = window.innerHeight - vv.height - vv.offsetTop
    const insetPx = rawOccluded >= KEYBOARD_MIN_INSET_PX ? Math.round(rawOccluded) : 0

    if (insetPx !== lastAppliedPx) {
      lastAppliedPx = insetPx
      root.style.setProperty('--keyboard-inset', `${insetPx}px`)
      if (insetPx > 0) {
        root.setAttribute('data-keyboard-open', '1')
      } else {
        root.removeAttribute('data-keyboard-open')
      }
    }
  }

  const scheduleApply = (): void => {
    if (rafId !== null) return
    rafId = window.requestAnimationFrame(apply)
  }

  apply()

  if (vv) {
    vv.addEventListener('resize', scheduleApply)
    vv.addEventListener('scroll', scheduleApply)
  }
  window.addEventListener('resize', scheduleApply)
  window.addEventListener('orientationchange', scheduleApply)
  document.addEventListener('focusin', scheduleApply, true)
  document.addEventListener('focusout', scheduleApply, true)
}
