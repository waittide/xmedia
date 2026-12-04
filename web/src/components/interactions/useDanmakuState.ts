import { onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  interactionsApi,
  loadDanmakuSettings,
  saveDanmakuSettings,
  type DanmakuMode,
  type DanmakuSettings,
  type InteractionTargetScope,
  type LocalDanmakuDto,
} from '@/api/interactions'
import { useSnackbarStore } from '@/stores/snackbar'

export type DanmakuDomain = 'video' | 'music' | 'comic'

export interface SendDanmakuTarget {
  targetScope: InteractionTargetScope
  targetKey: string
  subKey?: string
  anchorMs?: number
  pageIndex?: number | null
  paragraphIndex?: number | null
}

/**
 * Shared danmaku settings persistence, toggle, race-guarded AbortController loader,
 * and authenticated danmaku submission with toast feedback for Video, Music, and Comic.
 */
export function useDanmakuState(domain: DanmakuDomain) {
  const { t } = useI18n({ useScope: 'global' })
  const snackbar = useSnackbarStore()

  const danmakuSettings = ref<DanmakuSettings>(loadDanmakuSettings(domain))
  const sendingDanmaku = ref(false)

  let loadAbort: AbortController | null = null
  let loadSeq = 0

  watch(
    danmakuSettings,
    (next) => {
      saveDanmakuSettings(domain, next)
    },
    { deep: true },
  )

  function toggleDanmaku(): void {
    danmakuSettings.value = {
      ...danmakuSettings.value,
      enabled: !danmakuSettings.value.enabled,
    }
  }

  function beginLoad(): { signal: AbortSignal; isCurrent: () => boolean } {
    loadAbort?.abort()
    const controller = new AbortController()
    loadAbort = controller
    const seq = ++loadSeq
    return {
      signal: controller.signal,
      isCurrent: () => seq === loadSeq,
    }
  }

  function cancelLoad(): void {
    loadAbort?.abort()
    loadAbort = null
  }

  async function submitDanmaku(
    target: SendDanmakuTarget,
    payload: { text: string; mode: DanmakuMode; color: string },
  ): Promise<LocalDanmakuDto | null> {
    if (!target.targetKey || sendingDanmaku.value) return null
    sendingDanmaku.value = true
    try {
      const created = await interactionsApi.createDanmaku({
        media_kind: domain,
        target_scope: target.targetScope,
        target_key: target.targetKey,
        sub_key: target.subKey || undefined,
        anchor_ms: target.anchorMs,
        page_index: target.pageIndex,
        paragraph_index: target.paragraphIndex,
        mode: payload.mode,
        color: payload.color,
        text: payload.text,
      })
      snackbar.show({ message: t('interactions.danmakuSentToast') })
      return created
    } catch (err) {
      snackbar.show({
        message: err instanceof Error ? err.message : String(err),
        tone: 'error',
      })
      return null
    } finally {
      sendingDanmaku.value = false
    }
  }

  onBeforeUnmount(() => {
    cancelLoad()
  })

  return {
    danmakuSettings,
    sendingDanmaku,
    toggleDanmaku,
    beginLoad,
    cancelLoad,
    submitDanmaku,
  }
}
