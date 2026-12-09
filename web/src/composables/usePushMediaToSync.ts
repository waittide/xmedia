import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  appHostApi,
  AppHostApiError,
  type PushMediaResultDto,
  type PushMediaTargetInput,
} from '@/api/appHost'
import { useAppClientStore } from '@/stores/appServers'
import { useSnackbarStore } from '@/stores/snackbar'

export function usePushMediaToSync() {
  const { t } = useI18n()
  const appClientStore = useAppClientStore()
  const snackbarStore = useSnackbarStore()

  const pushing = ref(false)
  const pushingKeys = ref<Set<string>>(new Set())

  const showPushAction = computed(() => appClientStore.syncConfigured)
  const canPushMedia = computed(() => appClientStore.canPushMediaToSync)
  const pushMenuLabel = computed(() =>
    canPushMedia.value
      ? t('syncPush.actionBtn')
      : `${t('syncPush.actionBtn')} (${t('syncPush.adminOnlySuffix')})`,
  )

  function isPushing(key?: string): boolean {
    if (key) return pushingKeys.value.has(key)
    return pushing.value
  }

  async function pushMedia(
    targets: PushMediaTargetInput[],
    key?: string,
  ): Promise<PushMediaResultDto | null> {
    if (targets.length === 0) return null
    if (!appClientStore.syncConfigured) return null
    if (!appClientStore.canPushMediaToSync) {
      snackbarStore.show({
        message: t('syncPush.adminOnlyToast'),
        tone: 'error',
      })
      return null
    }
    if (key && pushingKeys.value.has(key)) return null

    pushing.value = true
    if (key) {
      const next = new Set(pushingKeys.value)
      next.add(key)
      pushingKeys.value = next
    }

    snackbarStore.show(t('syncPush.pushingToast'))

    try {
      const res = await appHostApi.pushMediaToSync(targets)
      if (res.uploaded > 0 && res.already_exists === 0 && res.skipped === 0 && res.failed === 0) {
        snackbarStore.show(t('syncPush.uploadedToast', { count: res.uploaded }))
      } else if (
        res.uploaded === 0 &&
        res.already_exists > 0 &&
        res.skipped === 0 &&
        res.failed === 0
      ) {
        snackbarStore.show(t('syncPush.alreadyExistsToast', { count: res.already_exists }))
      } else if (
        res.uploaded === 0 &&
        res.already_exists === 0 &&
        res.skipped > 0 &&
        res.failed === 0
      ) {
        const firstReason = res.items.find((i) => i.outcome === 'skipped')?.message
        snackbarStore.show({
          message: firstReason
            ? t('syncPush.allSkippedWithReasonToast', { reason: firstReason })
            : t('syncPush.allSkippedToast', { count: res.skipped }),
          tone: 'error',
        })
      } else if (res.failed > 0 && res.uploaded === 0 && res.already_exists === 0) {
        const firstErr = res.items.find((i) => i.outcome === 'failed')?.message
        snackbarStore.show({
          message: firstErr
            ? t('syncPush.failedWithReasonToast', { reason: firstErr })
            : t('syncPush.failedToast', { count: res.failed }),
          tone: 'error',
        })
      } else {
        snackbarStore.show({
          message: t('syncPush.summaryToast', {
            uploaded: res.uploaded,
            exists: res.already_exists,
            skipped: res.skipped,
            failed: res.failed,
          }),
          tone: res.failed > 0 ? 'error' : 'default',
        })
      }
      return res
    } catch (err) {
      if (err instanceof AppHostApiError && err.status === 403) {
        void appClientStore.refreshSyncStatus()
      }
      snackbarStore.show({
        message: err instanceof Error ? err.message : String(err),
        tone: 'error',
      })
      return null
    } finally {
      if (key) {
        const done = new Set(pushingKeys.value)
        done.delete(key)
        pushingKeys.value = done
      }
      if (pushingKeys.value.size === 0) {
        pushing.value = false
      }
    }
  }

  return {
    showPushAction,
    canPushMedia,
    pushMenuLabel,
    pushing,
    isPushing,
    pushMedia,
  }
}
