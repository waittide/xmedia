<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import {
  LuCheck,
  LuChevronDown,
  LuDisc3,
  LuLanguages,
  LuLibrary,
  LuListMusic,
  LuLoader2,
  LuMessageSquare,
  LuMessageSquareOff,
  LuMessageSquareText,
  LuMic2,
  LuPause,
  LuPlay,
  LuRepeat,
  LuRepeat1,
  LuShuffle,
  LuSkipBack,
  LuSkipForward,
  LuSlidersHorizontal,
  LuVolume2,
  LuVolumeX,
  LuX,
} from 'vue-icons-plus/lu'
import {
  interactionsApi,
  localDanmakuToUnified,
  musicInteractionsApi,
  pluginDanmakuToUnified,
  type DanmakuMode,
  type InteractionTargetScope,
  type PluginCommentItemDto,
  type UnifiedDanmakuItem,
} from '@/api/interactions'
import {
  CommentsPanel,
  DanmakuComposerBar,
  DanmakuOverlay,
  DanmakuSettingsPopover,
  useDanmakuState,
  type PluginCommentsLoader,
} from '@/components/interactions'
import {
  AppSlider,
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  TabBar,
  type TabItem,
} from '@/components/ui'
import MediaCoverImage from '@/components/ui/MediaCoverImage.vue'
import { useEscapeStack } from '@/composables/useEscapeStack'
import { useFocusTrap } from '@/composables/useFocusTrap'
import { stripAriaModalOnLeave } from '@/utils/dom'
import { formatTime } from '@/utils/format'
import { buildCoverUrl } from '../api'
import { usePlayerTransportControls } from '../composables/usePlayerTransportControls'
import { useMusicI18n as useI18n } from '../i18n'
import LyricsStageCanvas from './LyricsStageCanvas.vue'
import MusicQualityPickerButton from './MusicQualityPickerButton.vue'
import PlayerOptionsMenuContent from './PlayerOptionsMenuContent.vue'
import QueueListContent from './QueueListContent.vue'

type MobileStageTab = 'cover' | 'lyrics' | 'comments' | 'queue'

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
const router = useRouter()
const escapeStack = useEscapeStack()

const {
  playerStore,
  scrubPreviewSecs,
  savingBookmark,
  downloadingCurrent,
  displayTimeSecs,
  playModeTitle,
  qualityOptions,
  onlineQualityOptions,
  hasQualityMenuItems,
  activeQualityLabel,
  saveCurrentBookmark,
  handleDownloadCurrent,
} = usePlayerTransportControls()

const overlayRef = ref<HTMLElement | null>(null)
const danmakuRef = ref<InstanceType<typeof DanmakuOverlay> | null>(null)
const showQueuePanel = ref(false)
const showCommentsPanel = ref(false)
const showTranslation = ref(true)
const mobileTab = ref<MobileStageTab>('lyrics')

const {
  danmakuSettings,
  sendingDanmaku,
  toggleDanmaku: toggleMusicDanmaku,
  beginLoad: beginMusicDmLoad,
  submitDanmaku: submitMusicDanmaku,
} = useDanmakuState('music')
const localMusicDanmaku = ref<UnifiedDanmakuItem[]>([])
const pluginMusicDanmaku = ref<UnifiedDanmakuItem[]>([])
const hotCommentBullets = ref<UnifiedDanmakuItem[]>([])

const musicInteractionTarget = computed(() => {
  const item = playerStore.currentItem
  if (!item) return null
  if (item.kind === 'online') {
    const refId = item.track.track_id || item.track.detail_url || item.key
    return {
      scope: 'online' as InteractionTargetScope,
      targetKey: `${item.source_id}::${refId}`,
      sourceId: item.source_id,
      sourceName: item.source_name,
      trackId: item.track.track_id || null,
      detailUrl: item.track.detail_url || null,
    }
  }
  if (item.kind === 'remote') {
    return {
      scope: 'remote' as InteractionTargetScope,
      targetKey: item.key,
      sourceId: null,
      sourceName: '',
      trackId: null,
      detailUrl: null,
    }
  }
  const tracked = item.track.online_tracking
  if (tracked?.source_id && tracked.item_id) {
    return {
      scope: 'online' as InteractionTargetScope,
      targetKey: `${tracked.source_id}::${tracked.item_id}`,
      sourceId: tracked.source_id,
      sourceName: '',
      trackId: tracked.item_id,
      detailUrl: null,
    }
  }
  return {
    scope: 'local' as InteractionTargetScope,
    targetKey: item.track.id,
    sourceId: null,
    sourceName: '',
    trackId: null,
    detailUrl: null,
  }
})

const musicPluginCommentsLoader = computed<PluginCommentsLoader | null>(() => {
  const target = musicInteractionTarget.value
  if (!target?.sourceId) return null
  return ({ page, sort, signal }) =>
    musicInteractionsApi.fetchOnlineComments(
      {
        source_id: target.sourceId!,
        target_id: target.trackId,
        track_id: target.trackId,
        detail_url: target.detailUrl,
        page,
        sort,
      },
      { signal },
    )
})

const mergedMusicDanmaku = computed<UnifiedDanmakuItem[]>(() => [
  ...localMusicDanmaku.value,
  ...pluginMusicDanmaku.value,
  ...(pluginMusicDanmaku.value.length === 0 ? hotCommentBullets.value : []),
])

function synthesizeBulletsFromComments(comments: PluginCommentItemDto[]): void {
  const durMs = Math.max(45_000, Math.round((playerStore.durationSecs || 180) * 1000))
  const usable = comments
    .map((c) => ({
      id: c.id,
      text: c.content.replace(/\s+/g, ' ').trim(),
      author: c.author,
    }))
    .filter((c) => c.text.length > 0 && c.text.length <= 72)
    .slice(0, 30)
  if (usable.length === 0) {
    hotCommentBullets.value = []
    return
  }
  const step = Math.max(2500, Math.floor((durMs - 6000) / Math.max(1, usable.length)))
  hotCommentBullets.value = usable.map((c, idx) => ({
    id: `hot:${c.id}`,
    timeMs: 3000 + idx * step,
    mode: 'scroll',
    color: '#FFFFFF',
    text: c.text,
    author: c.author,
    source: 'plugin',
  }))
}

async function loadMusicStageDanmaku(): Promise<void> {
  const target = musicInteractionTarget.value
  if (!playerStore.lyricsOpen || !danmakuSettings.value.enabled || !target) return
  const { signal, isCurrent } = beginMusicDmLoad()

  localMusicDanmaku.value = []
  pluginMusicDanmaku.value = []
  hotCommentBullets.value = []

  const tasks: Array<Promise<void>> = [
    interactionsApi
      .listDanmaku(
        {
          media_kind: 'music',
          target_scope: target.scope,
          target_key: target.targetKey,
        },
        { signal },
      )
      .then((res) => {
        if (!isCurrent()) return
        localMusicDanmaku.value = res.items.map(localDanmakuToUnified)
      })
      .catch(() => {}),
  ]

  if (target.sourceId) {
    tasks.push(
      musicInteractionsApi
        .fetchOnlineDanmaku(
          {
            source_id: target.sourceId,
            target_id: target.trackId,
            detail_url: target.detailUrl,
          },
          { signal },
        )
        .then((res) => {
          if (!isCurrent()) return
          pluginMusicDanmaku.value = res.items.map(pluginDanmakuToUnified)
          if (res.items.length === 0 && musicPluginCommentsLoader.value) {
            return musicPluginCommentsLoader
              .value({ page: 1, sort: 'hot', signal })
              .then((cRes) => {
                if (!isCurrent()) return
                synthesizeBulletsFromComments(cRes.items)
              })
              .catch(() => {})
          }
        })
        .catch(() => {}),
    )
  }

  await Promise.allSettled(tasks)
}

async function handleSendMusicDanmaku(payload: {
  text: string
  mode: DanmakuMode
  color: string
}): Promise<void> {
  const target = musicInteractionTarget.value
  if (!target) return
  const created = await submitMusicDanmaku(
    {
      targetScope: target.scope,
      targetKey: target.targetKey,
      anchorMs: Math.max(0, Math.round(playerStore.currentTimeSecs * 1000)),
    },
    payload,
  )
  if (!created) return
  const unified = localDanmakuToUnified(created)
  localMusicDanmaku.value = [...localMusicDanmaku.value, unified]
  danmakuRef.value?.inject(unified)
}

useFocusTrap(overlayRef, () => playerStore.lyricsOpen && Boolean(playerStore.currentTrack))

escapeStack.register(
  () => playerStore.lyricsOpen && Boolean(playerStore.currentTrack),
  () => {
    if (showQueuePanel.value || showCommentsPanel.value) {
      closeRightStage()
      return
    }
    playerStore.lyricsOpen = false
  },
)

watch(
  () => playerStore.lyricsOpen,
  (isOpen) => {
    if (!isOpen) {
      showQueuePanel.value = false
      showCommentsPanel.value = false
      mobileTab.value = 'lyrics'
      scrubPreviewSecs.value = null
    }
  },
)

watch(
  () => [playerStore.lyricsOpen, danmakuSettings.value.enabled, musicInteractionTarget.value?.targetKey],
  () => {
    void loadMusicStageDanmaku()
  },
)

watch(mobileTab, (tab) => {
  showQueuePanel.value = tab === 'queue'
  showCommentsPanel.value = tab === 'comments'
})

const backdropCoverUrl = computed(() => {
  const tr = playerStore.currentTrack
  if (!tr) return null
  if (tr.kind !== 'local') return tr.cover_url || null
  return tr.cover_key && tr.cover_id ? buildCoverUrl(tr.cover_id, 512) : null
})

const artworkCoverUrl = computed(() => {
  const tr = playerStore.currentTrack
  if (!tr) return null
  if (tr.kind !== 'local') return tr.cover_url || null
  return tr.cover_key && tr.cover_id ? buildCoverUrl(tr.cover_id, 640) : null
})

const backdropStyle = computed(() => {
  if (!backdropCoverUrl.value) return undefined
  const escaped = backdropCoverUrl.value.replace(/["\\]/g, '\\$&')
  return { backgroundImage: `url("${escaped}")` }
})

const mobileStageTabs = computed<TabItem<MobileStageTab>[]>(() => [
  { value: 'cover', label: t('player.tabCover') },
  { value: 'lyrics', label: t('player.tabLyrics') },
  { value: 'comments', label: t('player.tabComments') },
  {
    value: 'queue',
    label: t('player.tabQueue'),
    badge: playerStore.queue.length > 0 ? playerStore.queue.length : undefined,
  },
])

const hasTranslatedLyrics = computed(() => {
  const tl = playerStore.translatedLyrics
  return Boolean(tl && (tl.lines.length > 0 || tl.plain_text.trim().length > 0))
})

function closeRightStage(): void {
  showQueuePanel.value = false
  showCommentsPanel.value = false
  mobileTab.value = 'lyrics'
}

function toggleQueueStage(): void {
  if (showQueuePanel.value) {
    closeRightStage()
  } else {
    showCommentsPanel.value = false
    showQueuePanel.value = true
    mobileTab.value = 'queue'
  }
}

function toggleCommentsStage(): void {
  if (showCommentsPanel.value) {
    closeRightStage()
  } else {
    showQueuePanel.value = false
    showCommentsPanel.value = true
    mobileTab.value = 'comments'
  }
}

function navigateAndClose(path: string): void {
  playerStore.lyricsOpen = false
  void router.push(path)
}
</script>

<template><Teleport to="body">
    <Transition name="md-fade" @before-leave="stripAriaModalOnLeave">
      <div
        v-if="playerStore.lyricsOpen && playerStore.currentTrack"
        ref="overlayRef"
        role="dialog"
        :aria-modal="playerStore.lyricsOpen && playerStore.currentTrack ? 'true' : undefined"
        data-player-shortcuts
        tabindex="-1"
        :aria-label="t('player.lyricsTitle')"
        class="fixed inset-0 z-[var(--z-fullscreen)] flex h-dvh w-screen flex-col overflow-hidden bg-background text-foreground outline-none"
      >
        <div
          v-if="backdropCoverUrl"
          class="pointer-events-none absolute inset-0 scale-125 bg-cover bg-center opacity-20 blur-3xl"
          :style="backdropStyle"
        /><div
          class="pointer-events-none absolute inset-0 bg-gradient-to-b from-background/70 via-background/85 to-background/96"
        /><header
          class="relative z-10 flex shrink-0 items-center justify-between gap-3 pt-[calc(var(--safe-area-top)+0.75rem)] pb-3 pl-[calc(var(--safe-area-left)+1rem)] pr-[calc(var(--safe-area-right)+1rem)] sm:pt-[calc(var(--safe-area-top)+1rem)] sm:pb-4 sm:pl-[calc(var(--safe-area-left)+2rem)] sm:pr-[calc(var(--safe-area-right)+2rem)]"
        >
          <div class="flex min-w-0 items-center gap-2">
            <Button variant="secondary" @click="playerStore.lyricsOpen = false"><component :is="LuChevronDown" class="size-4 shrink-0" aria-hidden="true" />{{ t('player.closeLyricsBtn') }}</Button><span
              v-if="playerStore.qualitySummary"
              class="text-[11px] font-medium hidden font-mono text-muted-foreground sm:inline"
            >
              {{ playerStore.qualitySummary }}
            </span>
          </div><div class="flex shrink-0 items-center gap-1.5">
            <MusicQualityPickerButton
              :quality-options="qualityOptions"
              :online-quality-options="onlineQualityOptions"
              :has-quality-menu-items="hasQualityMenuItems"
              :active-quality-label="activeQualityLabel"
              side="bottom"
            />
            <Button :variant="((v) => v === 'filled' ? 'default' : v === 'tonal' ? 'secondary' : v === 'outlined' ? 'outline' : 'ghost')(showTranslation ? 'tonal' : 'standard')" size="icon-sm" v-if="hasTranslatedLyrics" :aria-label="t('player.translationToggle')" :title="t('player.translationToggle')" @click="showTranslation = !showTranslation" :class="(showTranslation) ? 'bg-accent text-accent-foreground' : ''"><component :is="LuLanguages" class="size-4" aria-hidden="true" /></Button><Button
              variant="ghost"
              size="icon-sm"
              :aria-label="globalT('interactions.musicDanmakuToggle')"
              :title="globalT('interactions.musicDanmakuToggle')"
              :class="danmakuSettings.enabled ? 'bg-accent text-primary' : ''"
              @click="toggleMusicDanmaku"
            >
              <component :is="danmakuSettings.enabled ? LuMessageSquareText : LuMessageSquareOff" class="size-4" aria-hidden="true" />
            </Button><DanmakuSettingsPopover
              v-if="danmakuSettings.enabled"
              v-model="danmakuSettings"
              :count="mergedMusicDanmaku.length"
              side="bottom"
            /><Button
              variant="ghost"
              size="icon-sm"
              :aria-label="t('player.tabComments')"
              :title="t('player.tabComments')"
              class="hidden md:inline-flex"
              :class="showCommentsPanel ? 'bg-accent text-accent-foreground' : ''"
              @click="toggleCommentsStage"
            >
              <component :is="LuMessageSquare" class="size-4" aria-hidden="true" />
            </Button><Button :variant="((v) => v === 'filled' ? 'default' : v === 'tonal' ? 'secondary' : v === 'outlined' ? 'outline' : 'ghost')(showQueuePanel ? 'tonal' : 'standard')" size="icon-sm" :aria-label="t('player.queueTitle')" :title="t('player.queueTitle')" @click="toggleQueueStage" class="hidden md:inline-flex" :class="(showQueuePanel) ? 'bg-accent text-accent-foreground' : ''"><component :is="LuListMusic" class="size-4" aria-hidden="true" /></Button><DropdownMenu v-if="playerStore.currentTrack"><DropdownMenuTrigger as-child><Button variant="ghost" size="icon-sm" :aria-label="t('player.optionsMenu')" :title="t('player.optionsMenu')"><component :is="LuSlidersHorizontal" class="size-4" aria-hidden="true" /></Button></DropdownMenuTrigger><DropdownMenuContent align="end" side="bottom"><PlayerOptionsMenuContent
                :quality-options="qualityOptions"
                :online-quality-options="onlineQualityOptions"
                :has-quality-menu-items="hasQualityMenuItems"
                :saving-bookmark="savingBookmark"
                :downloading-current="downloadingCurrent"
                show-entity-links
                @download="handleDownloadCurrent"
                @bookmark="saveCurrentBookmark"
                @navigate="navigateAndClose"
              /></DropdownMenuContent></DropdownMenu>
          </div>
        </header><!-- Playback Error Banner (Retry MUST remain the first <button> inside [role="alert"]) --><div
          v-if="playerStore.playbackError"
          role="alert"
          class="relative z-10 mx-4 mb-2 flex items-center justify-between gap-2 rounded-md bg-destructive/15 px-4 py-2 text-xs text-destructive sm:mx-8 md:mx-auto md:w-full md:max-w-5xl"
        >
          <span class="min-w-0 flex-1 truncate" :title="playerStore.playbackError">
            {{ playerStore.playbackError }}
          </span><div class="flex shrink-0 items-center gap-1">
            <Button variant="secondary" @click="playerStore.retryCurrentPlayback()">{{ t('player.retryPlayback') }}</Button><Button variant="ghost" size="icon-sm" :aria-label="t('player.dismissError')" :title="t('player.dismissError')" @click="playerStore.dismissPlaybackError()"><component :is="LuX" class="size-4" aria-hidden="true" /></Button>
          </div>
        </div><div class="relative z-10 pl-[calc(var(--safe-area-left)+1rem)] pr-[calc(var(--safe-area-right)+1rem)] md:hidden">
          <TabBar v-model="mobileTab" :tabs="mobileStageTabs" :aria-label="t('player.lyricsTitle')" />
        </div><div class="relative min-h-0 flex-1 overflow-hidden">
          <DanmakuOverlay
            v-if="danmakuSettings.enabled && !showCommentsPanel && !showQueuePanel"
            ref="danmakuRef"
            :items="mergedMusicDanmaku"
            :current-time-secs="playerStore.currentTimeSecs"
            :is-playing="playerStore.isPlaying"
            :settings="danmakuSettings"
          /><div
            class="relative z-10 mx-auto grid h-full min-h-0 w-full max-w-6xl grid-cols-1 gap-6 overflow-hidden pb-[calc(var(--safe-area-bottom)+1.5rem)] pl-[calc(var(--safe-area-left)+1.5rem)] pr-[calc(var(--safe-area-right)+1.5rem)] sm:pl-[calc(var(--safe-area-left)+2.5rem)] sm:pr-[calc(var(--safe-area-right)+2.5rem)] md:grid-cols-12 md:gap-10 md:pb-[calc(var(--safe-area-bottom)+2rem)]"
          >
          <div
            class="min-h-0 min-w-0 flex-col items-center overflow-y-auto py-2 md:col-span-5 md:flex md:py-4"
            :class="mobileTab === 'cover' ? 'flex' : 'hidden'"
          >
            <div class="cover-panel my-auto w-full max-w-xs shrink-0 sm:max-w-sm">
              <MediaCoverImage
                :src="artworkCoverUrl"
                :alt="playerStore.currentTrack.title"
                loading="eager"
                rounded="rounded-lg"
                :fallback-icon="LuDisc3"
                class="cover-art mx-auto w-full max-w-[clamp(7rem,100dvh-24rem,24rem)] shadow-lg"
              />
              <div class="cover-info mt-4 flex min-w-0 items-start justify-between gap-3 md:mt-6">
                <div class="min-w-0 flex-1">
                  <h1 class="text-xl font-semibold tracking-tight truncate text-foreground">
                    {{ playerStore.currentTrack.title }}
                  </h1><div
                    class="mt-1 flex flex-wrap items-center gap-1.5 text-sm wrap-anywhere text-muted-foreground"
                  >
                    <template v-if="playerStore.currentLocalTrack">
                      <button
                        type="button"
                        class="cursor-pointer transition-colors hover:text-primary hover:underline"
                        @click="
                          navigateAndClose(
                            `/music/library?artist=${playerStore.currentLocalTrack.artist_id}`,
                          )
                        "
                      >
                        {{ playerStore.currentLocalTrack.artist_name }}
                      </button><span aria-hidden="true">·</span><button
                        type="button"
                        class="cursor-pointer truncate transition-colors hover:text-primary hover:underline"
                        @click="
                          navigateAndClose(`/music/item/${playerStore.currentLocalTrack.album_id}`)
                        "
                      >
                        {{ playerStore.currentLocalTrack.album_title }}
                      </button>
                    </template><template v-else>
                      <span>{{ playerStore.currentTrack.artist_name }}</span><template v-if="playerStore.currentTrack.album_title">
                        <span aria-hidden="true">·</span><span class="truncate">{{ playerStore.currentTrack.album_title }}</span>
                      </template>
                    </template>
                  </div>
                </div><Button variant="ghost" size="icon" :title="
                    playerStore.isCurrentOnlineTracked
                      ? t('online.trackedInLibrary')
                      : t('online.trackToLibrary')
                  " v-if="playerStore.isCurrentOnline" :loading="playerStore.trackingCurrentOnline" :aria-label="
                    playerStore.isCurrentOnlineTracked
                      ? t('online.trackedInLibrary')
                      : t('online.trackToLibrary')
                  " @click="playerStore.trackCurrentOnlineToLibrary()" :class="(playerStore.isCurrentOnlineTracked) ? 'bg-accent text-accent-foreground' : ''"><LuCheck v-if="playerStore.isCurrentOnlineTracked" class="h-5 w-5 text-primary" /><LuLibrary v-else class="h-5 w-5 text-muted-foreground" /></Button>
              </div><div class="cover-progress mt-3 md:mt-5">
                <AppSlider
                  :model-value="playerStore.currentTimeSecs"
                  :min="0"
                  :max="Math.max(1, playerStore.durationSecs)"
                  :step="0.2"
                  :buffered="playerStore.bufferedPercent"
                  commit-on-release
                  always-show-thumb
                  :aria-label="t('player.playbackProgress')"
                  :aria-value-text="`${formatTime(displayTimeSecs)} / ${formatTime(playerStore.durationSecs)}`"
                  @preview="scrubPreviewSecs = $event"
                  @commit="playerStore.seekTo($event)"
                /><div class="text-[11px] font-medium mt-1 flex justify-between font-mono tabular-nums">
                  <span
                    :class="scrubPreviewSecs !== null ? 'text-primary' : 'text-muted-foreground'"
                  >
                    {{ formatTime(displayTimeSecs) }}
                  </span><span class="text-muted-foreground">
                    {{ formatTime(playerStore.durationSecs) }}
                  </span>
                </div>
              </div><div class="cover-controls mt-3 flex items-center justify-between gap-1 md:mt-4 md:justify-center md:gap-4">
                <Button :variant="((v) => v === 'filled' ? 'default' : v === 'tonal' ? 'secondary' : v === 'outlined' ? 'outline' : 'ghost')(playerStore.playMode !== 'sequence' ? 'tonal' : 'standard')" size="icon" :aria-label="playModeTitle" :title="playModeTitle" @click="playerStore.cyclePlayMode()" :class="(playerStore.playMode !== 'sequence') ? 'bg-accent text-accent-foreground' : ''"><LuRepeat1 v-if="playerStore.playMode === 'loop_one'" class="h-5 w-5" /><LuShuffle v-else-if="playerStore.playMode === 'shuffle'" class="h-5 w-5" /><LuRepeat v-else class="h-5 w-5" /></Button><Button variant="ghost" size="icon" :aria-label="t('player.prev')" :title="t('player.prev')" @click="playerStore.playPrev()"><LuSkipBack class="h-6 w-6 fill-current text-foreground" /></Button><button
                  type="button"
                  :disabled="!playerStore.currentTrack || playerStore.onlineResolving"
                  :aria-busy="playerStore.onlineResolving ? 'true' : undefined"
                  class="flex h-14 w-14 cursor-pointer items-center justify-center rounded-full bg-primary text-primary-foreground shadow-md transition-colors duration-150 disabled:cursor-not-allowed disabled:bg-foreground/12 disabled:text-foreground/38 disabled:shadow-none"
                  :title="
                    playerStore.onlineResolving
                      ? t('player.resolvingStream')
                      : playerStore.isPlaying
                        ? t('player.pause')
                        : t('player.play')
                  "
                  :aria-label="
                    playerStore.onlineResolving
                      ? t('player.resolvingStream')
                      : playerStore.isPlaying
                        ? t('player.pause')
                        : t('player.play')
                  "
                  @click="playerStore.togglePlay()"
                >
                  <LuLoader2 v-if="playerStore.onlineResolving" class="h-6 w-6 animate-spin" /><LuPause v-else-if="playerStore.isPlaying" class="h-6 w-6 fill-current" /><LuPlay v-else class="ml-0.5 h-6 w-6 fill-current" />
                </button><Button variant="ghost" size="icon" :aria-label="t('player.next')" :title="t('player.next')" @click="playerStore.playNext()"><LuSkipForward class="h-6 w-6 fill-current text-foreground" /></Button><Button variant="ghost" size="icon" :aria-label="t('player.queueTitle')" :title="t('player.queueTitle')" @click="mobileTab = 'queue'" class="md:hidden"><component :is="LuListMusic" class="size-4" aria-hidden="true" /></Button>
              </div><div class="cover-volume mt-3 flex items-center gap-2 md:mt-4">
                <Button variant="ghost" size="icon-sm" :aria-label="playerStore.muted ? t('player.unmute') : t('player.mute')" :title="playerStore.muted ? t('player.unmute') : t('player.mute')" @click="playerStore.toggleMute()"><component :is="playerStore.muted || playerStore.volume === 0 ? LuVolumeX : LuVolume2" class="size-4" aria-hidden="true" /></Button><div class="min-w-0 flex-1">
                  <AppSlider
                    :model-value="playerStore.muted ? 0 : playerStore.volume"
                    :min="0"
                    :max="1"
                    :step="0.02"
                    :commit-on-release="false"
                    :always-show-thumb="false"
                    :aria-label="t('player.volume')"
                    @update:model-value="playerStore.setVolume($event)"
                  />
                </div>
              </div>
            </div>
          </div><div
            class="min-h-0 flex-col md:col-span-7 md:flex"
            :class="mobileTab !== 'cover' ? 'flex' : 'hidden'"
          >
            <template v-if="showQueuePanel">
              <div class="flex items-center justify-between py-3">
                <div class="flex items-center gap-2">
                  <LuListMusic class="h-4 w-4 text-primary" aria-hidden="true" /><span class="text-base font-semibold text-foreground">
                    {{ t('player.queueTitle') }}
                  </span><span class="text-xs font-medium text-muted-foreground">
                    {{ t('common.tracksCount', { count: playerStore.queue.length }) }}
                  </span>
                </div><Button variant="ghost" @click="closeRightStage" class="hidden md:inline-flex"><component :is="LuMic2" class="size-4 shrink-0" aria-hidden="true" />{{ t('player.lyricsTitle') }}</Button>
              </div><div class="min-h-0 flex-1 overflow-y-auto pb-4">
                <QueueListContent :active="showQueuePanel" compact />
              </div>
            </template><template v-else-if="showCommentsPanel && musicInteractionTarget">
              <div class="flex items-center justify-between py-3">
                <div class="flex items-center gap-2">
                  <LuMessageSquare class="h-4 w-4 text-primary" aria-hidden="true" /><span class="text-base font-semibold text-foreground">
                    {{ t('player.tabComments') }}
                  </span>
                </div><Button variant="ghost" @click="closeRightStage" class="hidden md:inline-flex"><component :is="LuMic2" class="size-4 shrink-0" aria-hidden="true" />{{ t('player.lyricsTitle') }}</Button>
              </div><div class="min-h-0 flex-1 overflow-y-auto pb-4">
                <CommentsPanel
                  media-kind="music"
                  :target-scope="musicInteractionTarget.scope"
                  :target-key="musicInteractionTarget.targetKey"
                  :plugin-loader="musicPluginCommentsLoader"
                  :plugin-source-name="musicInteractionTarget.sourceName"
                  :active="showCommentsPanel"
                  compact
                  @plugin-comments-loaded="synthesizeBulletsFromComments"
                />
              </div>
            </template><template v-else>
              <LyricsStageCanvas
                :show-translation="showTranslation"
                :active="playerStore.lyricsOpen && !showQueuePanel && !showCommentsPanel"
              />
              <div v-if="danmakuSettings.enabled" class="mt-2 flex shrink-0 justify-center">
                <DanmakuComposerBar
                  compact
                  :sending="sendingDanmaku"
                  @send="handleSendMusicDanmaku"
                />
              </div>
            </template><div
              class="mt-2 flex shrink-0 items-center justify-between gap-3 rounded-lg bg-card/80 px-3.5 py-2.5 md:hidden"
            >
              <div class="min-w-0 flex-1">
                <p class="text-sm font-medium truncate text-foreground">
                  {{ playerStore.currentTrack.title }}
                </p><p class="text-xs truncate text-muted-foreground">
                  {{ playerStore.currentTrack.artist_name }}
                </p>
              </div><div class="flex shrink-0 items-center gap-1">
                <Button variant="ghost" size="icon-sm" :aria-label="t('player.prev')" @click="playerStore.playPrev()"><LuSkipBack class="h-4 w-4 fill-current text-foreground" /></Button><Button variant="default" size="icon" :loading="playerStore.onlineResolving" :disabled="!playerStore.currentTrack || playerStore.onlineResolving" :aria-label="playerStore.isPlaying ? t('player.pause') : t('player.play')" @click="playerStore.togglePlay()"><LuPause v-if="playerStore.isPlaying" class="h-4 w-4 fill-current" /><LuPlay v-else class="ml-0.5 h-4 w-4 fill-current" /></Button><Button variant="ghost" size="icon-sm" :aria-label="t('player.next')" @click="playerStore.playNext()"><LuSkipForward class="h-4 w-4 fill-current text-foreground" /></Button>
              </div>
            </div>
          </div>
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
@media (520px <= width < 840px) and (max-height: 520px) {
  .cover-panel {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(15rem, 1.5fr);
    align-items: center;
    column-gap: 1rem;
    max-width: 36rem;
  }
  .cover-art {
    grid-row: span 4;
    max-width: min(48dvh, 100%);
  }
  .cover-info, .cover-progress, .cover-controls, .cover-volume {
    margin-top: 0;
  }
}
@media (min-width: 840px) and (max-height: 520px) {
  .cover-art {
    max-width: 6rem;
  }
}
</style>
