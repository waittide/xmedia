import { computed, onBeforeUnmount, ref, type CSSProperties, type Ref } from 'vue'

interface CachedItemRect {
  id: string
  top: number
  bottom: number
  height: number
  midY: number
}

export interface UseSortableListOptions<T> {
  /** Container element holding [data-sortable-id] rows. */
  containerRef: Ref<HTMLElement | null>
  /** Reactive list of items in display order. */
  items: Ref<T[]>
  /** Extract unique string id from an item. */
  getId: (item: T) => string
  /** Whether drag reordering is currently enabled. */
  enabled?: Ref<boolean> | (() => boolean)
  /** Called once drop-settle finishes with the new & previous arrays. */
  onCommit: (next: T[], prev: T[]) => void | Promise<void>
}

const SETTLE_MS = 190
const EASING = 'cubic-bezier(0.2, 0, 0, 1)'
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

/**
 * Smooth vertical sortable list composable inspired by @dnd-kit/sortable & react-beautiful-dnd:
 * - Caches row rects once on pointerdown (zero layout thrashing during drag).
 * - Tracks the active row 1:1 on the GPU compositor with translate3d.
 * - Displaces sibling rows via GPU translate3d transitions without mutating the array mid-drag.
 * - Runs a pixel-accurate drop-settle transition before committing the reordered array in one frame.
 */
export function useSortableList<T>(options: UseSortableListOptions<T>) {
  const activeId = ref<string | null>(null)
  const fromIndex = ref(-1)
  const toIndex = ref(-1)
  const offsetY = ref(0)
  const settling = ref(false)

  let cachedRects: CachedItemRect[] = []
  let draggedStep = 0
  let startClientY = 0
  let lastClientY = 0
  let minOffsetY = 0
  let maxOffsetY = 0
  let scrollTarget: HTMLElement | Window | null = null
  let initialScrollTop = 0
  let rafId: number | null = null
  let settleTimer: ReturnType<typeof setTimeout> | null = null

  const isActive = computed(() => activeId.value !== null)

  function isEnabled(): boolean {
    if (!options.enabled) return true
    return typeof options.enabled === 'function' ? options.enabled() : options.enabled.value
  }

  function clearListeners(): void {
    if (typeof window !== 'undefined') {
      window.removeEventListener('pointermove', onPointerMove)
      window.removeEventListener('pointerup', onPointerUp)
      window.removeEventListener('pointercancel', onPointerUp)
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

  function resetAll(): void {
    clearListeners()
    if (settleTimer !== null) {
      clearTimeout(settleTimer)
      settleTimer = null
    }
    activeId.value = null
    fromIndex.value = -1
    toIndex.value = -1
    offsetY.value = 0
    settling.value = false
    cachedRects = []
    scrollTarget = null
  }

  function computeTargetIndex(currentOffset: number): number {
    const startIdx = fromIndex.value
    const activeRect = cachedRects[startIdx]
    if (!activeRect || cachedRects.length < 2) return startIdx

    const draggedMidY = activeRect.midY + currentOffset
    let nextIdx = startIdx

    if (currentOffset > 0) {
      for (let i = startIdx + 1; i < cachedRects.length; i += 1) {
        if (draggedMidY > cachedRects[i]!.midY) {
          nextIdx = i
        } else {
          break
        }
      }
    } else if (currentOffset < 0) {
      for (let i = startIdx - 1; i >= 0; i -= 1) {
        if (draggedMidY < cachedRects[i]!.midY) {
          nextIdx = i
        } else {
          break
        }
      }
    }

    return nextIdx
  }

  function tickFrame(): void {
    rafId = null
    if (!activeId.value || settling.value) return

    // Gentle viewport edge auto-scroll for long lists
    if (scrollTarget && typeof window !== 'undefined') {
      const vpHeight =
        scrollTarget === window
          ? window.innerHeight
          : (scrollTarget as HTMLElement).getBoundingClientRect().bottom
      const vpTop =
        scrollTarget === window
          ? 0
          : (scrollTarget as HTMLElement).getBoundingClientRect().top

      let autoDelta = 0
      if (lastClientY > vpHeight - AUTO_SCROLL_EDGE_PX) {
        const ratio = Math.min(1, (lastClientY - (vpHeight - AUTO_SCROLL_EDGE_PX)) / AUTO_SCROLL_EDGE_PX)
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
    offsetY.value = clamped
    toIndex.value = computeTargetIndex(clamped)
  }

  function scheduleTick(): void {
    if (rafId !== null || typeof window === 'undefined') return
    rafId = window.requestAnimationFrame(tickFrame)
  }

  function onPointerMove(ev: PointerEvent): void {
    if (!activeId.value || settling.value) return
    lastClientY = ev.clientY
    scheduleTick()
  }

  function onKeyDown(ev: KeyboardEvent): void {
    if (ev.key === 'Escape' && activeId.value && !settling.value) {
      toIndex.value = fromIndex.value
      onPointerUp()
    }
  }

  function onPointerUp(): void {
    if (!activeId.value || settling.value) return
    clearListeners()

    const startIdx = fromIndex.value
    const endIdx = toIndex.value
    const startRect = cachedRects[startIdx]
    const endRect = cachedRects[endIdx]

    let finalOffset = 0
    if (startRect && endRect) {
      if (endIdx > startIdx) {
        finalOffset = endRect.bottom - startRect.bottom
      } else if (endIdx < startIdx) {
        finalOffset = endRect.top - startRect.top
      }
    }

    settling.value = true
    offsetY.value = finalOffset

    settleTimer = setTimeout(() => {
      settleTimer = null
      const prev = [...options.items.value]
      const changed = startIdx >= 0 && endIdx >= 0 && startIdx !== endIdx
      let next = prev

      if (changed) {
        next = [...prev]
        const [moved] = next.splice(startIdx, 1)
        if (moved !== undefined) {
          next.splice(endIdx, 0, moved)
        }
      }

      // Reset inline transforms & commit reordered array in the same reactive tick (zero jump)
      activeId.value = null
      fromIndex.value = -1
      toIndex.value = -1
      offsetY.value = 0
      settling.value = false
      cachedRects = []
      scrollTarget = null

      if (changed) {
        void options.onCommit(next, prev)
      }
    }, SETTLE_MS)
  }

  function startDrag(item: T, ev: PointerEvent): void {
    if (!isEnabled() || settling.value) return
    if (ev.pointerType === 'mouse' && ev.button !== 0) return

    const container = options.containerRef.value
    if (!container) return

    const id = options.getId(item)
    const rowEls = Array.from(container.querySelectorAll<HTMLElement>('[data-sortable-id]'))
    if (rowEls.length < 2) return

    const rects: CachedItemRect[] = rowEls.map((el) => {
      const r = el.getBoundingClientRect()
      return {
        id: el.dataset.sortableId || '',
        top: r.top,
        bottom: r.bottom,
        height: r.height,
        midY: r.top + r.height / 2,
      }
    })

    const idx = rects.findIndex((r) => r.id === id)
    if (idx < 0) return

    // Exact step height including hairline divider between rows
    const activeRect = rects[idx]!
    if (idx < rects.length - 1) {
      draggedStep = rects[idx + 1]!.top - activeRect.top
    } else if (idx > 0) {
      draggedStep = activeRect.bottom - rects[idx - 1]!.bottom
    } else {
      draggedStep = activeRect.height
    }

    const firstRect = rects[0]!
    const lastRect = rects[rects.length - 1]!
    minOffsetY = firstRect.top - activeRect.top - 12
    maxOffsetY = lastRect.bottom - activeRect.bottom + 12

    cachedRects = rects
    activeId.value = id
    fromIndex.value = idx
    toIndex.value = idx
    offsetY.value = 0
    settling.value = false
    startClientY = ev.clientY
    lastClientY = ev.clientY

    scrollTarget = resolveScrollParent(container)
    initialScrollTop = scrollTarget ? getScrollTop(scrollTarget) : 0

    if (typeof document !== 'undefined') {
      document.body.style.userSelect = 'none'
      document.body.style.cursor = 'grabbing'
    }
    if (typeof window !== 'undefined') {
      window.addEventListener('pointermove', onPointerMove, { passive: true })
      window.addEventListener('pointerup', onPointerUp)
      window.addEventListener('pointercancel', onPointerUp)
      window.addEventListener('keydown', onKeyDown)
    }
  }

  function getItemStyle(id: string, index: number): CSSProperties {
    if (!activeId.value) return {}

    if (activeId.value === id) {
      return {
        transform: `translate3d(0, ${offsetY.value}px, 0) scale(${settling.value ? 1 : 1.012})`,
        transition: settling.value
          ? `transform ${SETTLE_MS}ms ${EASING}, box-shadow ${SETTLE_MS}ms ease`
          : 'box-shadow 150ms ease',
        zIndex: 20,
        position: 'relative',
        willChange: 'transform',
      }
    }

    let displacement = 0
    if (fromIndex.value < toIndex.value && index > fromIndex.value && index <= toIndex.value) {
      displacement = -draggedStep
    } else if (fromIndex.value > toIndex.value && index >= toIndex.value && index < fromIndex.value) {
      displacement = draggedStep
    }

    return {
      transform: `translate3d(0, ${displacement}px, 0)`,
      transition: `transform 220ms ${EASING}`,
      willChange: 'transform',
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
    settling,
    startDrag,
    cancelDrag: resetAll,
    getItemStyle,
    isDragging,
  }
}
