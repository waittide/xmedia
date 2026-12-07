import type { DanmakuSettings, UnifiedDanmakuItem } from '@/api/interactions'

interface SpriteBitmap {
  canvas: HTMLCanvasElement | OffscreenCanvas
  cssW: number
  cssH: number
  padX: number
  padY: number
}

interface ActiveBullet {
  id: string
  text: string
  color: string
  mode: 'scroll' | 'top' | 'bottom'
  lane: number
  x: number
  y: number
  width: number
  /** Base pixels/sec at 1x playback & 1x user speed; multiplied live per frame to prevent mid-flight collisions. */
  baseSpeedPxPerSec: number
  remainingSec: number
  isSelf: boolean
  sprite: SpriteBitmap
}

const FONT_FAMILY = 'system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif'
const SPRITE_CACHE_MAX = 256

function densityCap(density: DanmakuSettings['density']): number {
  if (density === 'low') return 24
  if (density === 'high') return 90
  return 52
}

function binarySearchStart(list: readonly UnifiedDanmakuItem[], targetMs: number): number {
  let lo = 0
  let hi = list.length
  while (lo < hi) {
    const mid = (lo + hi) >>> 1
    if (list[mid]!.timeMs < targetMs) lo = mid + 1
    else hi = mid
  }
  return lo
}

function createOffscreenSurface(w: number, h: number): HTMLCanvasElement | OffscreenCanvas {
  if (typeof OffscreenCanvas !== 'undefined') {
    return new OffscreenCanvas(w, h)
  }
  const c = document.createElement('canvas')
  c.width = w
  c.height = h
  return c
}

export class DanmakuEngine {
  private canvas: HTMLCanvasElement
  private ctx: CanvasRenderingContext2D | null
  private widthCss = 0
  private heightCss = 0
  private dpr = 1

  private settings: DanmakuSettings
  private isPlaying = false
  private playbackRate = 1
  private virtualMediaMs = -1
  private lastReportedMediaMs = -1

  private sortedItems: UnifiedDanmakuItem[] = []
  private itemIds = new Set<string>()
  private injectedIds = new Set<string>()
  private nextIndex = 0
  private activeBullets: ActiveBullet[] = []
  private scrollLaneTail: Array<ActiveBullet | null> = []

  private spriteCache = new Map<string, SpriteBitmap>()
  private rafId: number | null = null
  private lastFrameTs = 0
  private dirty = false

  constructor(canvas: HTMLCanvasElement, initialSettings: DanmakuSettings) {
    this.canvas = canvas
    this.ctx = canvas.getContext('2d')
    this.settings = { ...initialSettings }
  }

  private effectiveFontSize(): number {
    const base = Math.max(12, Math.round(this.settings.fontSize))
    if (this.heightCss > 0 && this.heightCss < 360) {
      const scaled = Math.round(base * Math.max(0.62, this.heightCss / 360))
      return Math.max(12, Math.min(base, scaled))
    }
    return base
  }

  private topInsetPx(): number {
    if (this.heightCss > 0 && this.heightCss < 320) {
      return Math.max(6, Math.min(10, Math.round(this.heightCss * 0.03)))
    }
    return 12
  }

  private bottomInsetPx(): number {
    if (this.heightCss > 0 && this.heightCss < 320) {
      return Math.max(8, Math.min(12, Math.round(this.heightCss * 0.04)))
    }
    return 16
  }

  public resize(widthCss: number, heightCss: number): void {
    const nextW = Math.max(1, Math.floor(widthCss))
    const nextH = Math.max(1, Math.floor(heightCss))
    const nextDpr = Math.min(window.devicePixelRatio || 1, 2)
    if (nextW === this.widthCss && nextH === this.heightCss && nextDpr === this.dpr) return

    const prevFontSize = this.effectiveFontSize()
    this.widthCss = nextW
    this.heightCss = nextH
    const nextFontSize = this.effectiveFontSize()
    if (nextDpr !== this.dpr || nextFontSize !== prevFontSize) {
      this.spriteCache.clear()
    }
    this.dpr = nextDpr
    this.canvas.width = Math.floor(nextW * nextDpr)
    this.canvas.height = Math.floor(nextH * nextDpr)

    // Re-layout active bullets and regenerate sprites if effective font size changed (e.g. portrait <-> fullscreen).
    const fontSize = nextFontSize
    const lineHeight = Math.round(fontSize * 1.38)
    const topPad = this.topInsetPx()
    const bottomPad = this.bottomInsetPx()
    const usableHeight = Math.max(lineHeight, this.heightCss * this.settings.areaRatio - topPad)
    const maxLanes = Math.max(1, Math.floor(usableHeight / lineHeight))
    for (const b of this.activeBullets) {
      if (nextFontSize !== prevFontSize) {
        const sprite = this.getOrCreateSprite(b.text, b.color, b.isSelf)
        b.sprite = sprite
        b.width = sprite.cssW
      }
      b.lane = Math.min(b.lane, maxLanes - 1)
      if (b.mode === 'scroll') {
        b.y = topPad + b.lane * lineHeight
      } else {
        b.x = Math.max(8, Math.round((this.widthCss - b.width) / 2))
        b.y =
          b.mode === 'top'
            ? topPad + b.lane * lineHeight
            : Math.max(topPad, this.heightCss - bottomPad - (b.lane + 1) * lineHeight)
      }
    }
    this.dirty = true
    this.ensureLoop()
  }

  public setSettings(next: DanmakuSettings): void {
    const prevEnabled = this.settings.enabled
    const fontChanged = Math.round(this.settings.fontSize) !== Math.round(next.fontSize)
    this.settings = { ...next }
    if (fontChanged) {
      this.spriteCache.clear()
    }
    if (!next.enabled) {
      this.activeBullets = []
      this.scrollLaneTail = []
      this.clearCanvas()
      this.stopLoop()
      return
    }
    if (!prevEnabled && next.enabled) {
      this.resetTimeline(Math.max(0, this.virtualMediaMs))
    }
    this.dirty = true
    this.ensureLoop()
  }

  public setPlaybackState(isPlaying: boolean, playbackRate: number): void {
    this.isPlaying = isPlaying
    this.playbackRate = Math.max(0.25, playbackRate || 1)
    if (isPlaying) {
      this.lastFrameTs = 0
      this.ensureLoop()
    } else if (this.dirty) {
      this.ensureLoop()
    }
  }

  public syncMediaTime(currentTimeSecs: number): void {
    const nowMs = Math.max(0, currentTimeSecs * 1000)
    const prev = this.lastReportedMediaMs
    this.lastReportedMediaMs = nowMs

    if (
      this.virtualMediaMs < 0 ||
      prev < 0 ||
      nowMs < this.virtualMediaMs - 500 ||
      nowMs > this.virtualMediaMs + 2500
    ) {
      this.resetTimeline(nowMs)
    } else if (this.rafId === null || Math.abs(nowMs - this.virtualMediaMs) > 420) {
      this.virtualMediaMs = nowMs
    }
    this.ensureLoop()
  }

  /**
   * Smartly updates dataset: if items were only appended (e.g. user sent a danmaku),
   * performs incremental O(log N) binary insertion WITHOUT wiping active screen bullets!
   */
  public setItems(items: readonly UnifiedDanmakuItem[]): void {
    if (
      this.sortedItems.length > 0 &&
      items.length >= this.sortedItems.length &&
      items.length - this.sortedItems.length <= 5
    ) {
      const added: UnifiedDanmakuItem[] = []
      for (const item of items) {
        if (!this.itemIds.has(item.id)) {
          added.push(item)
        }
      }
      if (added.length === items.length - this.sortedItems.length) {
        for (const item of added) {
          this.insertSorted(item)
        }
        this.ensureLoop()
        return
      }
    }

    this.sortedItems = [...items].sort((a, b) => a.timeMs - b.timeMs)
    this.itemIds = new Set(this.sortedItems.map((i) => i.id))
    this.injectedIds.clear()
    const nowMs = Math.max(0, this.virtualMediaMs >= 0 ? this.virtualMediaMs : 0)
    this.resetTimeline(nowMs)
    this.ensureLoop()
  }

  public inject(item: UnifiedDanmakuItem): void {
    if (!this.settings.enabled) return
    this.injectedIds.add(item.id)
    if (!this.itemIds.has(item.id)) {
      this.insertSorted(item)
    }
    this.spawnBullet(item, true)
    this.dirty = true
    this.ensureLoop()
  }

  public destroy(): void {
    this.stopLoop()
    this.activeBullets = []
    this.scrollLaneTail = []
    this.spriteCache.clear()
    this.clearCanvas()
  }

  private insertSorted(item: UnifiedDanmakuItem): void {
    const pos = binarySearchStart(this.sortedItems, item.timeMs)
    this.sortedItems.splice(pos, 0, item)
    this.itemIds.add(item.id)
    if (pos <= this.nextIndex) {
      this.nextIndex += 1
    }
  }

  private resetTimeline(nowMs: number): void {
    this.activeBullets = []
    this.scrollLaneTail = []
    this.virtualMediaMs = nowMs
    this.nextIndex = binarySearchStart(this.sortedItems, Math.max(0, nowMs - 250))
    this.dirty = true
    this.clearCanvas()
  }

  private clearCanvas(): void {
    if (!this.ctx) return
    this.ctx.setTransform(1, 0, 0, 1, 0, 0)
    this.ctx.clearRect(0, 0, this.canvas.width, this.canvas.height)
  }

  private getOrCreateSprite(text: string, color: string, isSelf: boolean): SpriteBitmap {
    const fontSize = this.effectiveFontSize()
    const key = `${this.dpr}|${fontSize}|${color}|${isSelf ? 1 : 0}|${text}`
    const existing = this.spriteCache.get(key)
    if (existing) {
      // Touch LRU order
      this.spriteCache.delete(key)
      this.spriteCache.set(key, existing)
      return existing
    }

    const font = `600 ${fontSize}px ${FONT_FAMILY}`
    const padX = isSelf ? 8 : 4
    const padY = 4
    const strokeW = Math.max(2, Math.round(fontSize * 0.14))

    const measureCtx = this.ctx
    let textW = text.length * fontSize
    if (measureCtx) {
      measureCtx.font = font
      textW = Math.ceil(measureCtx.measureText(text).width)
    }
    const cssW = Math.max(1, textW + padX * 2)
    const cssH = Math.max(1, Math.round(fontSize * 1.32) + padY * 2)
    const surface = createOffscreenSurface(
      Math.ceil(cssW * this.dpr),
      Math.ceil(cssH * this.dpr),
    )
    const sctx = surface.getContext('2d') as CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D | null
    if (sctx) {
      sctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0)
      sctx.font = font
      sctx.textBaseline = 'top'
      sctx.lineJoin = 'round'
      sctx.lineWidth = strokeW
      sctx.strokeStyle = 'rgba(0, 0, 0, 0.72)'
      sctx.strokeText(text, padX, padY + 1)
      sctx.fillStyle = color
      sctx.fillText(text, padX, padY + 1)
      if (isSelf) {
        sctx.strokeStyle = 'rgba(255, 255, 255, 0.88)'
        sctx.lineWidth = 1.5
        sctx.strokeRect(1.5, 1.5, cssW - 3, cssH - 3)
      }
    }

    const sprite: SpriteBitmap = { canvas: surface, cssW, cssH, padX, padY }
    if (this.spriteCache.size >= SPRITE_CACHE_MAX) {
      const oldest = this.spriteCache.keys().next().value
      if (oldest !== undefined) this.spriteCache.delete(oldest)
    }
    this.spriteCache.set(key, sprite)
    return sprite
  }

  private pickScrollLane(laneCount: number, baseSpeedPxPerSec: number): number | null {
    const effMult = this.settings.speed * Math.max(0.5, this.playbackRate)
    const newSpeed = baseSpeedPxPerSec * effMult
    for (let lane = 0; lane < laneCount; lane++) {
      const tail = this.scrollLaneTail[lane]
      if (!tail) return lane
      const rightEdge = tail.x + tail.width + 24
      if (rightEdge > this.widthCss) continue
      const tailSpeed = tail.baseSpeedPxPerSec * effMult
      if (newSpeed > tailSpeed) {
        const timeTailExit = Math.max(0, (tail.x + tail.width) / Math.max(1, tailSpeed))
        const catchupDist = (newSpeed - tailSpeed) * timeTailExit
        if (catchupDist >= this.widthCss - rightEdge) continue
      }
      return lane
    }
    return null
  }

  private pickStaticLane(mode: 'top' | 'bottom', laneCount: number): number | null {
    let usedMask = 0
    for (const b of this.activeBullets) {
      if (b.mode === mode && b.lane < 30) usedMask |= 1 << b.lane
    }
    for (let lane = 0; lane < laneCount; lane++) {
      if ((usedMask & (1 << lane)) === 0) return lane
    }
    return null
  }

  private spawnBullet(item: UnifiedDanmakuItem, isSelf = false): void {
    const s = this.settings
    if (!isSelf) {
      if (item.mode === 'scroll' && !s.showScroll) return
      if (item.mode === 'top' && !s.showTop) return
      if (item.mode === 'bottom' && !s.showBottom) return
      if (this.activeBullets.length >= densityCap(s.density)) return
    }
    if (this.widthCss <= 1 || this.heightCss <= 1) return

    const fontSize = this.effectiveFontSize()
    const lineHeight = Math.round(fontSize * 1.38)
    const topPad = this.topInsetPx()
    const bottomPad = this.bottomInsetPx()
    const usableHeight = Math.max(lineHeight, Math.floor(this.heightCss * s.areaRatio) - topPad)
    const laneCount = Math.max(1, Math.floor(usableHeight / lineHeight))
    const color = item.color || '#FFFFFF'
    const sprite = this.getOrCreateSprite(item.text, color, isSelf)
    const textWidth = sprite.cssW

    if (item.mode === 'scroll') {
      const baseDurationSec = Math.max(4.5, Math.min(11, (this.widthCss + textWidth) / 145))
      const baseSpeedPxPerSec = (this.widthCss + textWidth) / baseDurationSec
      let lane = this.pickScrollLane(laneCount, baseSpeedPxPerSec)
      if (lane === null) {
        if (!isSelf) return
        lane = 0
      }
      const bullet: ActiveBullet = {
        id: item.id,
        text: item.text,
        color,
        mode: 'scroll',
        lane,
        x: this.widthCss + 6,
        y: topPad + lane * lineHeight,
        width: textWidth,
        baseSpeedPxPerSec,
        remainingSec: 20,
        isSelf,
        sprite,
      }
      this.activeBullets.push(bullet)
      this.scrollLaneTail[lane] = bullet
    } else {
      let lane = this.pickStaticLane(item.mode, Math.max(1, Math.min(laneCount, 6)))
      if (lane === null) {
        if (!isSelf) return
        lane = 0
      }
      const y =
        item.mode === 'top'
          ? topPad + lane * lineHeight
          : Math.max(topPad, this.heightCss - bottomPad - (lane + 1) * lineHeight)
      this.activeBullets.push({
        id: item.id,
        text: item.text,
        color,
        mode: item.mode,
        lane,
        x: Math.max(8, Math.round((this.widthCss - textWidth) / 2)),
        y,
        width: textWidth,
        baseSpeedPxPerSec: 0,
        remainingSec: 4.0,
        isSelf,
        sprite,
      })
    }
  }

  private shouldKeepRunning(): boolean {
    if (!this.settings.enabled || this.widthCss <= 1 || this.heightCss <= 1) return false
    if (this.dirty) return true
    if (!this.isPlaying) return false
    if (this.activeBullets.length > 0) return true
    if (this.nextIndex >= this.sortedItems.length) return false
    // Sleep rAF during long quiet intervals (>750ms until next bullet); syncMediaTime wakes us.
    const nextItem = this.sortedItems[this.nextIndex]!
    return nextItem.timeMs <= Math.max(0, this.virtualMediaMs) + 750
  }

  private ensureLoop(): void {
    if (this.rafId !== null || !this.shouldKeepRunning()) return
    this.lastFrameTs = 0
    this.rafId = window.requestAnimationFrame(this.tick)
  }

  private stopLoop(): void {
    if (this.rafId !== null) {
      window.cancelAnimationFrame(this.rafId)
      this.rafId = null
    }
    this.lastFrameTs = 0
  }

  private tick = (ts: number): void => {
    this.rafId = null
    if (!this.ctx || !this.settings.enabled || this.widthCss <= 1 || this.heightCss <= 1) {
      return
    }

    const dtSec = this.lastFrameTs > 0 ? Math.min(0.1, Math.max(0, (ts - this.lastFrameTs) / 1000)) : 0
    this.lastFrameTs = ts

    let frameMoved = this.dirty
    this.dirty = false

    if (this.isPlaying && dtSec > 0) {
      if (this.virtualMediaMs < 0) {
        this.virtualMediaMs = Math.max(0, this.lastReportedMediaMs)
      } else {
        this.virtualMediaMs += dtSec * 1000 * this.playbackRate
      }

      const windowStart = this.virtualMediaMs - 450
      while (
        this.nextIndex < this.sortedItems.length &&
        this.sortedItems[this.nextIndex]!.timeMs <= this.virtualMediaMs
      ) {
        const candidate = this.sortedItems[this.nextIndex]!
        this.nextIndex += 1
        if (this.injectedIds.delete(candidate.id)) continue
        if (candidate.timeMs >= windowStart) {
          this.spawnBullet(candidate, false)
          frameMoved = true
        }
      }

      if (this.activeBullets.length > 0) {
        const speedMult = this.settings.speed * Math.max(0.5, this.playbackRate)
        const nextActive: ActiveBullet[] = []
        for (const b of this.activeBullets) {
          if (b.mode === 'scroll') {
            b.x -= b.baseSpeedPxPerSec * speedMult * dtSec
            if (b.x + b.width > -12) {
              nextActive.push(b)
            } else if (this.scrollLaneTail[b.lane] === b) {
              this.scrollLaneTail[b.lane] = null
            }
          } else {
            b.remainingSec -= dtSec
            if (b.remainingSec > 0) {
              nextActive.push(b)
            }
          }
        }
        this.activeBullets = nextActive
        frameMoved = true
      }
    }

    if (frameMoved) {
      this.draw()
    }

    if (this.shouldKeepRunning()) {
      this.rafId = window.requestAnimationFrame(this.tick)
    }
  }

  private draw(): void {
    const ctx = this.ctx
    if (!ctx) return
    ctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0)
    ctx.clearRect(0, 0, this.widthCss, this.heightCss)
    if (this.activeBullets.length === 0) return

    ctx.globalAlpha = this.settings.opacity
    for (const b of this.activeBullets) {
      ctx.drawImage(b.sprite.canvas, b.x | 0, b.y | 0, b.sprite.cssW, b.sprite.cssH)
    }
    ctx.globalAlpha = 1
  }
}
