import { computed, ref, watch, type ComputedRef, type Ref } from 'vue'
import {
  interactionsApi,
  localDanmakuToUnified,
  pluginDanmakuToUnified,
  videoInteractionsApi,
  type DanmakuMode,
  type InteractionTargetScope,
  type LocalVideoXmlDanmakuDto,
  type PluginDanmakuItemDto,
  type UnifiedDanmakuItem,
} from '@/api/interactions'
import { useDanmakuState, type PluginCommentsLoader } from '@/components/interactions'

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
  const { danmakuSettings, sendingDanmaku, beginLoad, submitDanmaku } = useDanmakuState('video')

  const localDanmaku = ref<UnifiedDanmakuItem[]>([])
  const pluginDanmaku = ref<UnifiedDanmakuItem[]>([])
  const xmlDanmaku = ref<UnifiedDanmakuItem[]>([])
  const externalDanmaku = ref<UnifiedDanmakuItem[]>([])
  const activeExternalLabel = ref<string | null>(null)
  const hasUploadedXml = ref(false)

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
    const { signal, isCurrent } = beginLoad()

    localDanmaku.value = []
    pluginDanmaku.value = []
    xmlDanmaku.value = []
    externalDanmaku.value = []
    activeExternalLabel.value = null
    hasUploadedXml.value = false

    const tasks: Array<Promise<void>> = []

    tasks.push(
      interactionsApi
        .listDanmaku(
          {
            media_kind: 'video',
            target_scope: opts.targetScope.value,
            target_key: key,
            sub_key: opts.subKey.value || undefined,
          },
          { signal },
        )
        .then((res) => {
          if (!isCurrent()) return
          localDanmaku.value = res.items.map(localDanmakuToUnified)
        })
        .catch(() => {}),
    )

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
            { signal },
          )
          .then((res) => {
            if (!isCurrent()) return
            pluginDanmaku.value = res.items.map(pluginDanmakuToUnified)
          })
          .catch(() => {}),
      )
    }

    const localVid = opts.localVideoId.value
    if (localVid) {
      tasks.push(
        videoInteractionsApi
          .getLocalXmlDanmaku(localVid, { signal })
          .then((res) => {
            if (!isCurrent()) return
            hasUploadedXml.value = res.has_uploaded
            xmlDanmaku.value = res.items.map(pluginDanmakuToUnified)
          })
          .catch(() => {}),
      )
    }

    await Promise.allSettled(tasks)
  }

  async function sendDanmaku(payload: {
    text: string
    mode: DanmakuMode
    color: string
  }): Promise<UnifiedDanmakuItem | null> {
    const created = await submitDanmaku(
      {
        targetScope: opts.targetScope.value,
        targetKey: opts.targetKey.value,
        subKey: opts.subKey.value,
        anchorMs: Math.max(0, Math.round(opts.currentTimeSecs.value * 1000)),
      },
      payload,
    )
    if (!created) return null
    const unified = localDanmakuToUnified(created)
    localDanmaku.value = [...localDanmaku.value, unified]
    return unified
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
