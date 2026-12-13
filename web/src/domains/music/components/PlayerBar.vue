<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import {
  LuCheck,
  LuChevronUp,
  LuDisc3,
  LuHeart,
  LuLibrary,
  LuListMusic,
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
  AppSlider,
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
} from '@/components/ui'
import MediaCoverImage from '@/components/ui/MediaCoverImage.vue'
import { useDialogStore } from '@/stores/dialog'
import { useSnackbarStore } from '@/stores/snackbar'
import { formatTime } from '@/utils/format'
import { buildCoverUrl } from '../api'
import { usePlayerTransportControls } from '../composables/usePlayerTransportControls'
import { useMusicI18n as useI18n } from '../i18n'
import { useMusicStore } from '../store'
import MusicQualityPickerButton from './MusicQualityPickerButton.vue'
import PlayerOptionsMenuContent from './PlayerOptionsMenuContent.vue'

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const dialogStore = useDialogStore()
const musicStore = useMusicStore()
const snackbarStore = useSnackbarStore()
const togglingStar = ref(false)

async function handleToggleCurrentStar(): Promise<void> {
  const tr = playerStore.currentLocalTrack
  if (!tr || togglingStar.value) return
  togglingStar.value = true
  try {
    const starred = await musicStore.toggleTrackStar(tr)
    snackbarStore.show(starred ? t('playlist.likedToast') : t('playlist.unlikedToast'))
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    togglingStar.value = false
  }
}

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

const audioHostRef = ref<HTMLDivElement | null>(null)
const compactProgress = ref<HTMLElement | null>(null)

// Keep touch gestures in sync with the compact layout when the sidebar is open.
function isCompactBar(): boolean {
  return Boolean(compactProgress.value?.offsetHeight)
}

let barTouchStartX = 0
let barTouchStartY = 0
let barTouchActive = false

function onMobileBarTouchStart(ev: TouchEvent): void {
  if (!isCompactBar() || ev.touches.length !== 1) {
    barTouchActive = false
    return
  }
  const target = ev.target as HTMLElement | null
  if (target?.closest('[role="slider"], [data-bar-swipe-ignore]')) return
  const touch = ev.touches[0]
  if (!touch) return
  barTouchStartX = touch.clientX
  barTouchStartY = touch.clientY
  barTouchActive = true
}

function onMobileBarTouchCancel(): void {
  barTouchActive = false
}

function onMobileBarTouchEnd(ev: TouchEvent): void {
  if (!barTouchActive || !playerStore.currentTrack) return
  barTouchActive = false
  const touch = ev.changedTouches[0]
  if (!touch) return
  const dx = touch.clientX - barTouchStartX
  const dy = touch.clientY - barTouchStartY
  if (dy <= -36 && Math.abs(dy) > Math.abs(dx) * 1.2) {
    playerStore.lyricsOpen = true
    return
  }
  if (Math.abs(dx) >= 48 && Math.abs(dx) > Math.abs(dy) * 1.4) {
    if (dx < 0) {
      playerStore.playNext()
    } else {
      playerStore.playPrev()
    }
  }
}

function onMobileTrackInfoTap(ev: MouseEvent): void {
  if (!isCompactBar() || !playerStore.currentTrack) return
  const target = ev.target as HTMLElement | null
  if (target?.closest('button, a')) return
  playerStore.lyricsOpen = true
}

const EXCLUDED_SHORTCUT_ROUTES = new Set([
  'book-reader',
  'book-online-reader',
  'book-play',
  'comic-reader',
  'comic-online-reader',
  'comic-play',
  'video-player',
  'video-online-player',
  'video-play',
  'login',
  'setup',
])

const SEEK_STEP_SECS = 5

const currentCoverSrc = computed(() => {
  const tr = playerStore.currentTrack
  if (!tr) return null
  if (tr.kind === 'local') {
    return tr.cover_key && tr.cover_id ? buildCoverUrl(tr.cover_id, 160) : null
  }
  return tr.cover_url
})

const progressPercent = computed(() => {
  const dur = playerStore.durationSecs
  if (dur <= 0) return 0
  return Math.max(0, Math.min(100, (displayTimeSecs.value / dur) * 100))
})

function isExcludedPlaybackRoute(): boolean {
  if (route.matched.some((record) => Boolean(record.meta.fullscreen))) return true
  const routeName = typeof route.name === 'string' ? route.name : ''
  if (EXCLUDED_SHORTCUT_ROUTES.has(routeName)) return true
  const p = route.path
  return (
    p.startsWith('/book/play') ||
    p.startsWith('/book/read') ||
    p.startsWith('/book/online/read') ||
    p.startsWith('/comic/play') ||
    p.startsWith('/comic/read') ||
    p.startsWith('/comic/online/read') ||
    p.startsWith('/video/play') ||
    p.startsWith('/video/watch') ||
    p.startsWith('/video/online/watch')
  )
}

function isEditableElement(el: HTMLElement | null): boolean {
  if (!el) return false
  const tag = el.tagName
  if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return true
  if (el.isContentEditable) return true
  return Boolean(el.closest('[contenteditable="true"]'))
}

function handlePlaybackKeydown(ev: KeyboardEvent): void {
  if (!playerStore.currentTrack) return
  if (ev.ctrlKey || ev.metaKey || ev.altKey || ev.isComposing) return
  if (dialogStore.active !== null) return
  // Modal layers block playback shortcuts, except player-owned overlays (e.g. full-screen lyrics)
  // that opt in via `data-player-shortcuts`.
  if (
    typeof document !== 'undefined' &&
    document.querySelector('[data-mobile-page], [aria-modal="true"]:not([data-player-shortcuts])')
  ) {
    return
  }
  if (isExcludedPlaybackRoute()) return

  const isSpace = ev.code === 'Space' || ev.key === ' '
  const isArrowLeft = ev.key === 'ArrowLeft'
  const isArrowRight = ev.key === 'ArrowRight'
  if (!isSpace && !isArrowLeft && !isArrowRight) return

  const target =
    (ev.target instanceof HTMLElement ? ev.target : null) ??
    (document.activeElement instanceof HTMLElement ? document.activeElement : null)
  if (isEditableElement(target)) return

  const role = target?.getAttribute('role') ?? ''
  if (isSpace) {
    const tag = target?.tagName
    if (
      tag === 'BUTTON' ||
      tag === 'A' ||
      tag === 'SUMMARY' ||
      role === 'button' ||
      role === 'switch' ||
      role === 'checkbox' ||
      role === 'radio' ||
      role === 'menuitem' ||
      role === 'option' ||
      role === 'slider'
    ) {
      return
    }
    ev.preventDefault()
    void playerStore.togglePlay()
    return
  }

  if (
    role === 'slider' ||
    role === 'spinbutton' ||
    role === 'listbox' ||
    role === 'menu' ||
    role === 'radiogroup' ||
    role === 'tablist' ||
    Boolean(target?.closest('[role="radiogroup"], [role="tablist"], [role="listbox"]'))
  ) {
    return
  }

  ev.preventDefault()
  const delta = isArrowLeft ? -SEEK_STEP_SECS : SEEK_STEP_SECS
  const maxDur = playerStore.durationSecs
  const next = Math.max(
    0,
    maxDur > 0
      ? Math.min(maxDur, playerStore.currentTimeSecs + delta)
      : playerStore.currentTimeSecs + delta,
  )
  playerStore.seekTo(next)
}

onMounted(() => {
  playerStore.attachAudioElement(audioHostRef.value)
  window.addEventListener('keydown', handlePlaybackKeydown)
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', handlePlaybackKeydown)
  playerStore.detachAudioElement(audioHostRef.value)
})
</script>

<template>
  <footer
    class="@container/player relative z-20 flex w-full shrink-0 flex-col overflow-hidden rounded-lg border border-border bg-card text-card-foreground shadow-sm sm:safe-px sm:rounded-none sm:border-0 sm:border-t sm:border-border sm:shadow-none"
  >
    <div ref="audioHostRef" class="hidden" aria-hidden="true" />
    <div
      ref="compactProgress"
      class="h-0.5 w-full overflow-hidden bg-muted @min-[600px]/player:hidden"
      aria-hidden="true"
    >
      <div
        class="h-full bg-primary transition-[width] duration-150"
        :style="{ width: `${progressPercent}%` }"
      />
    </div><!-- Playback Error Alert (Retry MUST remain the first <button> inside [role="alert"]) --><div
      v-if="playerStore.playbackError"
      role="alert"
      class="text-xs flex items-center justify-between gap-2 bg-destructive/15 px-3 py-1.5 text-destructive @min-[600px]/player:px-6"
    >
      <span class="min-w-0 flex-1 truncate" :title="playerStore.playbackError">
        {{ playerStore.playbackError }}
      </span><div class="flex shrink-0 items-center gap-1">
        <Button variant="secondary" @click="playerStore.retryCurrentPlayback()">{{ t('player.retryPlayback') }}</Button><Button variant="ghost" size="icon-sm" :aria-label="t('player.dismissError')" :title="t('player.dismissError')" @click="playerStore.dismissPlaybackError()"><component :is="LuX" class="size-4" aria-hidden="true" /></Button>
      </div>
    </div><!-- Player controls --><div
      class="flex h-13 shrink-0 items-center justify-between gap-2 px-2.5 @min-[600px]/player:h-20 @min-[600px]/player:gap-4 @min-[600px]/player:px-6"
      @touchstart.passive="onMobileBarTouchStart"
      @touchend.passive="onMobileBarTouchEnd"
      @touchcancel.passive="onMobileBarTouchCancel"
    >
      <!-- Left: Square Artwork + Title/Artist -->
      <div
        v-if="playerStore.currentTrack"
        class="flex min-w-0 flex-1 cursor-pointer items-center gap-2.5 @min-[600px]/player:cursor-default @min-[600px]/player:gap-3 @min-[600px]/player:max-w-[30%]"
        @click="onMobileTrackInfoTap"
      >
        <button
          type="button"
          class="md-touch-target group relative size-9 shrink-0 cursor-pointer overflow-hidden rounded-md border border-border/60 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-secondary @min-[600px]/player:size-12"
          :title="t('player.openLyrics')"
          :aria-label="t('player.openLyrics')"
          @click="playerStore.lyricsOpen = !playerStore.lyricsOpen"
        >
          <MediaCoverImage
            :src="currentCoverSrc"
            :alt="playerStore.currentTrack.title"
            rounded="rounded-md"
            :fallback-icon="LuDisc3"
            class="h-full w-full"
          /><span
            class="absolute inset-0 z-[2] flex items-center justify-center bg-black/45 text-white opacity-0 transition-opacity duration-150 group-focus-visible:opacity-100 group-hover:opacity-100"
          >
            <LuChevronUp
              class="h-5 w-5 transition-transform duration-200"
              :class="playerStore.lyricsOpen ? 'rotate-180' : ''"
              aria-hidden="true"
            />
          </span>
        </button>

        <!-- Mobile single-line "Title - Artist" summary (matches sleek mini-bar) -->
        <button
          type="button"
          class="min-w-0 flex-1 cursor-pointer truncate text-left text-sm @min-[600px]/player:hidden"
          @click="playerStore.lyricsOpen = true"
        >
          <span class="font-medium text-foreground">{{ playerStore.currentTrack.title }}</span>
          <span
            v-if="playerStore.currentTrack.artist_name"
            class="text-xs text-muted-foreground"
          >
            {{ ' - ' + playerStore.currentTrack.artist_name }}
          </span>
        </button>

        <!-- Desktop 2-line Title & Artist -->
        <div class="hidden min-w-0 flex-1 @min-[600px]/player:block">
          <button
            type="button"
            class="text-sm font-medium block max-w-full cursor-pointer truncate text-left text-foreground transition-colors hover:text-primary"
            @click="playerStore.lyricsOpen = true"
          >
            {{ playerStore.currentTrack.title }}
          </button><button
            v-if="playerStore.currentLocalTrack"
            type="button"
            class="text-xs block max-w-full cursor-pointer truncate text-left text-muted-foreground transition-colors hover:text-primary hover:underline"
            @click="router.push(`/music/library?artist=${playerStore.currentLocalTrack.artist_id}`)"
          >
            {{ playerStore.currentLocalTrack.artist_name }}
          </button><span
            v-else
            class="text-xs block max-w-full truncate text-left text-muted-foreground"
          >
            {{ playerStore.currentTrack.artist_name }}
          </span>
        </div>

        <div v-if="playerStore.currentLocalTrack" class="hidden @min-[600px]/player:flex">
          <Button
            variant="ghost"
            size="icon-sm"
            :disabled="togglingStar"
            :title="
              playerStore.currentLocalTrack.starred_at
                ? t('common.unfavorite')
                : t('common.favorite')
            "
            :aria-label="
              playerStore.currentLocalTrack.starred_at
                ? t('common.unfavorite')
                : t('common.favorite')
            "
            :class="
              playerStore.currentLocalTrack.starred_at
                ? 'text-rose-500 hover:text-rose-600'
                : 'text-muted-foreground hover:text-rose-500'
            "
            @click="handleToggleCurrentStar"
          >
            <LuHeart
              class="h-4 w-4"
              :class="playerStore.currentLocalTrack.starred_at ? 'fill-current' : ''"
              aria-hidden="true"
            />
          </Button>
        </div>

        <div v-else-if="playerStore.isCurrentOnline" class="hidden @min-[600px]/player:flex">
          <Button variant="ghost" size="icon-sm" :title="
              playerStore.isCurrentOnlineTracked
                ? t('online.trackedInLibrary')
                : t('online.trackToLibrary')
            " :loading="playerStore.trackingCurrentOnline" :aria-label="
              playerStore.isCurrentOnlineTracked
                ? t('online.trackedInLibrary')
                : t('online.trackToLibrary')
            " @click="playerStore.trackCurrentOnlineToLibrary()" :class="(playerStore.isCurrentOnlineTracked) ? 'bg-accent text-accent-foreground' : ''"><LuCheck v-if="playerStore.isCurrentOnlineTracked" class="h-4 w-4 text-primary" /><LuLibrary v-else class="h-4 w-4 text-muted-foreground" /></Button>
        </div>
      </div>

      <!-- Center: Transport Controls + Desktop Seek Bar -->
      <div
        data-bar-swipe-ignore
        class="flex shrink-0 flex-col items-center justify-center gap-0.5 @min-[600px]/player:max-w-xl @min-[600px]/player:flex-1"
      >
        <div class="flex items-center gap-1.5 @min-[600px]/player:gap-2">
          <!-- Mobile Compact Quality Switcher -->
          <div class="inline-flex @min-[600px]/player:hidden">
            <MusicQualityPickerButton
              :quality-options="qualityOptions"
              :online-quality-options="onlineQualityOptions"
              :has-quality-menu-items="hasQualityMenuItems"
              :active-quality-label="activeQualityLabel"
              side="top"
              compact
            />
          </div>

          <div class="hidden items-center gap-1 @min-[600px]/player:flex @min-[600px]/player:gap-2">
            <Button :variant="((v) => v === 'filled' ? 'default' : v === 'tonal' ? 'secondary' : v === 'outlined' ? 'outline' : 'ghost')(playerStore.playMode !== 'sequence' ? 'tonal' : 'standard')" size="icon-sm" :aria-label="playModeTitle" :title="playModeTitle" @click="playerStore.cyclePlayMode()" :class="(playerStore.playMode !== 'sequence') ? 'bg-accent text-accent-foreground' : ''"><LuRepeat1 v-if="playerStore.playMode === 'loop_one'" class="h-4 w-4" /><LuShuffle v-else-if="playerStore.playMode === 'shuffle'" class="h-4 w-4" /><LuRepeat v-else class="h-4 w-4" /></Button><Button variant="ghost" size="icon-sm" :disabled="!playerStore.currentTrack" :aria-label="t('player.prev')" :title="t('player.prev')" @click="playerStore.playPrev()"><LuSkipBack class="h-4 w-4 fill-current text-foreground" /></Button>
          </div>

          <!-- Play/Pause: crisp square-rounded outline on mobile, filled primary on desktop -->
          <Button
            variant="outline"
            size="icon-sm"
            class="rounded-md @min-[600px]/player:size-9 @min-[600px]/player:border-transparent @min-[600px]/player:bg-primary @min-[600px]/player:text-primary-foreground @min-[600px]/player:hover:bg-primary/90 @min-[600px]/player:hover:text-primary-foreground"
            :loading="playerStore.onlineResolving"
            :disabled="!playerStore.currentTrack"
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
            <LuPause v-if="playerStore.isPlaying" class="h-4 w-4 fill-current" aria-hidden="true" />
            <LuPlay v-else class="ml-0.5 h-4 w-4 fill-current" aria-hidden="true" />
          </Button>

          <Button
            variant="ghost"
            size="icon-sm"
            class="hidden @min-[600px]/player:inline-flex"
            :disabled="!playerStore.currentTrack"
            :aria-label="t('player.next')"
            :title="t('player.next')"
            @click="playerStore.playNext()"
          >
            <LuSkipForward class="h-4 w-4 fill-current text-foreground" />
          </Button>
        </div>

        <div class="hidden w-full items-center gap-2.5 @min-[600px]/player:flex">
          <span
            class="text-[11px] font-medium w-11 text-right font-mono tabular-nums"
            :class="scrubPreviewSecs !== null ? 'text-primary' : 'text-muted-foreground'"
          >
            {{ formatTime(displayTimeSecs) }}
          </span><div class="min-w-0 flex-1">
            <AppSlider
              :model-value="playerStore.currentTimeSecs"
              :min="0"
              :max="Math.max(1, playerStore.durationSecs)"
              :step="0.2"
              :buffered="playerStore.bufferedPercent"
              :disabled="!playerStore.currentTrack"
              commit-on-release
              :always-show-thumb="false"
              :aria-label="t('player.playbackProgress')"
              :aria-value-text="`${formatTime(displayTimeSecs)} / ${formatTime(playerStore.durationSecs)}`"
              @preview="scrubPreviewSecs = $event"
              @commit="playerStore.seekTo($event)"
            />
          </div><span class="text-[11px] font-medium w-11 font-mono tabular-nums text-muted-foreground">
            {{ formatTime(playerStore.durationSecs) }}
          </span>
        </div>
      </div>

      <!-- Queue and expanded playback controls -->
      <div class="flex shrink-0 items-center justify-end gap-1 @min-[600px]/player:min-w-max @min-[600px]/player:flex-1 @min-[600px]/player:gap-1.5">
        <div class="hidden @min-[600px]/player:inline-flex">
          <MusicQualityPickerButton
            :quality-options="qualityOptions"
            :online-quality-options="onlineQualityOptions"
            :has-quality-menu-items="hasQualityMenuItems"
            :active-quality-label="activeQualityLabel"
            side="top"
          />
        </div>
        <div class="hidden @min-[600px]/player:inline-flex">
          <Button
            :variant="playerStore.lyricsOpen ? 'secondary' : 'ghost'"
            size="icon-sm"
            :title="t('player.openLyrics')"
            :aria-label="t('player.openLyrics')"
            :aria-pressed="playerStore.lyricsOpen"
            :class="playerStore.lyricsOpen ? 'bg-accent text-accent-foreground' : ''"
            @click="playerStore.lyricsOpen = !playerStore.lyricsOpen"
          >
            <component :is="LuMic2" class="size-4" aria-hidden="true" />
          </Button>
        </div>
        <div class="relative inline-flex">
          <Button
            :variant="playerStore.queueOpen ? 'secondary' : 'ghost'"
            size="icon-sm"
            :title="t('player.queueTitle')"
            :aria-label="t('player.queueTitle')"
            :aria-pressed="playerStore.queueOpen"
            :class="playerStore.queueOpen ? 'bg-accent text-accent-foreground' : ''"
            @click="playerStore.queueOpen = !playerStore.queueOpen"
          >
            <component :is="LuListMusic" class="size-4" aria-hidden="true" />
          </Button>
          <span
            v-if="playerStore.queue.length > 0"
            class="pointer-events-none absolute -top-0.5 -right-0.5 flex min-w-4 items-center justify-center rounded-sm bg-primary px-1 text-[10px] font-medium text-primary-foreground"
          >
            {{ playerStore.queue.length > 99 ? '99+' : playerStore.queue.length }}
          </span>
        </div><div class="hidden w-28 items-center gap-1 @min-[960px]/player:flex">
          <Button variant="ghost" size="icon-sm" :title="playerStore.muted ? t('player.unmute') : t('player.mute')" :aria-label="playerStore.muted ? t('player.unmute') : t('player.mute')" @click="playerStore.toggleMute()"><component :is="playerStore.muted || playerStore.volume === 0 ? LuVolumeX : LuVolume2" class="size-4" aria-hidden="true" /></Button><div class="min-w-0 flex-1">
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
        </div><div v-if="playerStore.currentTrack" class="hidden @min-[600px]/player:inline-flex">
          <DropdownMenu><DropdownMenuTrigger as-child><Button variant="ghost" size="icon-sm" :title="t('player.optionsMenu')" :aria-label="t('player.optionsMenu')"><component :is="LuSlidersHorizontal" class="size-4" aria-hidden="true" /></Button></DropdownMenuTrigger><DropdownMenuContent align="end" side="top"><PlayerOptionsMenuContent
              :quality-options="qualityOptions"
              :online-quality-options="onlineQualityOptions"
              :has-quality-menu-items="hasQualityMenuItems"
              :saving-bookmark="savingBookmark"
              :downloading-current="downloadingCurrent"
              @download="handleDownloadCurrent"
              @bookmark="saveCurrentBookmark"
            /></DropdownMenuContent></DropdownMenu>
        </div>
      </div>
    </div>
  </footer>
</template>
