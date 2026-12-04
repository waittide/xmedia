import { computed, ref, watch, type ComputedRef, type Ref } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  interactionsApi,
  loadDanmakuSettings,
  localDanmakuToUnified,
  pluginDanmakuToUnified,
  saveDanmakuSettings,
  videoInteractionsApi,
  type DanmakuMode,
  type DanmakuSettings,
  type InteractionTargetScope,
  type LocalVideoXmlDanmakuDto,
  type PluginDanmakuItemDto,
  type UnifiedDanmakuItem,
} from '@/api/interactions'
import type { PluginCommentsLoader } from '@/components/interactions'
import { useSnackbarStore } from '@/stores/snackbar'

export interface UseVideoInteractionsOptions {
  targetScope: ComputedRef<InteractionTargetScope>
  targetKey: ComputedRef<string>
  subKey: ComputedRef<string>
  localVideoId: ComputedRef<string | null>
  onlineSourceId: ComputedRef<string | null>
  onlinePlayUrl: ComputedRef<string | null>
  onlineDetailUrl: ComputedRef<string | null>
  onlineTargetId: ComputedRef<string | null>
  onlineGroupName: ComputedRef<string | null>
  currentTimeSecs: Ref<number>
}

export function useVideoInteractions(opts: UseVideoInteractionsOptions) {
  const { t } = useI18n()
  const snackbar = useSnackbarStore()

  const danmakuSettings = ref<DanmakuSettings>(loadDanmakuSettings('video'))
  const localDanmaku = ref<UnifiedDanmakuItem[]>([])
  const pluginDanmaku = ref<UnifiedDanmakuItem[]>([])
  const xmlDanmaku = ref<UnifiedDanmakuItem[]>([])
  const externalDanmaku = ref<UnifiedDanmakuItem[]>([])
  const activeExternalLabel = ref<string | null>(null)
  const hasUploadedXml = ref(false)
  const sendingDanmaku = ref(false)

  let loadAbort: AbortController | null = null
  let loadSeq = 0

  watch(
    danmakuSettings,
    (next) => {
      saveDanmakuSettings('video', next)
    },
    { deep: true },
  )

  const mergedDanmaku = computed<UnifiedDanmakuItem[]>(() => [
    ...pluginDanmaku.value,
    ...xmlDanmaku.value,
    ...externalDanmaku.value,
    ...localDanmaku.value,
  ])

  const pluginCommentsLoader = computed<PluginCommentsLoader | null>(() => {
    const srcId = opts.onlineSourceId.value
    if (!srcId) return null
    const targetId = opts.onlineTargetId.value
    const detailUrl = opts.onlineDetailUrl.value
    const playUrl = opts.onlinePlayUrl.value
    return ({ page, sort, signal }) =>
      videoInteractionsApi.fetchOnlineComments(
        {
          source_id: srcId,
          target_id: targetId,
          detail_url: detailUrl,
          play_url: playUrl,
          page,
          sort,
        },
        { signal },
      )
  })

  async function reloadDanmaku(): Promise<void> {
    const key = opts.targetKey.value
    if (!key) return
    loadAbort?.abort()
    const controller = new AbortController()
    loadAbort = controller
    const seq = ++loadSeq

    localDanmaku.value = []
    pluginDanmaku.value = []
    xmlDanmaku.value = []
    externalDanmaku.value = []
    activeExternalLabel.value = null
    hasUploadedXml.value = false

    const tasks: Array<Promise<void>> = []

    // 1. Local DB danmaku
    tasks.push(
      interactionsApi
        .listDanmaku(
          {
            media_kind: 'video',
            target_scope: opts.targetScope.value,
            target_key: key,
            sub_key: opts.subKey.value || undefined,
          },
          { signal: controller.signal },
        )
        .then((res) => {
          if (seq !== loadSeq) return
          localDanmaku.value = res.items.map(localDanmakuToUnified)
        })
        .catch(() => {
          // Non-fatal
        }),
    )

    // 2. Native plugin danmaku (when online source is active)
    const srcId = opts.onlineSourceId.value
    const playUrl = opts.onlinePlayUrl.value
    if (srcId && (playUrl || opts.onlineTargetId.value || opts.onlineDetailUrl.value)) {
      tasks.push(
        videoInteractionsApi
          .fetchOnlineDanmaku(
            {
              source_id: srcId,
              play_url: playUrl,
              detail_url: opts.onlineDetailUrl.value,
              target_id: opts.onlineTargetId.value,
              group_name: opts.onlineGroupName.value,
            },
            { signal: controller.signal },
          )
          .then((res) => {
            if (seq !== loadSeq) return
            pluginDanmaku.value = res.items.map(pluginDanmakuToUnified)
          })
          .catch(() => {
            // Non-fatal: source might not support danmaku or upstream failed
          }),
      )
    }

    // 3. Local video sidecar / uploaded XML danmaku
    const localVid = opts.localVideoId.value
    if (localVid) {
      tasks.push(
        videoInteractionsApi
          .getLocalXmlDanmaku(localVid, { signal: controller.signal })
          .then((res) => {
            if (seq !== loadSeq) return
            hasUploadedXml.value = res.has_uploaded
            xmlDanmaku.value = res.items.map(pluginDanmakuToUnified)
          })
          .catch(() => {
            // Non-fatal
          }),
      )
    }

    await Promise.allSettled(tasks)
  }

  async function sendDanmaku(payload: {
    text: string
    mode: DanmakuMode
    color: string
  }): Promise<UnifiedDanmakuItem | null> {
    const key = opts.targetKey.value
    if (!key || sendingDanmaku.value) return null
    sendingDanmaku.value = true
    try {
      const created = await interactionsApi.createDanmaku({
        media_kind: 'video',
        target_scope: opts.targetScope.value,
        target_key: key,
        sub_key: opts.subKey.value || undefined,
        anchor_ms: Math.max(0, Math.round(opts.currentTimeSecs.value * 1000)),
        mode: payload.mode,
        color: payload.color,
        text: payload.text,
      })
      const unified = localDanmakuToUnified(created)
      localDanmaku.value = [...localDanmaku.value, unified]
      snackbar.show({ message: t('interactions.danmakuSentToast') })
      return unified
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

  function applyExternalDanmaku(payload: { items: PluginDanmakuItemDto[]; label: string }): void {
    externalDanmaku.value = payload.items.map((item) => ({
      ...pluginDanmakuToUnified(item),
      source: 'external',
    }))
    activeExternalLabel.value = payload.label
  }

  function clearExternalDanmaku(): void {
    externalDanmaku.value = []
    activeExternalLabel.value = null
  }

  function applyLocalXmlDanmaku(payload: LocalVideoXmlDanmakuDto): void {
    hasUploadedXml.value = payload.has_uploaded
    xmlDanmaku.value = payload.items.map(pluginDanmakuToUnified)
  }

  function clearLocalXmlDanmaku(): void {
    hasUploadedXml.value = false
    xmlDanmaku.value = []
    // Re-check whether a sidecar XML file exists underneath.
    const localVid = opts.localVideoId.value
    if (localVid) {
      void videoInteractionsApi
        .getLocalXmlDanmaku(localVid)
        .then((res) => {
          hasUploadedXml.value = res.has_uploaded
          xmlDanmaku.value = res.items.map(pluginDanmakuToUnified)
        })
        .catch(() => {})
    }
  }

  watch(
    () => [
      opts.targetScope.value,
      opts.targetKey.value,
      opts.subKey.value,
      opts.localVideoId.value,
      opts.onlineSourceId.value,
      opts.onlinePlayUrl.value,
    ],
    () => {
      void reloadDanmaku()
    },
    { immediate: true },
  )

  return {
    danmakuSettings,
    mergedDanmaku,
    sendingDanmaku,
    hasUploadedXml,
    activeExternalLabel,
    pluginCommentsLoader,
    reloadDanmaku,
    sendDanmaku,
    applyExternalDanmaku,
    clearExternalDanmaku,
    applyLocalXmlDanmaku,
    clearLocalXmlDanmaku,
  }
}
