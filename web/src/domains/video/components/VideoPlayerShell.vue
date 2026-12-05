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
  }>(),
  {
    subtitle: '',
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
const seekGate = useHeldTurnGate(110)

const shellRootRef = ref<HTMLElement | null>(null)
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
const isFullscreen = ref(false)
const lastPointerType = ref<string>('mouse')
const scrubbingTime = ref<number | null>(null)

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

function handleFullscreenChange(): void {
  isFullscreen.value = Boolean(document.fullscreenElement)
}

async function toggleFullscreen(): Promise<void> {
  const root = shellRootRef.value
  if (!root) return
  try {
    if (document.fullscreenElement) {
      await document.exitFullscreen()
    } else {
      await root.requestFullscreen()
    }
  } catch {
    // ignore fullscreen permission errors
  }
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
  if (document.fullscreenElement) {
    void document.exitFullscreen().catch(() => {})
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
  if (typeof document !== 'undefined' && document.querySelector('[role="listbox"], [aria-modal="true"]')) {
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
  document.addEventListener('fullscreenchange', handleFullscreenChange)
  handleFullscreenChange()
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKeydown)
  document.removeEventListener('fullscreenchange', handleFullscreenChange)
})

defineExpose({
  showHud,
  showOsd,
  toggleFullscreen,
  togglePip,
  injectDanmaku,
})
</script>

<template><div
    ref="shellRootRef"
    class="md-scheme-dark h-dvh w-screen overflow-hidden"
    :class="nativeMpvActive ? 'bg-transparent' : 'bg-black'"
  >
    <ImmersiveMediaTemplate
      ref="immersiveRef"
      :title="title"
      :subtitle="subtitle"
      dark-scheme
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
          </slot><DanmakuOverlay
            v-if="enableInteractions && danmakuSettings && !nativeMpvActive"
            ref="danmakuRef"
            :items="danmakuItems"
            :current-time-secs="currentTime"
            :is-playing="isPlaying && !loading && !buffering"
            :playback-rate="playbackRate"
            :settings="danmakuSettings"
          /><div
            v-if="hudVisible && !loading && !buffering && !error && lastPointerType === 'touch'"
            class="pointer-events-none absolute inset-0 flex items-center justify-center"
          >
            <button
              type="button"
              :aria-label="isPlaying ? t('player.pause') : t('player.play')"
              class="pointer-events-auto flex h-14 w-14 cursor-pointer items-center justify-center rounded-full bg-black/65 text-white backdrop-blur-md transition-transform duration-150 active:scale-95"
              @click.stop="emit('toggle-play')"
            >
              <LuPause v-if="isPlaying" class="h-6 w-6 fill-current" aria-hidden="true" /><LuPlay v-else class="ml-0.5 h-6 w-6 fill-current" aria-hidden="true" />
            </button>
          </div>
        </div>
      </template><template #header-controls>
        <slot name="header-actions" /><div v-if="headerSelectOptions.length > 0" class="w-24 sm:w-40">
          <SimpleSelect size="sm" :portal-to="shellRootRef ?? undefined" :model-value="headerSelectValue" :options="headerSelectOptions" :aria-label="headerSelectAriaLabel" @change="emit('header-select-change', $event)" />
        </div><Button variant="ghost" size="icon-sm" :title="t('player.settings')" :aria-label="t('player.settings')" @click="activeSheet = activeSheet === 'settings' ? null : 'settings'"><component :is="LuSettings" class="size-4" aria-hidden="true" /></Button>
      </template><template v-if="showFooter && !error" #footer>
        <div class="space-y-2">
          <div class="flex items-center gap-3">
            <span class="text-xs font-medium w-14 text-right font-mono tabular-nums text-foreground">
              {{ formatTime(displayedTime) }}
            </span><div class="flex-1">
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
            </div><span class="text-xs font-medium w-14 font-mono tabular-nums text-muted-foreground">
              {{ formatTime(duration) }}
            </span>
          </div><div class="flex items-center justify-between gap-3">
            <div class="flex items-center gap-1.5 sm:gap-2">
              <Button variant="ghost" size="icon-sm" :title="t('player.prevEpisode')" v-if="hasPrev" :aria-label="t('player.prevEpisode')" @click="emit('prev')"><component :is="LuSkipBack" class="size-4" aria-hidden="true" /></Button><Button variant="default" size="icon" :title="isPlaying ? t('player.pause') : t('player.play')" :aria-label="isPlaying ? t('player.pause') : t('player.play')" @click="emit('toggle-play')"><LuPause v-if="isPlaying" class="h-5 w-5 fill-current" aria-hidden="true" /><LuPlay v-else class="ml-0.5 h-5 w-5 fill-current" aria-hidden="true" /></Button><Button variant="ghost" size="icon-sm" :title="t('player.nextEpisode')" v-if="hasNext" :aria-label="t('player.nextEpisode')" @click="emit('next')"><component :is="LuSkipForward" class="size-4" aria-hidden="true" /></Button><div class="flex items-center gap-1.5 sm:w-32">
                <Button variant="ghost" size="icon-sm" :title="muted || volume === 0 ? t('player.unmute') : t('player.mute')" :aria-label="muted || volume === 0 ? t('player.unmute') : t('player.mute')" @click="emit('toggle-mute')"><component :is="muted || volume === 0 ? LuVolumeX : LuVolume2" class="size-4" aria-hidden="true" /></Button><div class="hidden w-24 sm:block">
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
            </div><div
              v-if="enableInteractions && danmakuSettings?.enabled && !nativeMpvActive"
              class="hidden min-w-0 flex-1 justify-center px-2 lg:flex"
            >
              <DanmakuComposerBar
                :sending="danmakuSending"
                :portal-to="shellRootRef ?? undefined"
                @send="emit('send-danmaku', $event)"
                @focus-change="danmakuInputFocused = $event"
              />
            </div><div class="flex items-center gap-1">
              <template v-if="enableInteractions && danmakuSettings && !nativeMpvActive">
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
                v-if="enableInteractions"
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
                    <span class="hidden max-w-20 truncate sm:inline">
                      {{ isSubtitleActive ? activeSubtitleLabel : t('player.subtitles') }}
                    </span>
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent
                  align="end"
                  side="top"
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
                  <div
                    v-else
                    class="px-2.5 py-2 text-xs text-muted-foreground"
                  >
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
                    <span class="max-w-24 truncate">{{ activeQualityLabel }}</span>
                    <LuChevronDown class="size-3.5 shrink-0 opacity-75" aria-hidden="true" />
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent
                  align="end"
                  side="top"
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
              <Button variant="ghost" v-if="hasEpisodes" :aria-label="t('player.episodes')" @click="activeSheet = activeSheet === 'episodes' ? null : 'episodes'"><component :is="LuListVideo" class="size-4 shrink-0" aria-hidden="true" /><span class="hidden sm:inline">{{ t('player.episodesBtn') }}</span></Button><Button variant="ghost" size="icon-sm" :title="t('player.pip')" v-if="pipSupported && !nativeMpvActive" :aria-label="t('player.pip')" @click="togglePip"><component :is="LuPictureInPicture2" class="size-4" aria-hidden="true" /></Button><Button variant="ghost" size="icon-sm" :title="isFullscreen ? t('player.exitFullscreen') : t('player.fullscreen')" :aria-label="isFullscreen ? t('player.exitFullscreen') : t('player.fullscreen')" @click="toggleFullscreen"><component :is="isFullscreen ? LuMinimize : LuMaximize" class="size-4" aria-hidden="true" /></Button>
            </div>
          </div>
        </div>
      </template><template #overlay>
        <div
          v-if="(loading || buffering) && !error"
          class="pointer-events-none fixed inset-0 z-10 flex items-center justify-center bg-black/35"
        >
          <div
            class="flex items-center gap-3 rounded-full bg-muted/92 px-5 py-3 text-xs font-medium text-foreground shadow-md backdrop-blur-md"
          >
            <Spinner  /><span>{{ loadingText || t('player.loading') }}</span>
          </div>
        </div><Dialog :open="Boolean(error)" @update:open="(v: boolean) => { if (!v) { handleBack() } }"><DialogContent class="flex flex-col sm:max-w-sm"><DialogHeader class="flex-row items-start justify-between gap-3 pr-8"><div class="flex min-w-0 flex-col gap-1"><DialogTitle class="flex items-center gap-2"><LuAlertTriangle class="h-6 w-6 text-destructive" aria-hidden="true" /><span>{{ errorTitle || t('player.loadErrorTitle') }}</span></DialogTitle></div></DialogHeader><p role="alert" class="text-sm text-muted-foreground">
            {{ error }}
          </p><DialogFooter><Button variant="outline" @click="handleBack"><component :is="LuArrowLeft" class="size-4 shrink-0" aria-hidden="true" />{{ backLabel || t('player.back') }}</Button><Button v-if="showRetry" @click="emit('retry')"><component :is="LuRefreshCw" class="size-4 shrink-0" aria-hidden="true" />{{ t('player.retry') }}</Button></DialogFooter></DialogContent></Dialog>
      </template><template #sheet="{ activeSheet: sheetKey }">
        <div v-if="sheetKey === 'comments'" class="space-y-3">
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
  </div></template>
