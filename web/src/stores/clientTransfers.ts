import { computed, ref } from 'vue'
import { defineStore } from 'pinia'
import { localizeApiErrorMessage } from '@/i18n/apiErrors'
import type { DomainBackgroundDownloadTask, TranslateFn } from '@/sources/domainRegistry'
import type { MediaKind } from '@/types/api'
import { formatBytes } from '@/utils/format'

export type ClientTransferKind = 'download' | 'cache'
export type ClientTransferStatus = 'running' | 'completed' | 'failed' | 'cancelled'

export interface ClientTransferItem {
  id: string
  domain: MediaKind
  kind: ClientTransferKind
  title: string
  status: ClientTransferStatus
  loadedBytes: number
  totalBytes: number | null
  progress: number | null
  stageText?: string
  error?: string
  targetRoute?: string
  createdAt: number
  updatedAt: number
  cancellable: boolean
}

export interface ClientDownloadFileOptions {
  domain: MediaKind
  title: string
  url: string
  filename?: string
  targetRoute?: string
}

export interface ClientAsyncTaskUpdater {
  setProgress: (progress: number | null) => void
  setBytes: (loadedBytes: number, totalBytes: number | null) => void
  setStageText: (text?: string) => void
}

export interface ClientTrackAsyncTaskOptions {
  domain: MediaKind
  kind: ClientTransferKind
  title: string
  targetRoute?: string
  stageText?: string
  cancellable?: boolean
  run: (signal: AbortSignal, updater: ClientAsyncTaskUpdater) => Promise<void>
}

const MAX_RETAINED_FINISHED = 24

function triggerDirectLink(url: string, suggestedFilename?: string): void {
  if (!url) return
  const link = document.createElement('a')
  link.href = url
  link.rel = 'noopener'
  if (suggestedFilename) {
    link.download = suggestedFilename
  }
  document.body.appendChild(link)
  link.click()
  document.body.removeChild(link)
}

function saveBlobToBrowser(blob: Blob, filename: string): void {
  const objectUrl = URL.createObjectURL(blob)
  try {
    triggerDirectLink(objectUrl, filename)
  } finally {
    window.setTimeout(() => {
      URL.revokeObjectURL(objectUrl)
    }, 60_000)
  }
}

function parseFilenameFromContentDisposition(header: string | null): string | undefined {
  if (!header) return undefined
  const utf8Match = /filename\*\s*=\s*UTF-8''([^;]+)/i.exec(header)
  if (utf8Match?.[1]) {
    try {
      return decodeURIComponent(utf8Match[1].trim().replace(/^"|"$/g, ''))
    } catch {
      return utf8Match[1].trim().replace(/^"|"$/g, '')
    }
  }
  const plainMatch = /filename\s*=\s*("?)([^";]+)\1/i.exec(header)
  return plainMatch?.[2]?.trim() || undefined
}

async function readErrorMessage(res: Response): Promise<string> {
  const ct = (res.headers.get('content-type') || '').toLowerCase()
  if (ct.includes('application/json')) {
    try {
      const body = (await res.json()) as { message?: string; error?: string; code?: string }
      const raw = body?.message || body?.error || `HTTP ${res.status}`
      return localizeApiErrorMessage(raw)
    } catch {
      return `HTTP ${res.status}`
    }
  }
  try {
    const text = (await res.text()).trim()
    if (text && text.length <= 240) {
      return localizeApiErrorMessage(text)
    }
  } catch {
    // ignore text parse errors
  }
  return `HTTP ${res.status}`
}

function isAbortError(err: unknown): boolean {
  return (
    (err instanceof DOMException && err.name === 'AbortError') ||
    (err instanceof Error && err.name === 'AbortError')
  )
}

function isCrossOriginUrl(rawUrl: string): boolean {
  if (typeof window === 'undefined') return false
  try {
    const target = new URL(rawUrl, window.location.href)
    return target.origin !== window.location.origin
  } catch {
    return false
  }
}

export const useClientTransfersStore = defineStore('clientTransfers', () => {
  const tasks = ref<ClientTransferItem[]>([])
  const controllers = new Map<string, AbortController>()
  let seq = 0

  const activeCount = computed(() => tasks.value.filter((t) => t.status === 'running').length)
  const failedCount = computed(() => tasks.value.filter((t) => t.status === 'failed').length)
  const finishedCount = computed(() => tasks.value.filter((t) => t.status !== 'running').length)

  function createId(prefix: string): string {
    seq += 1
    return `client-${prefix}-${Date.now()}-${seq}`
  }

  function pruneFinished(): void {
    const finished = tasks.value.filter((t) => t.status !== 'running')
    if (finished.length <= MAX_RETAINED_FINISHED) return
    const dropIds = new Set(
      finished
        .slice()
        .sort((a, b) => a.updatedAt - b.updatedAt)
        .slice(0, finished.length - MAX_RETAINED_FINISHED)
        .map((t) => t.id),
    )
    tasks.value = tasks.value.filter((t) => !dropIds.has(t.id))
  }

  function updateTask(id: string, patch: Partial<ClientTransferItem>): void {
    const item = tasks.value.find((t) => t.id === id)
    if (!item) return
    Object.assign(item, patch, { updatedAt: Date.now() })
  }

  function hasTask(id: string): boolean {
    return tasks.value.some((t) => t.id === id)
  }

  function cancelTask(id: string): void {
    const controller = controllers.get(id)
    if (controller) {
      controller.abort()
      controllers.delete(id)
    }
    const item = tasks.value.find((t) => t.id === id)
    if (item && item.status === 'running') {
      item.status = 'cancelled'
      item.progress = null
      item.updatedAt = Date.now()
    }
  }

  function deleteTask(id: string): void {
    const controller = controllers.get(id)
    if (controller) {
      controller.abort()
      controllers.delete(id)
    }
    tasks.value = tasks.value.filter((t) => t.id !== id)
  }

  function clearFinished(): void {
    tasks.value = tasks.value.filter((t) => t.status === 'running')
  }

  function resetState(): void {
    for (const controller of controllers.values()) {
      controller.abort()
    }
    controllers.clear()
    tasks.value = []
  }

  async function streamResponseToBlob(
    id: string,
    url: string,
    signal: AbortSignal,
    fallbackFilename?: string,
  ): Promise<{ blob: Blob; filename: string }> {
    const res = await fetch(url, {
      credentials: 'include',
      signal,
    })
    if (!res.ok) {
      throw new Error(await readErrorMessage(res))
    }

    const totalHeader = res.headers.get('content-length')
    const parsedTotal = totalHeader ? Number(totalHeader) : Number.NaN
    const totalBytes = Number.isFinite(parsedTotal) && parsedTotal > 0 ? parsedTotal : null
    const headerFilename = parseFilenameFromContentDisposition(
      res.headers.get('content-disposition'),
    )
    const filename = headerFilename || fallbackFilename || 'download'
    const contentType = res.headers.get('content-type') || 'application/octet-stream'

    updateTask(id, {
      loadedBytes: 0,
      totalBytes,
      progress: totalBytes ? 0 : null,
      stageText: undefined,
    })

    if (!res.body?.getReader) {
      const blob = await res.blob()
      updateTask(id, {
        loadedBytes: blob.size,
        totalBytes: blob.size || totalBytes,
        progress: 100,
      })
      return { blob, filename }
    }

    const reader = res.body.getReader()
    const chunks: Uint8Array<ArrayBuffer>[] = []
    let loaded = 0
    let lastUiUpdate = 0

    for (;;) {
      const { done, value } = await reader.read()
      if (done) break
      if (value) {
        chunks.push(new Uint8Array(value))
        loaded += value.byteLength
        const now = performance.now()
        if (now - lastUiUpdate >= 80) {
          lastUiUpdate = now
          updateTask(id, {
            loadedBytes: loaded,
            totalBytes,
            progress: totalBytes ? Math.min(99, Math.round((loaded / totalBytes) * 100)) : null,
          })
        }
      }
    }

    const blob = new Blob(chunks, { type: contentType })
    updateTask(id, {
      loadedBytes: loaded,
      totalBytes: totalBytes ?? loaded,
      progress: 100,
    })
    return { blob, filename }
  }

  async function downloadFile(options: ClientDownloadFileOptions): Promise<void> {
    const now = Date.now()
    const id = createId('dl')
    const controller = new AbortController()
    controllers.set(id, controller)

    tasks.value.unshift({
      id,
      domain: options.domain,
      kind: 'download',
      title: options.title,
      status: 'running',
      loadedBytes: 0,
      totalBytes: null,
      progress: null,
      targetRoute: options.targetRoute,
      createdAt: now,
      updatedAt: now,
      cancellable: true,
    })

    try {
      const { blob, filename } = await streamResponseToBlob(
        id,
        options.url,
        controller.signal,
        options.filename,
      )
      saveBlobToBrowser(blob, filename)
      updateTask(id, { status: 'completed', progress: 100, error: undefined })
    } catch (err) {
      if (isAbortError(err) || controller.signal.aborted) {
        updateTask(id, { status: 'cancelled', progress: null })
        return
      }
      if (err instanceof TypeError && isCrossOriginUrl(options.url)) {
        // Cross-origin URL without CORS headers: hand off to browser navigation download.
        triggerDirectLink(options.url, options.filename)
        updateTask(id, { status: 'completed', progress: 100, error: undefined })
        return
      }
      const message = err instanceof Error ? err.message : String(err)
      updateTask(id, { status: 'failed', progress: null, error: message })
      throw new Error(message)
    } finally {
      controllers.delete(id)
      pruneFinished()
    }
  }

  async function downloadResolvedFile(options: {
    domain: MediaKind
    title: string
    stageText?: string
    targetRoute?: string
    resolve: (signal: AbortSignal) => Promise<{ url: string; filename?: string }>
  }): Promise<void> {
    const now = Date.now()
    const id = createId('dl')
    const controller = new AbortController()
    controllers.set(id, controller)

    tasks.value.unshift({
      id,
      domain: options.domain,
      kind: 'download',
      title: options.title,
      status: 'running',
      loadedBytes: 0,
      totalBytes: null,
      progress: null,
      stageText: options.stageText,
      targetRoute: options.targetRoute,
      createdAt: now,
      updatedAt: now,
      cancellable: true,
    })

    let resolvedUrl = ''
    let resolvedFilename: string | undefined
    try {
      const resolved = await options.resolve(controller.signal)
      if (controller.signal.aborted) {
        updateTask(id, { status: 'cancelled', progress: null })
        return
      }
      resolvedUrl = resolved.url
      resolvedFilename = resolved.filename
      const { blob, filename } = await streamResponseToBlob(
        id,
        resolvedUrl,
        controller.signal,
        resolvedFilename,
      )
      saveBlobToBrowser(blob, filename)
      updateTask(id, { status: 'completed', progress: 100, error: undefined })
    } catch (err) {
      if (isAbortError(err) || controller.signal.aborted) {
        updateTask(id, { status: 'cancelled', progress: null })
        return
      }
      if (err instanceof TypeError && resolvedUrl && isCrossOriginUrl(resolvedUrl)) {
        triggerDirectLink(resolvedUrl, resolvedFilename)
        updateTask(id, { status: 'completed', progress: 100, error: undefined })
        return
      }
      const message = err instanceof Error ? err.message : String(err)
      updateTask(id, { status: 'failed', progress: null, error: message })
      throw new Error(message)
    } finally {
      controllers.delete(id)
      pruneFinished()
    }
  }

  async function trackAsyncTask(options: ClientTrackAsyncTaskOptions): Promise<void> {
    const now = Date.now()
    const id = createId(options.kind)
    const controller = new AbortController()
    if (options.cancellable) {
      controllers.set(id, controller)
    }

    tasks.value.unshift({
      id,
      domain: options.domain,
      kind: options.kind,
      title: options.title,
      status: 'running',
      loadedBytes: 0,
      totalBytes: null,
      progress: null,
      stageText: options.stageText,
      targetRoute: options.targetRoute,
      createdAt: now,
      updatedAt: now,
      cancellable: Boolean(options.cancellable),
    })

    const updater: ClientAsyncTaskUpdater = {
      setProgress(progress) {
        updateTask(id, { progress })
      },
      setBytes(loadedBytes, totalBytes) {
        updateTask(id, {
          loadedBytes,
          totalBytes,
          progress:
            totalBytes && totalBytes > 0
              ? Math.min(99, Math.round((loadedBytes / totalBytes) * 100))
              : null,
        })
      },
      setStageText(stageText) {
        updateTask(id, { stageText })
      },
    }

    try {
      await options.run(controller.signal, updater)
      if (controller.signal.aborted) {
        updateTask(id, { status: 'cancelled', progress: null })
        return
      }
      updateTask(id, { status: 'completed', progress: 100, error: undefined })
    } catch (err) {
      if (isAbortError(err) || controller.signal.aborted) {
        updateTask(id, { status: 'cancelled', progress: null })
        return
      }
      const message = err instanceof Error ? err.message : String(err)
      updateTask(id, { status: 'failed', progress: null, error: message })
      throw err
    } finally {
      controllers.delete(id)
      pruneFinished()
    }
  }

  function toBackgroundTasks(t: TranslateFn): DomainBackgroundDownloadTask[] {
    return tasks.value.map((task) => {
      const isActive = task.status === 'running'
      let metaText = ''
      if (task.status === 'running') {
        if (task.stageText) {
          metaText = task.stageText
        } else if (task.totalBytes && task.totalBytes > 0) {
          metaText = `${formatBytes(task.loadedBytes)} / ${formatBytes(task.totalBytes)}`
        } else if (task.loadedBytes > 0) {
          metaText = formatBytes(task.loadedBytes)
        } else {
          metaText =
            task.kind === 'cache' ? t('transfers.statusCaching') : t('transfers.statusDownloading')
        }
      } else if (task.status === 'completed') {
        const label =
          task.kind === 'cache' ? t('transfers.statusCached') : t('transfers.statusDownloaded')
        metaText = task.loadedBytes > 0 ? `${label} · ${formatBytes(task.loadedBytes)}` : label
      } else if (task.status === 'cancelled') {
        metaText = t('transfers.statusCancelled')
      } else {
        metaText = t('transfers.statusFailed')
      }

      return {
        id: task.id,
        domain: task.domain,
        status: task.status,
        isActive,
        sortTime: task.updatedAt,
        title: task.title,
        badge: t(`app.domains.${task.domain}`),
        metaText,
        errorText: task.status === 'failed' ? task.error : undefined,
        progress: task.status === 'completed' ? 100 : isActive ? task.progress : null,
        targetRoute: task.status === 'completed' ? task.targetRoute : undefined,
        canCancel: isActive && task.cancellable,
        canDelete: !isActive,
        busy: false,
      }
    })
  }

  return {
    tasks,
    activeCount,
    failedCount,
    finishedCount,
    hasTask,
    downloadFile,
    downloadResolvedFile,
    trackAsyncTask,
    cancelTask,
    deleteTask,
    clearFinished,
    resetState,
    toBackgroundTasks,
  }
})
