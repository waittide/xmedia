import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import {
  appHostApi,
  type ImportIncomingFileResponse,
  type IncomingFileDto,
} from '@/api/appHost'
import { useAppClientStore } from '@/stores/appServers'
import { useAuthStore } from '@/stores/auth'
import { useSnackbarStore } from '@/stores/snackbar'
import type { MediaKind } from '@/types/api'

function domainTargetRoute(result: ImportIncomingFileResponse, action: string): string {
  if (action === 'view') {
    if (result.kind === 'book') return `/book/play/${encodeURIComponent(result.item_id)}`
    if (result.kind === 'comic') return `/comic/item/${encodeURIComponent(result.item_id)}`
    if (result.kind === 'video') return `/video/play/${encodeURIComponent(result.item_id)}`
  }
  return `/${result.kind}/library`
}

export function useIncomingFiles() {
  const { t } = useI18n()
  const router = useRouter()
  const appClientStore = useAppClientStore()
  const authStore = useAuthStore()
  const snackbarStore = useSnackbarStore()

  const unrecognizedFiles = ref<IncomingFileDto[]>([])
  const processingIncoming = ref(false)
  let inFlight = false
  let rerunRequested = false

  function isReady(): boolean {
    return (
      appClientStore.isStandaloneApp &&
      authStore.isAuthenticated &&
      appClientStore.onboardingCompleted
    )
  }

  async function processPendingIncomingFiles(): Promise<void> {
    if (!isReady()) return
    if (inFlight) {
      rerunRequested = true
      return
    }
    inFlight = true
    processingIncoming.value = true
    try {
      const { files } = await appHostApi.listIncomingFiles()
      if (!files.length) {
        unrecognizedFiles.value = []
        return
      }

      const stillUnrecognized: IncomingFileDto[] = []
      let lastImported: { result: ImportIncomingFileResponse; action: string } | null = null
      let importedCount = 0

      for (const file of files) {
        const kind = file.detected_kind ?? null
        if (!kind || !authStore.hasModule(kind)) {
          stillUnrecognized.push(file)
          continue
        }

        try {
          const result = await appHostApi.importIncomingFile(file.id, kind)
          importedCount += 1
          lastImported = { result, action: file.action }
        } catch (err) {
          snackbarStore.show({
            message: t('incomingFiles.importFailed', {
              name: file.filename,
              error: err instanceof Error ? err.message : String(err),
            }),
            tone: 'error',
          })
          stillUnrecognized.push(file)
        }
      }

      unrecognizedFiles.value = stillUnrecognized

      if (importedCount === 1 && lastImported) {
        const domainLabel = t(`domains.${lastImported.result.kind}`)
        snackbarStore.show(
          t('incomingFiles.importedSingle', {
            title: lastImported.result.title || lastImported.result.filename,
            domain: domainLabel,
          }),
        )
        const target = domainTargetRoute(lastImported.result, lastImported.action)
        if (router.currentRoute.value.fullPath !== target) {
          await router.push(target).catch(() => {})
        }
      } else if (importedCount > 1 && lastImported) {
        snackbarStore.show(t('incomingFiles.importedBatch', { count: importedCount }))
        const target = `/${lastImported.result.kind}/library`
        if (router.currentRoute.value.fullPath !== target) {
          await router.push(target).catch(() => {})
        }
      }
    } catch {
      // Non-fatal on transient startup errors.
    } finally {
      inFlight = false
      processingIncoming.value = false
      if (rerunRequested) {
        rerunRequested = false
        void processPendingIncomingFiles()
      }
    }
  }

  async function importUnrecognizedAs(file: IncomingFileDto, kind: MediaKind): Promise<void> {
    if (processingIncoming.value) return
    processingIncoming.value = true
    try {
      const result = await appHostApi.importIncomingFile(file.id, kind)
      unrecognizedFiles.value = unrecognizedFiles.value.filter((item) => item.id !== file.id)
      const domainLabel = t(`domains.${result.kind}`)
      snackbarStore.show(
        t('incomingFiles.importedSingle', {
          title: result.title || result.filename,
          domain: domainLabel,
        }),
      )
      const target = domainTargetRoute(result, file.action)
      await router.push(target).catch(() => {})
    } catch (err) {
      snackbarStore.show({
        message: t('incomingFiles.importFailed', {
          name: file.filename,
          error: err instanceof Error ? err.message : String(err),
        }),
        tone: 'error',
      })
    } finally {
      processingIncoming.value = false
    }
  }

  async function dismissUnrecognized(file: IncomingFileDto): Promise<void> {
    try {
      await appHostApi.dismissIncomingFile(file.id)
    } catch {
      // ignore network error and still hide locally
    }
    unrecognizedFiles.value = unrecognizedFiles.value.filter((item) => item.id !== file.id)
  }

  let prevCallback: (() => void) | undefined

  const onHostIncoming = (): void => {
    if (prevCallback) {
      try {
        prevCallback()
      } catch {
        // ignore chained callback errors
      }
    }
    void processPendingIncomingFiles()
  }

  const onWindowFocus = (): void => {
    void processPendingIncomingFiles()
  }

  const onVisibilityChange = (): void => {
    if (!document.hidden) {
      void processPendingIncomingFiles()
    }
  }

  watch(
    () => [
      appClientStore.isStandaloneApp,
      authStore.isAuthenticated,
      appClientStore.onboardingCompleted,
    ],
    ([standalone, authed, onboarded]) => {
      if (standalone && authed && onboarded) {
        void processPendingIncomingFiles()
      }
    },
    { immediate: true },
  )

  onMounted(() => {
    prevCallback = window.__xmediaIncomingFiles
    window.__xmediaIncomingFiles = onHostIncoming
    window.addEventListener('focus', onWindowFocus)
    document.addEventListener('visibilitychange', onVisibilityChange)
  })

  onBeforeUnmount(() => {
    if (window.__xmediaIncomingFiles === onHostIncoming) {
      window.__xmediaIncomingFiles = prevCallback
    }
    window.removeEventListener('focus', onWindowFocus)
    document.removeEventListener('visibilitychange', onVisibilityChange)
  })

  return {
    unrecognizedFiles,
    processingIncoming,
    processPendingIncomingFiles,
    importUnrecognizedAs,
    dismissUnrecognized,
  }
}
