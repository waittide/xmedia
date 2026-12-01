const OVERLAY_STATE_KEY = '__xmediaOverlayId'
const OVERLAY_SEQ_KEY = '__xmediaOverlaySeq'
const MAX_CLOSED_HISTORY_IDS = 64

let nextOverlaySeq = 1
let popstateAttached = false
let drainScheduled = false
let programmaticPopInFlight = false
let handlingPopstate = false

const activeIds = new Map<string, number>()
const knownClosedIds = new Set<string>()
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

function recordClosedId(id: string): void {
  knownClosedIds.add(id)
  if (knownClosedIds.size > MAX_CLOSED_HISTORY_IDS) {
    const oldest = knownClosedIds.values().next().value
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

function drainClosedOverlays(): void {
  if (programmaticPopInFlight || typeof window === 'undefined') return
  const { id } = getOverlayStateInfo()
  if (id !== null && !activeIds.has(id) && knownClosedIds.has(id)) {
    programmaticPopInFlight = true
    window.history.back()
  }
}

function scheduleDrainClosedOverlays(): void {
  if (drainScheduled) return
  drainScheduled = true
  // Defer via microtask so synchronous router.push() inside click handlers updates
  // history.state first; only pop if a closed synthetic overlay entry is still on top.
  queueMicrotask(() => {
    drainScheduled = false
    drainClosedOverlays()
  })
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
      recordClosedId(topId)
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
    window.history.pushState(nextState, '', window.location.href)
  } catch {
    activeIds.delete(id)
    return () => {}
  }

  let released = false
  return () => {
    if (released) return
    released = true

    activeIds.delete(id)
    recordClosedId(id)

    if (handlingPopstate) return

    scheduleDrainClosedOverlays()
  }
}
