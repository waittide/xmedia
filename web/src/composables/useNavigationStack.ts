const OVERLAY_STATE_KEY = '__xmediaOverlayId'
const OVERLAY_SEQ_KEY = '__xmediaOverlaySeq'
const MAX_CLOSED_HISTORY_IDS = 64

let nextOverlaySeq = 1
let popstateAttached = false
let drainScheduled = false
let programmaticPopInFlight = false
let handlingPopstate = false
let routeNavigationActive = false

const activeIds = new Map<string, number>()
const knownClosedIds = new Map<string, string>()
let popTopHandler: (() => boolean | void) | null = null

function getOverlayStateInfo(): { id: string | null; seq: number | null } {
  if (typeof window === 'undefined') return { id: null, seq: null }
  const st = window.history.state as Record<string, unknown> | null
  const rawId = st?.[OVERLAY_STATE_KEY]
  const rawSeq = st?.[OVERLAY_SEQ_KEY]
  return {
    id: typeof rawId === 'string' && rawId.length > 0 ? rawId : null,
    seq: typeof rawSeq === 'number' && Number.isFinite(rawSeq) ? rawSeq : null,
  }
}

function recordClosedId(id: string, pushedUrl: string): void {
  knownClosedIds.set(id, pushedUrl)
  if (knownClosedIds.size > MAX_CLOSED_HISTORY_IDS) {
    const oldest = knownClosedIds.keys().next().value
    if (oldest !== undefined) {
      knownClosedIds.delete(oldest)
    }
  }
}

function getTopActiveEntry(): [string, number] | null {
  let top: [string, number] | null = null
  for (const entry of activeIds.entries()) {
    top = entry
  }
  return top
}

function stripOverlayKeysInPlace(): void {
  if (typeof window === 'undefined') return
  try {
    const prev =
      window.history.state && typeof window.history.state === 'object'
        ? { ...(window.history.state as Record<string, unknown>) }
        : {}
    if (!(OVERLAY_STATE_KEY in prev) && !(OVERLAY_SEQ_KEY in prev)) return
    delete prev[OVERLAY_STATE_KEY]
    delete prev[OVERLAY_SEQ_KEY]
    window.history.replaceState(prev, '', window.location.href)
  } catch {
    // ignore history errors
  }
}

function drainClosedOverlays(): void {
  if (programmaticPopInFlight || routeNavigationActive || typeof window === 'undefined') return
  const { id } = getOverlayStateInfo()
  if (id !== null && !activeIds.has(id) && knownClosedIds.has(id)) {
    const pushedUrl = knownClosedIds.get(id)
    if (pushedUrl && window.location.href !== pushedUrl) {
      stripOverlayKeysInPlace()
      return
    }
    programmaticPopInFlight = true
    window.history.back()
  }
}

function scheduleDrainClosedOverlays(): void {
  if (drainScheduled) return
  drainScheduled = true
  // Defer past the current task so click handlers that close an overlay and immediately
  // invoke an async router.push() enter beginRouteNavigation() before we inspect history.
  setTimeout(() => {
    drainScheduled = false
    drainClosedOverlays()
  }, 0)
}

export function beginRouteNavigation(): void {
  routeNavigationActive = true
}

export function endRouteNavigation(): void {
  routeNavigationActive = false
  scheduleDrainClosedOverlays()
}

function handlePopState(): void {
  if (programmaticPopInFlight) {
    programmaticPopInFlight = false
    drainClosedOverlays()
    return
  }

  const top = getTopActiveEntry()
  if (!top) return

  const [topId, topSeq] = top
  const { id: currentId, seq: currentSeq } = getOverlayStateInfo()
  if (currentId === topId) return

  // Ignore browser Forward navigation onto a newer closed overlay entry.
  if (currentSeq !== null && currentSeq > topSeq) {
    return
  }

  // Pop topmost overlay layer while keeping current route intact.
  handlingPopstate = true
  try {
    const handled = popTopHandler?.()
    if (handled !== false) {
      activeIds.delete(topId)
      recordClosedId(topId, window.location.href)
    }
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
export function setNavigationOverlayPopHandler(handler: () => boolean | void): void {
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
  const seq = nextOverlaySeq++
  const id = `ov-${seq}`
  const pushedUrl = window.location.href
  activeIds.set(id, seq)

  try {
    const prev =
      window.history.state && typeof window.history.state === 'object'
        ? (window.history.state as Record<string, unknown>)
        : {}
    const nextState: Record<string, unknown> = {
      ...prev,
      [OVERLAY_STATE_KEY]: id,
      [OVERLAY_SEQ_KEY]: seq,
    }
    window.history.pushState(nextState, '', pushedUrl)
  } catch {
    activeIds.delete(id)
    return () => {}
  }

  let released = false
  return () => {
    if (released) return
    released = true

    activeIds.delete(id)
    recordClosedId(id, pushedUrl)

    if (handlingPopstate) return

    scheduleDrainClosedOverlays()
  }
}
