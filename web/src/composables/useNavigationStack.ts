const OVERLAY_STATE_KEY = '__xmediaOverlayId'

let nextOverlaySeq = 1
let popstateAttached = false
let pendingProgrammaticPops = 0
let handlingPopstate = false

const activeIds: string[] = []
let popTopHandler: (() => void) | null = null

function getCurrentOverlayId(): string | null {
  if (typeof window === 'undefined') return null
  const st = window.history.state as Record<string, unknown> | null
  const raw = st?.[OVERLAY_STATE_KEY]
  return typeof raw === 'string' && raw.length > 0 ? raw : null
}

function handlePopState(): void {
  if (pendingProgrammaticPops > 0) {
    pendingProgrammaticPops -= 1
    return
  }

  if (activeIds.length === 0) return

  const currentId = getCurrentOverlayId()
  const topId = activeIds[activeIds.length - 1]
  if (currentId === topId) return

  // Pop topmost overlay layer while keeping current route intact
  handlingPopstate = true
  try {
    activeIds.pop()
    popTopHandler?.()
  } finally {
    handlingPopstate = false
  }
}

function ensurePopstateListener(): void {
  if (popstateAttached || typeof window === 'undefined') return
  window.addEventListener('popstate', handlePopState)
  popstateAttached = true
}

/**
 * Registers the callback invoked when browser/Android back pops an overlay entry.
 */
export function setNavigationOverlayPopHandler(handler: () => void): void {
  popTopHandler = handler
}

/**
 * Pushes a synthetic same-URL history entry for an open overlay so Android's
 * edge-swipe back gesture and browser Back close overlays one layer at a time.
 * Returns a cleanup callback to invoke when the overlay closes.
 */
export function pushNavigationOverlayLayer(): () => void {
  if (typeof window === 'undefined' || typeof window.history?.pushState !== 'function') {
    return () => {}
  }

  ensurePopstateListener()
  const id = `ov-${nextOverlaySeq++}`
  activeIds.push(id)

  try {
    const prev =
      window.history.state && typeof window.history.state === 'object'
        ? (window.history.state as Record<string, unknown>)
        : {}
    const nextState: Record<string, unknown> = {
      ...prev,
      [OVERLAY_STATE_KEY]: id,
    }
    if (typeof prev.position === 'number') {
      nextState.position = prev.position + 1
    }
    window.history.pushState(nextState, '', window.location.href)
  } catch {
    const idx = activeIds.indexOf(id)
    if (idx !== -1) activeIds.splice(idx, 1)
    return () => {}
  }

  let released = false
  return () => {
    if (released) return
    released = true

    const idx = activeIds.indexOf(id)
    if (idx !== -1) {
      activeIds.splice(idx, 1)
    }

    if (handlingPopstate) return

    // Defer via microtask so synchronous router.push() inside click handlers updates
    // history.state first; only pop if our synthetic overlay entry is still on top.
    queueMicrotask(() => {
      if (getCurrentOverlayId() === id) {
        pendingProgrammaticPops += 1
        window.history.back()
      }
    })
  }
}
