import { nextTick, onBeforeUnmount, onMounted, watch, type Ref } from 'vue'

export type PageFocusClaimCause =
  | 'mount'
  | 'overlay-close'
  | 'hud-hide'
  | 'iframe-escape'
  | 'manual'

export interface UsePageFocusOwnershipOptions {
  /** Returns true while a modal, sheet, or popup owns focus and stage reclaim should wait. */
  isBlocked?: () => boolean
  /** Automatically claim focus on mount when not blocked. Defaults to true. */
  reclaimOnMount?: boolean
}

export function isEditableInputElement(target: EventTarget | null): boolean {
  if (!target || typeof target !== 'object') return false
  const el = target as { tagName?: string; isContentEditable?: boolean }
  const tag = el.tagName?.toUpperCase()
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || Boolean(el.isContentEditable)
}

export function hasActiveOverlayFocus(): boolean {
  if (typeof document === 'undefined') return false
  return Boolean(
    document.querySelector('[data-mobile-page], [aria-modal="true"], [role="dialog"], [role="listbox"], [role="menu"]'),
  )
}

/**
 * Keeps keyboard focus anchored on an immersive reader/player stage container (`tabindex="-1"`),
 * automatically reclaiming focus after drawers, dialogs, HUD bars, or embedded iframes yield it.
 */
export function usePageFocusOwnership(
  stageRef: Ref<HTMLElement | null>,
  options: UsePageFocusOwnershipOptions = {},
) {
  const { isBlocked = () => false, reclaimOnMount = true } = options
  let pendingRaf: number | null = null
  let unmounted = false

  function cancelPendingRaf(): void {
    if (pendingRaf !== null && typeof cancelAnimationFrame === 'function') {
      cancelAnimationFrame(pendingRaf)
      pendingRaf = null
    }
  }

  function focusStageNow(): boolean {
    if (unmounted || typeof document === 'undefined') return false
    if (isBlocked() || hasActiveOverlayFocus()) return false
    const active = document.activeElement
    if (isEditableInputElement(active)) return false

    const stage = stageRef.value
    if (!stage || !stage.isConnected) return false
    if (!stage.hasAttribute('tabindex')) {
      stage.setAttribute('tabindex', '-1')
    }
    if (active === stage) return true
    try {
      stage.focus({ preventScroll: true })
      return document.activeElement === stage
    } catch {
      return false
    }
  }

  /**
   * Reclaims focus onto the stage after `nextTick` + animation frame so focus-trap restoration
   * on HUD trigger buttons finishes first before the stage takes back keyboard ownership.
   */
  function reclaimFocus(_cause: PageFocusClaimCause = 'manual'): void {
    if (unmounted) return
    cancelPendingRaf()
    void nextTick(() => {
      if (unmounted) return
      if (typeof requestAnimationFrame === 'function') {
        pendingRaf = requestAnimationFrame(() => {
          pendingRaf = null
          focusStageNow()
        })
      } else {
        focusStageNow()
      }
    })
  }

  watch(
    isBlocked,
    (blocked, wasBlocked) => {
      if (!blocked && wasBlocked) {
        reclaimFocus('overlay-close')
      }
    },
    { flush: 'post' },
  )

  onMounted(() => {
    if (reclaimOnMount && !isBlocked()) {
      reclaimFocus('mount')
    }
  })

  onBeforeUnmount(() => {
    unmounted = true
    cancelPendingRaf()
  })

  return {
    reclaimFocus,
    focusStageNow,
  }
}

export type DirectionalTurn = 'prev' | 'next'

/**
 * Resolves standard paging keys (`ArrowLeft`/`ArrowRight`/`PageUp`/`PageDown`/`Space`)
 * into semantic `'prev' | 'next'` actions while respecting RTL reading direction.
 */
export function resolveDirectionalTurn(
  ev: Pick<KeyboardEvent, 'key' | 'shiftKey'>,
  isRtl = false,
): DirectionalTurn | null {
  if (ev.key === 'ArrowLeft') {
    return isRtl ? 'next' : 'prev'
  }
  if (ev.key === 'ArrowRight') {
    return isRtl ? 'prev' : 'next'
  }
  if (ev.key === 'PageUp') {
    return 'prev'
  }
  if (ev.key === 'PageDown') {
    return 'next'
  }
  if (ev.key === ' ') {
    return ev.shiftKey ? 'prev' : 'next'
  }
  return null
}

/**
 * Paces held-key (`KeyboardEvent.repeat`) navigation so long-pressing an arrow or space key
 * waits for the in-flight page turn / seek step and minimum interval before firing again.
 */
export function useHeldTurnGate(minRepeatIntervalMs = 110) {
  let inFlight = false
  let lastFinishedAt = 0

  function runTurn(
    ev: Pick<KeyboardEvent, 'repeat'> | undefined,
    action: () => Promise<unknown> | unknown,
  ): boolean {
    const now = typeof performance !== 'undefined' ? performance.now() : Date.now()
    if (inFlight) {
      return false
    }
    if (ev?.repeat && now - lastFinishedAt < minRepeatIntervalMs) {
      return false
    }

    inFlight = true
    try {
      const result = action()
      if (result && typeof (result as Promise<unknown>).finally === 'function') {
        void (result as Promise<unknown>)
          .catch(() => {})
          .finally(() => {
            inFlight = false
            lastFinishedAt = typeof performance !== 'undefined' ? performance.now() : Date.now()
          })
      } else {
        inFlight = false
        lastFinishedAt = typeof performance !== 'undefined' ? performance.now() : Date.now()
      }
      return true
    } catch {
      inFlight = false
      lastFinishedAt = typeof performance !== 'undefined' ? performance.now() : Date.now()
      return false
    }
  }

  return {
    runTurn,
  }
}
