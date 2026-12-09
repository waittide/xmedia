import { onBeforeUnmount, ref } from 'vue'
import { appHostApi, type DirectoryPickerResultDto } from '@/api/appHost'

declare global {
  interface Window {
    __xmediaDirectoryPicked?: () => void
    __xmediaPermissionsChanged?: () => void
    __xmediaIncomingFiles?: () => void
  }
}

export function useAppDirectoryPicker() {
  const picking = ref(false)
  let activeCleanup: (() => void) | null = null

  function cancelActiveWait(): void {
    if (activeCleanup) {
      activeCleanup()
      activeCleanup = null
    }
    picking.value = false
  }

  onBeforeUnmount(() => {
    cancelActiveWait()
  })

  async function pickDirectory(): Promise<DirectoryPickerResultDto> {
    cancelActiveWait()
    picking.value = true
    try {
      const initial = await appHostApi.pickStorageDirectory()
      if (initial.status !== 'pending') {
        picking.value = false
        return initial
      }

      return await new Promise<DirectoryPickerResultDto>((resolve) => {
        let settled = false
        let inFlight = false
        let pollTimer: ReturnType<typeof setInterval> | null = null
        let timeoutTimer: ReturnType<typeof setTimeout> | null = null
        const prevCallback = window.__xmediaDirectoryPicked

        const finish = (result: DirectoryPickerResultDto): void => {
          if (settled) return
          settled = true
          cleanup()
          picking.value = false
          resolve(result)
        }

        const checkResult = async (): Promise<void> => {
          if (settled || inFlight) return
          inFlight = true
          try {
            const polled = await appHostApi.pollStorageDirectoryPick()
            if (polled.status !== 'pending') {
              finish(polled)
            }
          } catch (err) {
            finish({
              status: 'error',
              error: err instanceof Error ? err.message : String(err),
            })
          } finally {
            inFlight = false
          }
        }

        const onWindowWake = (): void => {
          void checkResult()
        }

        const onVisibilityChange = (): void => {
          if (!document.hidden) {
            void checkResult()
          }
        }

        const cleanup = (): void => {
          if (pollTimer) {
            clearInterval(pollTimer)
            pollTimer = null
          }
          if (timeoutTimer) {
            clearTimeout(timeoutTimer)
            timeoutTimer = null
          }
          window.removeEventListener('focus', onWindowWake)
          document.removeEventListener('visibilitychange', onVisibilityChange)
          if (window.__xmediaDirectoryPicked === onCallback) {
            window.__xmediaDirectoryPicked = prevCallback
          }
          if (activeCleanup === cleanup) {
            activeCleanup = null
          }
        }

        const onCallback = (): void => {
          if (prevCallback) {
            try {
              prevCallback()
            } catch {
              // ignore chained listener errors
            }
          }
          void checkResult()
        }

        activeCleanup = cleanup
        window.__xmediaDirectoryPicked = onCallback
        window.addEventListener('focus', onWindowWake)
        document.addEventListener('visibilitychange', onVisibilityChange)
        pollTimer = setInterval(() => {
          void checkResult()
        }, 700)
        timeoutTimer = setTimeout(() => {
          finish({ status: 'cancelled' })
        }, 180_000)
      })
    } catch (err) {
      picking.value = false
      return {
        status: 'error',
        error: err instanceof Error ? err.message : String(err),
      }
    }
  }

  return {
    picking,
    pickDirectory,
    cancelActiveWait,
  }
}
