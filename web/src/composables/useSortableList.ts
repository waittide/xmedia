import { computed, nextTick, onBeforeUnmount, ref, type Ref } from 'vue'

interface CachedItemRect {
  id: string
  el: HTMLElement
  top: number
  bottom: number
  height: number
}

export interface UseSortableListOptions<T> {
  /** Container element holding [data-sortable-id] rows. */
  containerRef: Ref<HTMLElement | null>
  /** Reactive list of items in display order. */
  items: Readonly<Ref<readonly T[]>>
  /** Extract unique string id from an item. */
  getId: (item: T) => string
  /** Whether drag reordering is currently enabled. */
  enabled?: Ref<boolean> | (() => boolean)
  /** Called once drop-settle finishes with the new & previous arrays. */
  onCommit: (next: T[], prev: T[]) => void | Promise<void>
}

const SETTLE_MS = 180
const SIBLING_MS = 200
const EASING = 'cubic-bezier(0.2, 0, 0, 1)'
/** Overlap fraction (0..1) into an adjacent row required to trigger displacement. */
const OVERLAP_TRIGGER_RATIO = 0.32
const AUTO_SCROLL_EDGE_PX = 72
const AUTO_SCROLL_MAX_STEP = 14

function resolveScrollParent(el: HTMLElement | null): HTMLElement | Window {
  if (typeof window === 'undefined') return null as unknown as Window
  let cur = el?.parentElement ?? null
  while (cur) {
    const style = window.getComputedStyle(cur)
    const overflowY = style.overflowY
    if ((overflowY === 'auto' || overflowY === 'scroll') && cur.scrollHeight > cur.clientHeight) {
      return cur
    }
    cur = cur.parentElement
  }
  return window
}

function getScrollTop(target: HTMLElement | Window): number {
  return target === window ? window.scrollY : (target as HTMLElement).scrollTop
}

function scrollByDelta(target: HTMLElement | Window, delta: number): void {
  if (target === window) {
    window.scrollBy(0, delta)
  } else {
    ;(target as HTMLElement).scrollTop += delta
  }
}

function clearRowInlineStyles(el: HTMLElement): void {
  el.style.transform = ''
  el.style.transition = ''
  el.style.zIndex = ''
  el.style.position = ''
  el.style.willChange = ''
}

/**
 * High-performance vertical sortable list composable inspired by @dnd-kit/sortable & SortableJS:
 * - Manipulates GPU `transform: translate3d(...)` directly on cached DOM nodes inside rAF
 *   (zero Vue vnode re-renders during drag, zero TransitionGroup conflicts, 120fps smooth).
 * - Triggers sibling displacement early (~32% overlap) so the target slot opens up naturally.
 * - Runs a pixel-accurate drop-settle transition before committing the reordered array in one frame.
 * - Exposes `animateMutation` for smooth FLIP animations when reordering via buttons (Up/Down/Pin).
 */
export function useSortableList<T>(options: UseSortableListOptions<T>) {
  const activeId = ref<string | null>(null)
  const isActive = computed(() => activeId.value !== null)

  let cachedItems: CachedItemRect[] = []
  let fromIndex = -1
  let toIndex = -1
  let draggedStep = 0
  let startClientY = 0
  let lastClientY = 0
  let minOffsetY = 0
  let maxOffsetY = 0
  let scrollTarget: HTMLElement | Window | null = null
  let initialScrollTop = 0
  let settling = false
  let rafId: number | null = null
  let settleTimer: ReturnType<typeof setTimeout> | null = null
  let activePointerId: number | null = null
  let capturedEl: HTMLElement | null = null
  let isTouchDrag = false

  function isEnabled(): boolean {
    if (!options.enabled) return true
    return typeof options.enabled === 'function' ? options.enabled() : options.enabled.value
  }

  function onTouchMoveBlock(ev: TouchEvent): void {
    if (ev.cancelable) {
      ev.preventDefault()
    }
  }

  function clearListeners(): void {
    if (capturedEl && activePointerId !== null) {
      try {
        if (capturedEl.hasPointerCapture?.(activePointerId)) {
          capturedEl.releasePointerCapture(activePointerId)
        }
      } catch {
        // Ignore if element was detached or capture already released
      }
    }
    capturedEl = null
    activePointerId = null
    isTouchDrag = false
    if (typeof window !== 'undefined') {
      window.removeEventListener('pointermove', onPointerMove)
      window.removeEventListener('pointerup', onPointerUp)
      window.removeEventListener('pointercancel', onPointerUp)
      window.removeEventListener('touchmove', onTouchMoveBlock)
      window.removeEventListener('keydown', onKeyDown)
    }
    if (rafId !== null && typeof window !== 'undefined') {
      window.cancelAnimationFrame(rafId)
      rafId = null
    }
    if (typeof document !== 'undefined') {
      document.body.style.userSelect = ''
      document.body.style.cursor = ''
    }
  }

  function clearAllRowStyles(): void {
    for (const entry of cachedItems) {
      clearRowInlineStyles(entry.el)
    }
  }

  function resetAll(): void {
    clearListeners()
    if (settleTimer !== null) {
      clearTimeout(settleTimer)
      settleTimer = null
    }
    clearAllRowStyles()
    activeId.value = null
    fromIndex = -1
    toIndex = -1
    settling = false
    cachedItems = []
    scrollTarget = null
  }

  function computeTargetIndex(currentOffset: number): number {
    const activeRect = cachedItems[fromIndex]
    if (!activeRect || cachedItems.length < 2) return fromIndex

    let nextIdx = fromIndex
    if (currentOffset > 0) {
      const draggedBottom = activeRect.bottom + currentOffset
      for (let i = fromIndex + 1; i < cachedItems.length; i += 1) {
        const sib = cachedItems[i]!
        if (draggedBottom > sib.top + sib.height * OVERLAP_TRIGGER_RATIO) {
          nextIdx = i
        } else {
          break
        }
      }
    } else if (currentOffset < 0) {
      const draggedTop = activeRect.top + currentOffset
      for (let i = fromIndex - 1; i >= 0; i -= 1) {
        const sib = cachedItems[i]!
        if (draggedTop < sib.bottom - sib.height * OVERLAP_TRIGGER_RATIO) {
          nextIdx = i
        } else {
          break
        }
      }
    }
    return nextIdx
  }

  function applySiblingDisplacements(nextToIndex: number): void {
    for (let i = 0; i < cachedItems.length; i += 1) {
      if (i === fromIndex) continue
      const el = cachedItems[i]!.el
      let dy = 0
      if (fromIndex < nextToIndex && i > fromIndex && i <= nextToIndex) {
        dy = -draggedStep
      } else if (fromIndex > nextToIndex && i >= nextToIndex && i < fromIndex) {
        dy = draggedStep
      }
      el.style.transform = dy === 0 ? 'translate3d(0, 0, 0)' : `translate3d(0, ${dy}px, 0)`
    }
  }

  function tickFrame(): void {
    rafId = null
    if (!activeId.value || settling) return
    const activeItem = cachedItems[fromIndex]
    if (!activeItem) return

    // Gentle edge auto-scroll for long lists
    if (scrollTarget && typeof window !== 'undefined') {
      const vpBottom =
        scrollTarget === window
          ? window.innerHeight
          : (scrollTarget as HTMLElement).getBoundingClientRect().bottom
      const vpTop =
        scrollTarget === window
          ? 0
          : (scrollTarget as HTMLElement).getBoundingClientRect().top

      let autoDelta = 0
      if (lastClientY > vpBottom - AUTO_SCROLL_EDGE_PX) {
        const ratio = Math.min(1, (lastClientY - (vpBottom - AUTO_SCROLL_EDGE_PX)) / AUTO_SCROLL_EDGE_PX)
        autoDelta = Math.round(ratio * AUTO_SCROLL_MAX_STEP)
      } else if (lastClientY < vpTop + AUTO_SCROLL_EDGE_PX) {
        const ratio = Math.min(1, (vpTop + AUTO_SCROLL_EDGE_PX - lastClientY) / AUTO_SCROLL_EDGE_PX)
        autoDelta = -Math.round(ratio * AUTO_SCROLL_MAX_STEP)
      }

      if (autoDelta !== 0) {
        const before = getScrollTop(scrollTarget)
        scrollByDelta(scrollTarget, autoDelta)
        const after = getScrollTop(scrollTarget)
        if (after !== before) {
          rafId = window.requestAnimationFrame(tickFrame)
        }
      }
    }

    const scrollDelta = scrollTarget ? getScrollTop(scrollTarget) - initialScrollTop : 0
    const rawDelta = lastClientY - startClientY + scrollDelta
    const clamped = Math.max(minOffsetY, Math.min(maxOffsetY, rawDelta))

    activeItem.el.style.transform = `translate3d(0, ${clamped}px, 0) scale(1.012)`

    const nextTo = computeTargetIndex(clamped)
    if (nextTo !== toIndex) {
      toIndex = nextTo
      applySiblingDisplacements(toIndex)
      if (isTouchDrag && typeof navigator !== 'undefined' && typeof navigator.vibrate === 'function') {
        navigator.vibrate(5)
      }
    }
  }

  function scheduleTick(): void {
    if (rafId !== null || typeof window === 'undefined') return
    rafId = window.requestAnimationFrame(tickFrame)
  }

  function onPointerMove(ev: PointerEvent): void {
    if (!activeId.value || settling) return
    if (activePointerId !== null && ev.pointerId !== activePointerId) return
    lastClientY = ev.clientY
    scheduleTick()
  }

  function onKeyDown(ev: KeyboardEvent): void {
    if (ev.key === 'Escape' && activeId.value && !settling) {
      toIndex = fromIndex
      applySiblingDisplacements(fromIndex)
      finishDrag()
    }
  }

  function onPointerUp(ev: PointerEvent): void {
    if (!activeId.value || settling) return
    if (activePointerId !== null && ev.pointerId !== activePointerId) return
    finishDrag()
  }

  function finishDrag(): void {
    if (!activeId.value || settling) return
    clearListeners()

    const draggedId = activeId.value
    const startIdx = fromIndex
    const endIdx = toIndex
    const startItem = cachedItems[startIdx]
    const endItem = cachedItems[endIdx]

    let finalOffset = 0
    if (startItem && endItem) {
      if (endIdx > startIdx) {
        finalOffset = endItem.bottom - startItem.bottom
      } else if (endIdx < startIdx) {
        finalOffset = endItem.top - startItem.top
      }
    }

    settling = true
    if (startItem) {
      startItem.el.style.transition = `transform ${SETTLE_MS}ms ${EASING}, box-shadow ${SETTLE_MS}ms ease`
      startItem.el.style.transform = `translate3d(0, ${finalOffset}px, 0) scale(1)`
    }

    settleTimer = setTimeout(() => {
      settleTimer = null
      const prev = [...options.items.value]
      const liveStartIdx = prev.findIndex((item) => options.getId(item) === draggedId)
      const liveEndIdx =
        prev.length > 0 ? Math.max(0, Math.min(prev.length - 1, endIdx)) : -1
      const changed =
        startIdx >= 0 &&
        endIdx >= 0 &&
        startIdx !== endIdx &&
        liveStartIdx >= 0 &&
        liveEndIdx >= 0 &&
        liveStartIdx !== liveEndIdx
      let next = prev

      if (changed) {
        next = [...prev]
        const [moved] = next.splice(liveStartIdx, 1)
        if (moved !== undefined) {
          next.splice(liveEndIdx, 0, moved)
        }
      }

      clearAllRowStyles()
      activeId.value = null
      fromIndex = -1
      toIndex = -1
      settling = false
      cachedItems = []
      scrollTarget = null

      if (changed) {
        void options.onCommit(next, prev)
      }
    }, SETTLE_MS)
  }

  function startDrag(item: T, ev: PointerEvent): void {
    if (!isEnabled() || settling) return
    if (ev.pointerType === 'mouse' && ev.button !== 0) return

    const container = options.containerRef.value
    if (!container) return

    const id = options.getId(item)
    const rowEls = Array.from(container.querySelectorAll<HTMLElement>('[data-sortable-id]'))
    if (rowEls.length < 2) return

    // Clear any lingering inline transforms before measuring
    for (const el of rowEls) {
      clearRowInlineStyles(el)
    }

    const itemsRects: CachedItemRect[] = rowEls.map((el) => {
      const r = el.getBoundingClientRect()
      return {
        id: el.dataset.sortableId || '',
        el,
        top: r.top,
        bottom: r.bottom,
        height: r.height,
      }
    })

    const idx = itemsRects.findIndex((r) => r.id === id)
    if (idx < 0) return

    const activeRect = itemsRects[idx]!
    if (idx < itemsRects.length - 1) {
      draggedStep = itemsRects[idx + 1]!.top - activeRect.top
    } else if (idx > 0) {
      draggedStep = activeRect.bottom - itemsRects[idx - 1]!.bottom
    } else {
      draggedStep = activeRect.height
    }

    const firstRect = itemsRects[0]!
    const lastRect = itemsRects[itemsRects.length - 1]!
    minOffsetY = firstRect.top - activeRect.top - 12
    maxOffsetY = lastRect.bottom - activeRect.bottom + 12

    cachedItems = itemsRects
    fromIndex = idx
    toIndex = idx
    settling = false
    startClientY = ev.clientY
    lastClientY = ev.clientY
    scrollTarget = resolveScrollParent(container)
    initialScrollTop = scrollTarget ? getScrollTop(scrollTarget) : 0

    // Prepare GPU layers directly on DOM nodes
    for (let i = 0; i < cachedItems.length; i += 1) {
      const el = cachedItems[i]!.el
      el.style.willChange = 'transform'
      if (i === idx) {
        el.style.position = 'relative'
        el.style.zIndex = '20'
        el.style.transition = 'box-shadow 150ms ease'
        el.style.transform = 'translate3d(0, 0, 0) scale(1.012)'
      } else {
        el.style.transition = `transform ${SIBLING_MS}ms ${EASING}`
        el.style.transform = 'translate3d(0, 0, 0)'
      }
    }

    activeId.value = id
    activePointerId = ev.pointerId
    isTouchDrag = ev.pointerType === 'touch'

    if (ev.currentTarget instanceof HTMLElement) {
      capturedEl = ev.currentTarget
      try {
        capturedEl.setPointerCapture?.(ev.pointerId)
      } catch {
        // Ignore capture failures on synthetic/unsupported pointers
      }
    }

    if (isTouchDrag && typeof navigator !== 'undefined' && typeof navigator.vibrate === 'function') {
      navigator.vibrate(8)
    }

    if (typeof document !== 'undefined') {
      document.body.style.userSelect = 'none'
      document.body.style.cursor = 'grabbing'
    }
    if (typeof window !== 'undefined') {
      window.addEventListener('pointermove', onPointerMove, { passive: true })
      window.addEventListener('pointerup', onPointerUp)
      window.addEventListener('pointercancel', onPointerUp)
      window.addEventListener('touchmove', onTouchMoveBlock, { passive: false })
      window.addEventListener('keydown', onKeyDown)
    }
  }

  /**
   * Smooth manual FLIP animation for programmatic moves (Up / Down / Pin buttons),
   * completely avoiding Vue <TransitionGroup> transform interference.
   */
  async function animateMutation(mutate: () => void): Promise<void> {
    const container = options.containerRef.value
    if (!container || activeId.value) {
      mutate()
      return
    }
    const beforeTops = new Map<string, number>()
    for (const el of container.querySelectorAll<HTMLElement>('[data-sortable-id]')) {
      const id = el.dataset.sortableId
      if (id) beforeTops.set(id, el.getBoundingClientRect().top)
    }

    mutate()
    await nextTick()

    for (const el of container.querySelectorAll<HTMLElement>('[data-sortable-id]')) {
      const id = el.dataset.sortableId
      if (!id) continue
      const prevTop = beforeTops.get(id)
      if (prevTop === undefined) continue
      const deltaY = prevTop - el.getBoundingClientRect().top
      if (Math.abs(deltaY) < 0.5) continue
      if (typeof el.animate === 'function') {
        el.animate(
          [
            { transform: `translate3d(0, ${deltaY}px, 0)` },
            { transform: 'translate3d(0, 0, 0)' },
          ],
          { duration: SIBLING_MS, easing: EASING },
        )
      }
    }
  }

  function isDragging(id: string): boolean {
    return activeId.value === id
  }

  onBeforeUnmount(() => {
    resetAll()
  })

  return {
    activeId,
    isActive,
    startDrag,
    cancelDrag: resetAll,
    animateMutation,
    isDragging,
  }
}
