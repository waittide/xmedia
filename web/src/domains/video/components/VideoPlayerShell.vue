<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch, type Component } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import {
  LuAlertTriangle,
  LuArrowLeft,
  LuCheck,
  LuChevronDown,
  LuFastForward,
  LuListVideo,
  LuMaximize,
  LuMessageSquare,
  LuMessageSquareOff,
  LuMessageSquareText,
  LuMinimize,
  LuPause,
  LuPictureInPicture2,
  LuPlay,
  LuRefreshCw,
  LuRewind,
  LuSettings,
  LuSkipBack,
  LuSkipForward,
  LuSparkles,
  LuSubtitles,
  LuVolume2,
  LuVolumeX,
} from 'vue-icons-plus/lu'
import type { DanmakuMode, DanmakuSettings, UnifiedDanmakuItem } from '@/api/interactions'
import { appHostApi } from '@/api/appHost'
import { ImmersiveMediaTemplate } from '@/components/domain'
import {
  DanmakuComposerBar,
  DanmakuOverlay,
  DanmakuSettingsPopover,
} from '@/components/interactions'
import {
  AppSlider,
  Button,
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
  type SelectOption,
  SimpleSelect,
  Spinner,
} from '@/components/ui'
import {
  isEditableInputElement,
  useHeldTurnGate,
} from '@/composables/usePageFocusOwnership'
import { useAppClientStore } from '@/stores/appServers'
import { formatTime } from '@/utils/format'
import type {
  VideoElementBindings,
  VideoSubtitleTrackSpec,
} from '../composables/useVideoPlayerCore'
import { useVideoI18n as useI18n } from '../i18n'
import VideoPlayerSheetContent, {
  type VideoPlayerEpisodeItem,
} from './player/VideoPlayerSheetContent.vue'

export type { VideoPlayerEpisodeItem }

const INTERACTIVE_SELECTOR =
  'button, a, input, select, textarea, label, [role="button"], [role="combobox"], [role="slider"], [role="menuitem"], [role="tab"], [role="option"], [data-immersive-ignore]'

const props = withDefaults(
  defineProps<{
    title: string
    subtitle?: string
    description?: string
    backLabel?: string
    loading?: boolean
    loadingText?: string
    buffering?: boolean
    error?: string | null
    errorTitle?: string
    showRetry?: boolean
    isPlaying: boolean
    currentTime: number
    duration: number
    volume: number
    muted: boolean
    playbackRate: number
    hasPrev?: boolean
    hasNext?: boolean
    showFooter?: boolean
    headerSelectValue?: string
    headerSelectOptions?: SelectOption[]
    headerSelectAriaLabel?: string
    qualityValue?: string
    qualityOptions?: SelectOption[]
    lineValue?: string
    lineOptions?: SelectOption[]
    audioValue?: string
    audioOptions?: SelectOption[]
    subtitleValue?: string
    subtitleOptions?: SelectOption[]
    downloadUrl?: string | null
    episodes?: VideoPlayerEpisodeItem[]
    episodeGroupValue?: string
    episodeGroupOptions?: SelectOption[]
    videoElement?: HTMLVideoElement | null
    videoBindings?: VideoElementBindings | null
    subtitleTrack?: VideoSubtitleTrackSpec | null
    nativeMpvActive?: boolean
    enableInteractions?: boolean
    danmakuItems?: UnifiedDanmakuItem[]
    danmakuSettings?: DanmakuSettings | null
    danmakuSending?: boolean
    commentsCount?: number | null
  }>(),
  {
    subtitle: '',
    description: '',
    backLabel: '',
    loading: false,
    loadingText: '',
    buffering: false,
    error: null,
    errorTitle: '',
    showRetry: true,
    hasPrev: false,
    hasNext: false,
    showFooter: true,
    headerSelectValue: '',
    headerSelectOptions: () => [],
    headerSelectAriaLabel: '',
    qualityValue: '',
    qualityOptions: () => [],
    lineValue: '',
    lineOptions: () => [],
    audioValue: '',
    audioOptions: () => [],
    subtitleValue: 'off',
    subtitleOptions: () => [],
    downloadUrl: null,
    episodes: () => [],
    episodeGroupValue: '',
    episodeGroupOptions: () => [],
    videoElement: null,
    videoBindings: null,
    subtitleTrack: null,
    nativeMpvActive: false,
    enableInteractions: false,
    danmakuItems: () => [],
    danmakuSettings: null,
    danmakuSending: false,
    commentsCount: null,
  },
)

const emit = defineEmits<{
  back: []
  retry: []
  'toggle-play': []
  seek: [targetSecs: number]
  'seek-delta': [deltaSecs: number]
  prev: []
  next: []
  'update:volume': [volume: number]
  'adjust-volume': [delta: number]
  'toggle-mute': []
  'update:playbackRate': [rate: number]
  'header-select-change': [value: string]
  'update:quality': [value: string]
  'update:line': [value: string]
  'update:audio': [value: string]
  'update:subtitle': [value: string]
  'select-episode': [id: string]
  'update:danmakuSettings': [settings: DanmakuSettings]
  'send-danmaku': [payload: { text: string; mode: DanmakuMode; color: string }]
}>()

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
const appClientStore = useAppClientStore()
const seekGate = useHeldTurnGate(110)

const shellRootRef = ref<HTMLElement | null>(null)
const stageBoxRef = ref<HTMLElement | null>(null)
const internalVideoEl = ref<HTMLVideoElement | null>(null)

function bindInternalVideo(el: unknown): void {
  const video = el instanceof HTMLVideoElement ? el : null
  internalVideoEl.value = video
  props.videoBindings?.bindElement(video)
}

const immersiveRef = ref<InstanceType<typeof ImmersiveMediaTemplate> | null>(null)
const danmakuRef = ref<InstanceType<typeof DanmakuOverlay> | null>(null)
const activeSheet = ref<'settings' | 'episodes' | 'comments' | 'danmaku-match' | null>(null)
const qualityMenuOpen = ref(false)
const subtitleMenuOpen = ref(false)
const danmakuSettingsOpen = ref(false)
const danmakuInputFocused = ref(false)
const browserFullscreen = ref(false)
const hostFullscreen = ref(false)
const isFullscreen = computed(() => browserFullscreen.value || hostFullscreen.value)
const lastPointerType = ref<string>('mouse')
const scrubbingTime = ref<number | null>(null)

function detectPortraitOrientation(): boolean {
  if (typeof window === 'undefined') return false
  const isTouchDevice = Boolean(window.matchMedia?.('(pointer: coarse)').matches)
  if (isTouchDevice) {
    const orientType = window.screen?.orientation?.type
    if (typeof orientType === 'string') {
      if (orientType.startsWith('portrait')) return true
      if (orientType.startsWith('landscape')) return false
    }
    if (
      typeof window.screen?.width === 'number' &&
      typeof window.screen?.height === 'number' &&
      window.screen.width > 0 &&
      window.screen.height > 0 &&
      window.screen.width !== window.screen.height
    ) {
      return window.screen.height >= window.screen.width
    }
  }
  return window.innerHeight >= window.innerWidth
}

const viewportWidth = ref(typeof window !== 'undefined' ? window.innerWidth : 1280)
const viewportHeight = ref(typeof window !== 'undefined' ? window.innerHeight : 720)
const isPortraitOrientation = ref(detectPortraitOrientation())
const isCompactPortraitViewport = computed(
  () => viewportWidth.value < 600 && isPortraitOrientation.value,
)
const isPortraitSplit = computed(
  () => isCompactPortraitViewport.value && !isFullscreen.value && !props.nativeMpvActive,
)

const portraitTab = ref<'intro' | 'comments'>(props.enableInteractions ? 'comments' : 'intro')
const portraitComposerOpen = ref(false)
const videoContentRect = ref<Record<string, string> | null>(null)
let stageResizeObserver: ResizeObserver | null = null
let observedVideoEl: HTMLVideoElement | null = null

watch(
  () => props.enableInteractions,
  (enabled) => {
    if (!enabled && portraitTab.value === 'comments') {
      portraitTab.value = 'intro'
    } else if (enabled && portraitTab.value === 'intro' && !props.description && props.episodes.length <= 1) {
      portraitTab.value = 'comments'
    }
  },
)

watch(isPortraitSplit, (split) => {
  if (split && activeSheet.value === 'comments') {
    activeSheet.value = null
    portraitTab.value = 'comments'
  }
  void nextTick().then(updateVideoContentRect)
})

function syncViewportSize(): void {
  if (typeof window === 'undefined') return
  viewportWidth.value = window.innerWidth
  viewportHeight.value = window.innerHeight
  isPortraitOrientation.value = detectPortraitOrientation()
  updateVideoContentRect()
}

function updateVideoContentRect(): void {
  const box = stageBoxRef.value
  const video = props.videoElement ?? internalVideoEl.value
  if (!box || !video || !video.videoWidth || !video.videoHeight || props.nativeMpvActive) {
    videoContentRect.value = null
    return
  }
  const cw = box.clientWidth
  const ch = box.clientHeight
  if (cw <= 0 || ch <= 0) {
    videoContentRect.value = null
    return
  }
  const videoRatio = video.videoWidth / video.videoHeight
  const boxRatio = cw / ch
  let w: number
  let h: number
  if (videoRatio > boxRatio) {
    w = cw
    h = cw / videoRatio
  } else {
    h = ch
    w = ch * videoRatio
  }
  const left = Math.max(0, (cw - w) / 2)
  const top = Math.max(0, (ch - h) / 2)
  videoContentRect.value = {
    left: `${Math.round(left)}px`,
    top: `${Math.round(top)}px`,
    width: `${Math.round(w)}px`,
    height: `${Math.round(h)}px`,
  }
}

function detachVideoMetaListeners(): void {
  if (!observedVideoEl) return
  observedVideoEl.removeEventListener('loadedmetadata', updateVideoContentRect)
  observedVideoEl.removeEventListener('resize', updateVideoContentRect)
  observedVideoEl = null
}

function attachVideoMetaListeners(video: HTMLVideoElement | null): void {
  if (observedVideoEl === video) return
  detachVideoMetaListeners()
  if (!video) return
  observedVideoEl = video
  video.addEventListener('loadedmetadata', updateVideoContentRect)
  video.addEventListener('resize', updateVideoContentRect)
  updateVideoContentRect()
}

watch(
  () => props.videoElement ?? internalVideoEl.value,
  (video) => {
    attachVideoMetaListeners(video)
  },
  { immediate: true },
)

const displayedTime = computed(() =>
  scrubbingTime.value !== null ? scrubbingTime.value : props.currentTime,
)

const pipSupported = computed(
  () => typeof document !== 'undefined' && Boolean(document.pictureInPictureEnabled),
)

const hasEpisodes = computed(() => props.episodes.length > 1)

const activeQualityLabel = computed(() => {
  if (props.qualityOptions.length === 0) return ''
  const matched = props.qualityOptions.find((opt) => opt.value === props.qualityValue)
  return matched?.label ?? props.qualityOptions[0]?.label ?? t('player.quality')
})

const hasSubtitleTracks = computed(() => props.subtitleOptions.length > 1)

const isSubtitleActive = computed(
  () =>
    hasSubtitleTracks.value &&
    Boolean(props.subtitleValue) &&
    props.subtitleValue !== 'off',
)

const activeSubtitleLabel = computed(() => {
  if (!hasSubtitleTracks.value) return t('player.subtitles')
  const matched = props.subtitleOptions.find((opt) => opt.value === props.subtitleValue)
  return matched?.label ?? t('player.subtitles')
})

const hudLocked = computed(
  () =>
    !props.isPlaying ||
    props.loading ||
    props.buffering ||
    Boolean(props.error) ||
    activeSheet.value !== null ||
    qualityMenuOpen.value ||
    subtitleMenuOpen.value ||
    danmakuSettingsOpen.value ||
    danmakuInputFocused.value,
)

function syncNativeTextTracks(): void {
  const el = props.videoElement ?? internalVideoEl.value
  if (!el || !el.textTracks) return
  const activeSrc = props.subtitleTrack?.src ?? ''
  const tracks = el.textTracks
  for (let i = 0; i < tracks.length; i += 1) {
    const tr = tracks[i]
    if (!tr) continue
    tr.mode = activeSrc && i === tracks.length - 1 ? 'showing' : 'disabled'
  }
}

watch(
  () => [props.subtitleTrack?.src, props.videoElement, internalVideoEl.value] as const,
  async () => {
    await nextTick()
    syncNativeTextTracks()
  },
  { immediate: true },
)

function handleSelectSubtitle(val: string): void {
  emit('update:subtitle', val)
  const matched = props.subtitleOptions.find((opt) => opt.value === val)
  if (matched) {
    showOsd(
      val === 'off' ? matched.label : `${t('player.subtitles')}: ${matched.label}`,
      LuSubtitles,
    )
  }
}

const sheetTitle = computed(() => {
  if (activeSheet.value === 'episodes') return t('player.episodes')
  if (activeSheet.value === 'settings') return t('player.settings')
  if (activeSheet.value === 'comments') return globalT('interactions.commentsTitle')
  if (activeSheet.value === 'danmaku-match') return globalT('interactions.danmakuMatch')
  return ''
})

const sheetSubtitle = computed(() => {
  if (activeSheet.value === 'episodes' && props.episodes.length > 0) {
    return t('common.episodesCount', { count: props.episodes.length })
  }
  if (activeSheet.value === 'danmaku-match' && props.danmakuItems.length > 0) {
    return globalT('interactions.danmakuCount', { count: props.danmakuItems.length })
  }
  return ''
})

function toggleDanmakuEnabled(): void {
  if (!props.danmakuSettings) return
  const next = { ...props.danmakuSettings, enabled: !props.danmakuSettings.enabled }
  emit('update:danmakuSettings', next)
  showOsd(next.enabled ? globalT('interactions.danmakuOn') : globalT('interactions.danmakuOff'))
}

function injectDanmaku(item: UnifiedDanmakuItem): void {
  danmakuRef.value?.inject(item)
}

function showOsd(text: string, icon?: Component): void {
  immersiveRef.value?.showOsd(text, { icon })
}

function showHud(): void {
  immersiveRef.value?.showHud()
}

function shouldAutoRotateLandscape(): boolean {
  if (typeof window === 'undefined') return false
  if (lastPointerType.value === 'touch') return true
  if (window.matchMedia?.('(pointer: coarse)').matches) return true
  return Math.min(window.innerWidth, window.innerHeight) < 768
}

async function lockLandscapeOrientation(): Promise<void> {
  try {
    const orient = screen.orientation as ScreenOrientation & {
      lock?: (orientation: string) => Promise<void>
    }
    await orient?.lock?.('landscape')
  } catch {
    // Unsupported on desktop / iOS Safari / some WebViews
  }
}

function unlockScreenOrientation(): void {
  try {
    screen.orientation?.unlock?.()
  } catch {
    // ignore
  }
}

async function enterFullscreen(): Promise<void> {
  const rotateLandscape = shouldAutoRotateLandscape()
  hostFullscreen.value = true
  activeSheet.value = null
  portraitComposerOpen.value = false

  if (appClientStore.isStandaloneApp) {
    void appHostApi.setFullscreen(true, rotateLandscape ? 'landscape' : 'auto')
  }

  const root = shellRootRef.value
  if (root && !document.fullscreenElement && typeof root.requestFullscreen === 'function') {
    try {
      await root.requestFullscreen()
    } catch {
      // Android WebView / iOS Safari may reject requestFullscreen on container; hostFullscreen keeps fullscreen active
    }
  }

  if (rotateLandscape) {
    await lockLandscapeOrientation()
  }
  void nextTick().then(updateVideoContentRect)
}

async function exitFullscreen(): Promise<void> {
  const wasActive = hostFullscreen.value || Boolean(document.fullscreenElement)
  hostFullscreen.value = false

  if (document.fullscreenElement && typeof document.exitFullscreen === 'function') {
    try {
      await document.exitFullscreen()
    } catch {
      // ignore
    }
  }

  unlockScreenOrientation()

  if (wasActive && appClientStore.isStandaloneApp) {
    void appHostApi.setFullscreen(false, 'auto')
  }
  void nextTick().then(updateVideoContentRect)
}

function handleFullscreenChange(): void {
  const nowBrowserFs = Boolean(document.fullscreenElement)
  const prevBrowserFs = browserFullscreen.value
  browserFullscreen.value = nowBrowserFs
  if (prevBrowserFs && !nowBrowserFs && hostFullscreen.value) {
    void exitFullscreen()
    return
  }
  void nextTick().then(updateVideoContentRect)
}

async function toggleFullscreen(): Promise<void> {
  if (isFullscreen.value) {
    await exitFullscreen()
  } else {
    await enterFullscreen()
  }
}

function handleTogglePortraitComposer(): void {
  if (props.danmakuSettings && !props.danmakuSettings.enabled) {
    emit('update:danmakuSettings', { ...props.danmakuSettings, enabled: true })
  }
  portraitComposerOpen.value = !portraitComposerOpen.value
}

async function togglePip(): Promise<void> {
  const el = props.videoElement ?? internalVideoEl.value
  if (
    !el ||
    !document.pictureInPictureEnabled ||
    typeof el.requestPictureInPicture !== 'function'
  ) {
    return
  }
  try {
    if (document.pictureInPictureElement) {
      await document.exitPictureInPicture()
    } else if (el.readyState >= 1) {
      await el.requestPictureInPicture()
    }
  } catch {
    // ignore PiP errors
  }
}

function handleBack(): void {
  if (isFullscreen.value && shouldAutoRotateLandscape()) {
    void exitFullscreen()
    return
  }
  if (isFullscreen.value) {
    void exitFullscreen()
  }
  emit('back')
}

function handleStagePointerDown(ev: PointerEvent): void {
  lastPointerType.value = ev.pointerType || 'mouse'
}

function handleStageClick(ev: MouseEvent): void {
  if (props.error) return
  const target = ev.target as HTMLElement | null
  if (!target || target.closest(INTERACTIVE_SELECTOR)) return

  if (lastPointerType.value === 'touch') {
    immersiveRef.value?.toggleHud()
    return
  }

  emit('toggle-play')
  immersiveRef.value?.showHud()
}

function handleStageDblClick(ev: MouseEvent): void {
  if (props.error || lastPointerType.value === 'touch') return
  const target = ev.target as HTMLElement | null
  if (!target || target.closest(INTERACTIVE_SELECTOR)) return
  void toggleFullscreen()
}

function handleSliderInput(val: number): void {
  scrubbingTime.value = val
}

function handleSliderCommit(val: number): void {
  scrubbingTime.value = null
  emit('seek', val)
}

function handleSpeedSelect(rateStr: string): void {
  const rate = Number.parseFloat(rateStr) || 1.0
  emit('update:playbackRate', rate)
  showOsd(`${rate}x`)
}

function handlePickEpisode(id: string): void {
  activeSheet.value = null
  emit('select-episode', id)
}

function isPopupOpen(target: EventTarget | null): boolean {
  if (typeof document !== 'undefined' && document.querySelector('[data-mobile-page], [role="listbox"], [aria-modal="true"]')) {
    return true
  }
  const role = target instanceof HTMLElement ? target.getAttribute('role') : null
  return role === 'combobox' || role === 'listbox' || role === 'option'
}

function onKeydown(ev: KeyboardEvent): void {
  if (activeSheet.value !== null) return
  if (isEditableInputElement(ev.target) || isPopupOpen(ev.target)) return
  if (ev.ctrlKey || ev.metaKey || ev.altKey) return

  if (ev.code === 'Space' && !ev.repeat) {
    ev.preventDefault()
    emit('toggle-play')
    showOsd(
      props.isPlaying ? t('player.pause') : t('player.play'),
      props.isPlaying ? LuPause : LuPlay,
    )
    immersiveRef.value?.showHud()
  } else if (ev.code === 'ArrowRight') {
    ev.preventDefault()
    seekGate.runTurn(ev, () => {
      emit('seek-delta', 10)
      showOsd(t('player.seekForward', { secs: 10 }), LuFastForward)
      immersiveRef.value?.showHud()
    })
  } else if (ev.code === 'ArrowLeft') {
    ev.preventDefault()
    seekGate.runTurn(ev, () => {
      emit('seek-delta', -10)
      showOsd(t('player.seekBackward', { secs: 10 }), LuRewind)
      immersiveRef.value?.showHud()
    })
  } else if (ev.code === 'ArrowUp') {
    ev.preventDefault()
    emit('adjust-volume', 0.05)
    const nextPct = Math.round(Math.min(1, props.volume + 0.05) * 100)
    showOsd(`${t('player.volume')} ${nextPct}%`, LuVolume2)
    immersiveRef.value?.showHud()
  } else if (ev.code === 'ArrowDown') {
    ev.preventDefault()
    emit('adjust-volume', -0.05)
    const nextPct = Math.round(Math.max(0, props.volume - 0.05) * 100)
    showOsd(`${t('player.volume')} ${nextPct}%`, nextPct === 0 ? LuVolumeX : LuVolume2)
    immersiveRef.value?.showHud()
  } else if (ev.key === 'm' || ev.key === 'M') {
    ev.preventDefault()
    emit('toggle-mute')
    showOsd(
      props.muted ? t('player.unmute') : t('player.mute'),
      props.muted ? LuVolume2 : LuVolumeX,
    )
    immersiveRef.value?.showHud()
  } else if (ev.key === 'f' || ev.key === 'F') {
    ev.preventDefault()
    void toggleFullscreen()
  } else if (ev.key === 'p' || ev.key === 'P') {
    ev.preventDefault()
    void togglePip()
  } else if ((ev.key === 'n' || ev.key === 'N') && props.hasNext) {
    ev.preventDefault()
    emit('next')
  }
}

onMounted(() => {
  window.addEventListener('keydown', onKeydown)
  window.addEventListener('resize', syncViewportSize, { passive: true })
  window.addEventListener('orientationchange', syncViewportSize, { passive: true })
  document.addEventListener('fullscreenchange', handleFullscreenChange)
  syncViewportSize()
  handleFullscreenChange()
  if (typeof ResizeObserver !== 'undefined' && stageBoxRef.value) {
    stageResizeObserver = new ResizeObserver(updateVideoContentRect)
    stageResizeObserver.observe(stageBoxRef.value)
  }
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKeydown)
  window.removeEventListener('resize', syncViewportSize)
  window.removeEventListener('orientationchange', syncViewportSize)
  document.removeEventListener('fullscreenchange', handleFullscreenChange)
  stageResizeObserver?.disconnect()
  stageResizeObserver = null
  detachVideoMetaListeners()
  if (isFullscreen.value) {
    void exitFullscreen()
  }
})

defineExpose({
  showHud,
  showOsd,
  toggleFullscreen,
  togglePip,
  injectDanmaku,
})
</script>

<template>
  <div
    ref="shellRootRef"
    class="h-dvh w-screen overflow-hidden"
    :class="
      isPortraitSplit
        ? 'flex flex-col bg-background text-foreground'
        : nativeMpvActive
          ? 'dark md-scheme-dark bg-transparent'
          : 'dark md-scheme-dark bg-black'
    "
  >
    <!-- Dedicated status-bar / notch safe area above the portrait 16:9 player -->
    <div v-if="isPortraitSplit" class="safe-pt shrink-0 bg-black" />

    <!-- Single persistent video stage wrapper so portrait <-> landscape fullscreen never remounts <video> -->
    <div
      :class="
        isPortraitSplit
          ? 'dark md-scheme-dark relative aspect-video w-full shrink-0 overflow-hidden bg-black'
          : 'relative h-full w-full overflow-hidden'
      "
    >
      <ImmersiveMediaTemplate
        ref="immersiveRef"
        :title="title"
        :subtitle="subtitle"
        dark-scheme
        :contained="isPortraitSplit"
        :stage-bg-class="nativeMpvActive ? 'bg-transparent text-foreground' : 'bg-black text-foreground'"
        :auto-hide="true"
        :auto-hide-delay-ms="2800"
        :lock-hud="hudLocked"
        :hide-cursor-when-idle="isPlaying"
        :back-label="backLabel || t('player.back')"
        center-tap-mode="disabled"
        :active-sheet="activeSheet"
        :sheet-title="sheetTitle"
        :sheet-subtitle="sheetSubtitle"
        sheet-size="sm"
        :sheet-teleport-to="shellRootRef"
        @update:active-sheet="activeSheet = ($event as 'settings' | 'episodes' | 'comments' | 'danmaku-match' | null)"
        @back="handleBack"
      >
        <template #default="{ hudVisible }">
          <div
            ref="stageBoxRef"
            class="relative flex h-full w-full items-center justify-center"
            :class="nativeMpvActive ? 'bg-transparent' : 'bg-black'"
            @pointerdown="handleStagePointerDown"
            @click="handleStageClick"
            @dblclick="handleStageDblClick"
          >
            <slot>
              <video
                v-if="videoBindings && !nativeMpvActive"
                :ref="bindInternalVideo"
                class="h-full w-full bg-black object-contain"
                crossorigin="use-credentials"
                playsinline
                @loadstart="videoBindings.onBufferingStart"
                @waiting="videoBindings.onBufferingStart"
                @canplay="videoBindings.onBufferingEnd"
                @playing="videoBindings.onBufferingEnd"
                @play="videoBindings.onPlay"
                @pause="videoBindings.onPause"
                @timeupdate="videoBindings.onTimeUpdate"
                @durationchange="videoBindings.onDurationChange"
                @ended="videoBindings.onEnded"
                @error="videoBindings.onError"
              >
                <track
                  v-if="subtitleTrack?.src"
                  :key="subtitleTrack.src"
                  kind="subtitles"
                  :src="subtitleTrack.src"
                  :srclang="subtitleTrack.srclang || 'und'"
                  :label="subtitleTrack.label || 'Subtitles'"
                  default
                  @load="syncNativeTextTracks"
                />
              </video>
            </slot>
            <div
              v-if="enableInteractions && danmakuSettings && !nativeMpvActive"
              class="pointer-events-none absolute z-10 overflow-hidden select-none"
              :style="videoContentRect ?? { inset: '0' }"
            >
              <DanmakuOverlay
                ref="danmakuRef"
                :items="danmakuItems"
                :current-time-secs="currentTime"
                :is-playing="isPlaying && !loading && !buffering"
                :playback-rate="playbackRate"
                :settings="danmakuSettings"
              />
            </div>
            <div
              v-if="hudVisible && !loading && !buffering && !error && lastPointerType === 'touch'"
              class="pointer-events-none absolute inset-0 z-10 flex items-center justify-center"
            >
              <button
                type="button"
                :aria-label="isPlaying ? t('player.pause') : t('player.play')"
                class="pointer-events-auto flex cursor-pointer items-center justify-center rounded-full bg-black/65 text-white backdrop-blur-md transition-transform duration-150 active:scale-95"
                :class="isPortraitSplit ? 'h-12 w-12' : 'h-14 w-14'"
                @click.stop="emit('toggle-play')"
              >
                <LuPause v-if="isPlaying" :class="isPortraitSplit ? 'h-5 w-5 fill-current' : 'h-6 w-6 fill-current'" aria-hidden="true" />
                <LuPlay v-else :class="isPortraitSplit ? 'ml-0.5 h-5 w-5 fill-current' : 'ml-0.5 h-6 w-6 fill-current'" aria-hidden="true" />
              </button>
            </div>
          </div>
        </template>

        <template #header-controls>
          <slot name="header-actions" />
          <div v-if="headerSelectOptions.length > 0 && !isPortraitSplit" class="w-24 sm:w-40">
            <SimpleSelect
              size="sm"
              :portal-to="shellRootRef ?? undefined"
              :model-value="headerSelectValue"
              :options="headerSelectOptions"
              :aria-label="headerSelectAriaLabel"
              @change="emit('header-select-change', $event)"
            />
          </div>
          <Button
            variant="ghost"
            size="icon-sm"
            :title="t('player.settings')"
            :aria-label="t('player.settings')"
            @click="activeSheet = activeSheet === 'settings' ? null : 'settings'"
          >
            <component :is="LuSettings" class="size-4" aria-hidden="true" />
          </Button>
        </template>

        <template v-if="showFooter && !error" #footer>
          <div :class="isPortraitSplit ? 'space-y-1' : 'space-y-2'">
            <div class="flex items-center" :class="isPortraitSplit ? 'gap-2' : 'gap-3'">
              <span
                class="font-mono font-medium tabular-nums text-foreground"
                :class="isPortraitSplit ? 'w-11 text-right text-[11px]' : 'w-14 text-right text-xs'"
              >
                {{ formatTime(displayedTime) }}
              </span>
              <div class="flex-1">
                <AppSlider
                  :model-value="displayedTime"
                  :min="0"
                  :max="Math.max(1, duration)"
                  :step="0.5"
                  commit-on-release
                  :aria-label="t('player.timeline')"
                  @update:model-value="handleSliderInput"
                  @change="handleSliderCommit"
                />
              </div>
              <span
                class="font-mono font-medium tabular-nums text-muted-foreground"
                :class="isPortraitSplit ? 'w-11 text-[11px]' : 'w-14 text-xs'"
              >
                {{ formatTime(duration) }}
              </span>
            </div>
            <div class="flex flex-wrap items-center justify-between gap-x-2 gap-y-1">
              <div class="flex items-center gap-1 sm:gap-2">
                <Button
                  v-if="hasPrev"
                  variant="ghost"
                  size="icon-sm"
                  :title="t('player.prevEpisode')"
                  :aria-label="t('player.prevEpisode')"
                  @click="emit('prev')"
                >
                  <component :is="LuSkipBack" class="size-4" aria-hidden="true" />
                </Button>
                <Button
                  :variant="isPortraitSplit ? 'ghost' : 'default'"
                  :size="isPortraitSplit ? 'icon-sm' : 'icon'"
                  :title="isPlaying ? t('player.pause') : t('player.play')"
                  :aria-label="isPlaying ? t('player.pause') : t('player.play')"
                  @click="emit('toggle-play')"
                >
                  <LuPause v-if="isPlaying" :class="isPortraitSplit ? 'h-4 w-4 fill-current' : 'h-5 w-5 fill-current'" aria-hidden="true" />
                  <LuPlay v-else :class="isPortraitSplit ? 'ml-0.5 h-4 w-4 fill-current' : 'ml-0.5 h-5 w-5 fill-current'" aria-hidden="true" />
                </Button>
                <Button
                  v-if="hasNext"
                  variant="ghost"
                  size="icon-sm"
                  :title="t('player.nextEpisode')"
                  :aria-label="t('player.nextEpisode')"
                  @click="emit('next')"
                >
                  <component :is="LuSkipForward" class="size-4" aria-hidden="true" />
                </Button>
                <div v-if="!isPortraitSplit" class="flex items-center gap-1.5 md:w-32">
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    :title="muted || volume === 0 ? t('player.unmute') : t('player.mute')"
                    :aria-label="muted || volume === 0 ? t('player.unmute') : t('player.mute')"
                    @click="emit('toggle-mute')"
                  >
                    <component :is="muted || volume === 0 ? LuVolumeX : LuVolume2" class="size-4" aria-hidden="true" />
                  </Button>
                  <div class="hidden min-w-0 flex-1 px-2 md:block">
                    <AppSlider
                      :model-value="muted ? 0 : volume"
                      :min="0"
                      :max="1"
                      :step="0.02"
                      :aria-label="t('player.volume')"
                      @update:model-value="emit('update:volume', $event)"
                    />
                  </div>
                </div>
              </div>
              <div
                v-if="!isPortraitSplit && enableInteractions && danmakuSettings?.enabled && !nativeMpvActive"
                class="hidden min-w-0 flex-1 justify-center px-2 lg:flex"
              >
                <DanmakuComposerBar
                  :sending="danmakuSending"
                  :portal-to="shellRootRef ?? undefined"
                  @send="emit('send-danmaku', $event)"
                  @focus-change="danmakuInputFocused = $event"
                />
              </div>
              <div class="ml-auto flex min-w-0 flex-wrap items-center justify-end gap-1">
                <template v-if="!isPortraitSplit && enableInteractions && danmakuSettings && !nativeMpvActive">
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    :title="danmakuSettings.enabled ? globalT('interactions.danmakuOff') : globalT('interactions.danmakuOn')"
                    :aria-label="danmakuSettings.enabled ? globalT('interactions.danmakuOff') : globalT('interactions.danmakuOn')"
                    :class="danmakuSettings.enabled ? 'text-primary' : 'text-muted-foreground'"
                    @click="toggleDanmakuEnabled"
                  >
                    <component :is="danmakuSettings.enabled ? LuMessageSquareText : LuMessageSquareOff" class="size-4" aria-hidden="true" />
                  </Button>
                  <DanmakuSettingsPopover
                    v-model:open="danmakuSettingsOpen"
                    :model-value="danmakuSettings"
                    :portal-to="shellRootRef ?? undefined"
                    :count="danmakuItems.length"
                    side="top"
                    @update:model-value="emit('update:danmakuSettings', $event)"
                  />
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    :title="globalT('interactions.danmakuMatch')"
                    :aria-label="globalT('interactions.danmakuMatch')"
                    @click="activeSheet = activeSheet === 'danmaku-match' ? null : 'danmaku-match'"
                  >
                    <LuSparkles class="size-4" aria-hidden="true" />
                  </Button>
                </template>
                <Button
                  v-if="!isPortraitSplit && enableInteractions"
                  variant="ghost"
                  size="icon-sm"
                  :title="globalT('interactions.commentsTitle')"
                  :aria-label="globalT('interactions.commentsTitle')"
                  @click="activeSheet = activeSheet === 'comments' ? null : 'comments'"
                >
                  <LuMessageSquare class="size-4" aria-hidden="true" />
                </Button>
                <DropdownMenu v-if="subtitleOptions.length > 0" v-model:open="subtitleMenuOpen">
                  <DropdownMenuTrigger as-child>
                    <Button
                      variant="ghost"
                      size="xs"
                      :title="`${t('player.subtitles')}: ${activeSubtitleLabel}`"
                      :aria-label="`${t('player.subtitles')}: ${activeSubtitleLabel}`"
                      class="h-8 gap-1 rounded-md px-2 text-xs font-medium hover:bg-white/15"
                      :class="isSubtitleActive ? 'text-primary' : 'text-foreground'"
                    >
                      <LuSubtitles class="size-4 shrink-0" aria-hidden="true" />
                      <span class="hidden max-w-20 truncate md:inline">
                        {{ isSubtitleActive ? activeSubtitleLabel : t('player.subtitles') }}
                      </span>
                    </Button>
                  </DropdownMenuTrigger>
                  <DropdownMenuContent
                    align="end"
                    :side="isPortraitSplit ? 'bottom' : 'top'"
                    :to="shellRootRef ?? undefined"
                    class="min-w-[10.5rem]"
                  >
                    <div class="px-2.5 py-1.5 text-[11px] font-medium text-muted-foreground">
                      {{ t('player.subtitles') }}
                    </div>
                    <template v-if="hasSubtitleTracks">
                      <DropdownMenuItem
                        v-for="opt in subtitleOptions"
                        :key="opt.value"
                        :disabled="opt.disabled"
                        :class="subtitleValue === opt.value ? 'bg-accent font-medium' : ''"
                        @select="handleSelectSubtitle(opt.value)"
                      >
                        <span class="flex-1 truncate">{{ opt.label }}</span>
                        <LuCheck
                          v-if="subtitleValue === opt.value"
                          class="ml-2 size-3.5 shrink-0 text-primary"
                          aria-hidden="true"
                        />
                      </DropdownMenuItem>
                    </template>
                    <div v-else class="px-2.5 py-2 text-xs text-muted-foreground">
                      {{ t('player.subtitleNone') }}
                    </div>
                  </DropdownMenuContent>
                </DropdownMenu>
                <DropdownMenu v-if="qualityOptions.length > 0" v-model:open="qualityMenuOpen">
                  <DropdownMenuTrigger as-child>
                    <Button
                      variant="ghost"
                      size="xs"
                      :title="t('player.quality')"
                      :aria-label="`${t('player.quality')}: ${activeQualityLabel}`"
                      class="h-8 gap-1 rounded-md px-2 text-xs font-medium text-foreground hover:bg-white/15"
                    >
                      <span class="max-w-14 truncate sm:max-w-24">{{ activeQualityLabel }}</span>
                      <LuChevronDown class="size-3.5 shrink-0 opacity-75" aria-hidden="true" />
                    </Button>
                  </DropdownMenuTrigger>
                  <DropdownMenuContent
                    align="end"
                    :side="isPortraitSplit ? 'bottom' : 'top'"
                    :to="shellRootRef ?? undefined"
                    class="min-w-[9.5rem]"
                  >
                    <div class="px-2.5 py-1.5 text-[11px] font-medium text-muted-foreground">
                      {{ t('player.quality') }}
                    </div>
                    <DropdownMenuItem
                      v-for="opt in qualityOptions"
                      :key="opt.value"
                      :disabled="opt.disabled"
                      :class="qualityValue === opt.value ? 'bg-accent font-medium' : ''"
                      @select="emit('update:quality', opt.value)"
                    >
                      <span class="flex-1 truncate">{{ opt.label }}</span>
                      <LuCheck
                        v-if="qualityValue === opt.value"
                        class="ml-2 size-3.5 shrink-0 text-primary"
                        aria-hidden="true"
                      />
                    </DropdownMenuItem>
                  </DropdownMenuContent>
                </DropdownMenu>
                <Button
                  v-if="hasEpisodes"
                  variant="ghost"
                  :size="isPortraitSplit || viewportWidth < 840 ? 'icon-sm' : 'default'"
                  :aria-label="t('player.episodes')"
                  @click="activeSheet = activeSheet === 'episodes' ? null : 'episodes'"
                >
                  <component :is="LuListVideo" class="size-4 shrink-0" aria-hidden="true" />
                  <span v-if="!isPortraitSplit" class="hidden md:inline">{{ t('player.episodesBtn') }}</span>
                </Button>
                <Button
                  v-if="pipSupported && !nativeMpvActive && !isPortraitSplit"
                  variant="ghost"
                  size="icon-sm"
                  :title="t('player.pip')"
                  :aria-label="t('player.pip')"
                  @click="togglePip"
                >
                  <component :is="LuPictureInPicture2" class="size-4" aria-hidden="true" />
                </Button>
                <Button
                  variant="ghost"
                  size="icon-sm"
                  :title="isFullscreen ? t('player.exitFullscreen') : t('player.fullscreen')"
                  :aria-label="isFullscreen ? t('player.exitFullscreen') : t('player.fullscreen')"
                  @click="toggleFullscreen"
                >
                  <component :is="isFullscreen ? LuMinimize : LuMaximize" class="size-4" aria-hidden="true" />
                </Button>
              </div>
            </div>
          </div>
        </template>

        <template #overlay>
          <div
            v-if="(loading || buffering) && !error"
            class="pointer-events-none inset-0 z-10 flex items-center justify-center bg-black/35"
            :class="isPortraitSplit ? 'absolute' : 'fixed'"
          >
            <div
              class="flex items-center gap-3 rounded-full bg-muted/92 px-5 py-3 text-xs font-medium text-foreground shadow-md backdrop-blur-md"
            >
              <Spinner /><span>{{ loadingText || t('player.loading') }}</span>
            </div>
          </div>
          <Dialog :open="Boolean(error)" @update:open="(v: boolean) => { if (!v) { handleBack() } }">
            <DialogContent :to="shellRootRef ?? undefined" class="flex flex-col sm:max-w-sm">
              <DialogHeader class="flex-row items-start justify-between gap-3 pr-8">
                <div class="flex min-w-0 flex-col gap-1">
                  <DialogTitle class="flex items-center gap-2">
                    <LuAlertTriangle class="h-6 w-6 text-destructive" aria-hidden="true" />
                    <span>{{ errorTitle || t('player.loadErrorTitle') }}</span>
                  </DialogTitle>
                </div>
              </DialogHeader>
              <p role="alert" class="text-sm text-muted-foreground">
                {{ error }}
              </p>
              <DialogFooter>
                <Button variant="outline" @click="handleBack">
                  <component :is="LuArrowLeft" class="size-4 shrink-0" aria-hidden="true" />
                  {{ backLabel || t('player.back') }}
                </Button>
                <Button v-if="showRetry" @click="emit('retry')">
                  <component :is="LuRefreshCw" class="size-4 shrink-0" aria-hidden="true" />
                  {{ t('player.retry') }}
                </Button>
              </DialogFooter>
            </DialogContent>
          </Dialog>
        </template>

        <template #sheet="{ activeSheet: sheetKey }">
          <div v-if="sheetKey === 'comments' && !isPortraitSplit" class="space-y-3">
            <DanmakuComposerBar
              v-if="enableInteractions && danmakuSettings?.enabled && !nativeMpvActive"
              compact
              :sending="danmakuSending"
              :portal-to="shellRootRef ?? undefined"
              class="lg:hidden"
              @send="emit('send-danmaku', $event)"
              @focus-change="danmakuInputFocused = $event"
            />
            <slot name="comments-sheet" />
          </div>
          <slot v-else-if="sheetKey === 'danmaku-match'" name="danmaku-match-sheet" />
          <VideoPlayerSheetContent
            v-else
            :sheet-key="sheetKey"
            :teleport-to="shellRootRef"
            :playback-rate="playbackRate"
            :quality-value="qualityValue"
            :quality-options="qualityOptions"
            :line-value="lineValue"
            :line-options="lineOptions"
            :audio-value="audioValue"
            :audio-options="audioOptions"
            :subtitle-value="subtitleValue"
            :subtitle-options="subtitleOptions"
            :download-url="downloadUrl"
            :episodes="episodes"
            :episode-group-value="episodeGroupValue"
            :episode-group-options="episodeGroupOptions"
            @select-speed="handleSpeedSelect"
            @update:quality="emit('update:quality', $event)"
            @update:line="emit('update:line', $event)"
            @update:audio="emit('update:audio', $event)"
            @update:subtitle="emit('update:subtitle', $event)"
            @select-episode="handlePickEpisode"
          />
        </template>
      </ImmersiveMediaTemplate>
    </div>

    <!-- Portrait split lower panel (Overview / Comments / Inline Danmaku Bar, matching Bilibili mobile layout) -->
    <section
      v-if="isPortraitSplit"
      class="flex min-h-0 flex-1 flex-col bg-background text-foreground"
    >
      <div class="flex min-h-11 shrink-0 flex-wrap items-center justify-between gap-x-2 gap-y-1 border-b border-border/70 px-3">
        <div class="flex h-11 items-center gap-3">
          <button
            type="button"
            class="relative flex h-full cursor-pointer items-center text-sm transition-colors"
            :class="portraitTab === 'intro' ? 'font-semibold text-foreground' : 'text-muted-foreground'"
            @click="portraitTab = 'intro'"
          >
            <span>{{ t('player.tabIntro') }}</span>
            <span
              v-if="portraitTab === 'intro'"
              class="absolute inset-x-0 bottom-0 h-0.5 rounded-full bg-primary"
            />
          </button>
          <button
            v-if="enableInteractions"
            type="button"
            class="relative flex h-full cursor-pointer items-center gap-1 text-sm transition-colors"
            :class="portraitTab === 'comments' ? 'font-semibold text-foreground' : 'text-muted-foreground'"
            @click="portraitTab = 'comments'"
          >
            <span>{{ t('player.tabComments') }}</span>
            <span
              v-if="typeof commentsCount === 'number' && commentsCount > 0"
              class="text-xs font-medium tabular-nums text-muted-foreground"
            >
              {{ commentsCount }}
            </span>
            <span
              v-if="portraitTab === 'comments'"
              class="absolute inset-x-0 bottom-0 h-0.5 rounded-full bg-primary"
            />
          </button>
        </div>

        <div
          v-if="enableInteractions && danmakuSettings && !nativeMpvActive"
          class="ml-auto flex max-w-full items-center gap-1 py-1"
        >
          <div class="flex items-center overflow-hidden rounded-full border border-border/80 bg-muted/60">
            <button
              type="button"
              class="cursor-pointer px-2.5 py-1 text-xs font-medium text-muted-foreground transition-colors hover:text-foreground"
              @click="handleTogglePortraitComposer"
            >
              {{ t('player.sendDanmaku') }}
            </button>
            <span class="h-3.5 w-px bg-border/80" />
            <button
              type="button"
              class="flex cursor-pointer items-center gap-0.5 px-2 py-1 text-xs font-semibold transition-colors"
              :class="danmakuSettings.enabled ? 'text-primary' : 'text-muted-foreground/70'"
              :title="danmakuSettings.enabled ? globalT('interactions.danmakuOff') : globalT('interactions.danmakuOn')"
              :aria-label="danmakuSettings.enabled ? globalT('interactions.danmakuOff') : globalT('interactions.danmakuOn')"
              @click="toggleDanmakuEnabled"
            >
              <component :is="danmakuSettings.enabled ? LuMessageSquareText : LuMessageSquareOff" class="size-3.5" aria-hidden="true" />
              <span>{{ t('player.danmakuShort') }}</span>
            </button>
          </div>
          <DanmakuSettingsPopover
            v-model:open="danmakuSettingsOpen"
            :model-value="danmakuSettings"
            :portal-to="shellRootRef ?? undefined"
            :count="danmakuItems.length"
            side="bottom"
            @update:model-value="emit('update:danmakuSettings', $event)"
          />
          <Button
            variant="ghost"
            size="icon-xs"
            class="size-7"
            :title="globalT('interactions.danmakuMatch')"
            :aria-label="globalT('interactions.danmakuMatch')"
            @click="activeSheet = activeSheet === 'danmaku-match' ? null : 'danmaku-match'"
          >
            <LuSparkles class="size-3.5" aria-hidden="true" />
          </Button>
        </div>
      </div>

      <div
        v-if="portraitComposerOpen && enableInteractions && danmakuSettings?.enabled && !nativeMpvActive"
        class="shrink-0 border-b border-border/60 bg-muted/30 px-3 py-2"
      >
        <DanmakuComposerBar
          :sending="danmakuSending"
          :portal-to="shellRootRef ?? undefined"
          @send="emit('send-danmaku', $event)"
          @focus-change="danmakuInputFocused = $event"
        />
      </div>

      <div class="min-h-0 flex-1 overflow-y-auto wrap-anywhere px-3.5 pt-3 pb-[calc(0.75rem+max(var(--safe-area-bottom),var(--keyboard-inset,0px)))]">
        <div v-if="portraitTab === 'comments' && enableInteractions">
          <slot name="comments-sheet" />
        </div>
        <div v-else class="space-y-4">
          <div class="space-y-1.5">
            <h1 class="text-base font-semibold leading-snug text-foreground">
              {{ title }}
            </h1>
            <p v-if="subtitle" class="text-xs text-muted-foreground">
              {{ subtitle }}
            </p>
            <p v-if="description" class="pt-1 text-sm leading-relaxed whitespace-pre-line text-muted-foreground">
              {{ description }}
            </p>
          </div>

          <div v-if="hasEpisodes" class="space-y-2.5 border-t border-border/60 pt-3">
            <div class="flex items-center justify-between gap-2">
              <span class="text-xs font-semibold text-foreground">
                {{ t('player.episodes') }}
                <span class="ml-1 font-normal text-muted-foreground">({{ episodes.length }})</span>
              </span>
              <div v-if="episodeGroupOptions.length > 1" class="w-32">
                <SimpleSelect
                  size="sm"
                  :portal-to="shellRootRef ?? undefined"
                  :model-value="episodeGroupValue"
                  :options="episodeGroupOptions"
                  :aria-label="t('player.lineLabel')"
                  @change="emit('update:line', $event)"
                />
              </div>
            </div>
            <div class="grid grid-cols-3 gap-2">
              <button
                v-for="ep in episodes"
                :key="ep.id"
                type="button"
                :disabled="ep.disabled"
                class="truncate rounded-md border px-2.5 py-2 text-left text-xs font-medium transition-colors"
                :class="
                  ep.active
                    ? 'border-primary bg-primary/10 text-primary'
                    : 'border-border/70 bg-muted/40 text-foreground hover:bg-accent disabled:opacity-45'
                "
                @click="handlePickEpisode(ep.id)"
              >
                {{ ep.label }}
              </button>
            </div>
          </div>
        </div>
      </div>
    </section>
  </div>
</template>
