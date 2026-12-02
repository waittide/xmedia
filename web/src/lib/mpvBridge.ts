import { ref } from 'vue'
import { getActiveAppServerBaseUrl, getActiveAuthHeader } from '@/api/appHost'

export interface MpvCapabilities {
  available: boolean
  videoAvailable: boolean
  audioAvailable: boolean
  version: string | null
  backend: string
  error: string | null
}

export interface MpvTrack {
  id: number
  type: 'video' | 'audio' | 'sub' | string
  title?: string | null
  lang?: string | null
  codec?: string | null
  external: boolean
  externalFilename?: string | null
  selected: boolean
  defaultTrack: boolean
  ffIndex?: number | null
}

export interface MpvVideoStateEvent {
  seq: number
  event: string
  timePos: number
  duration: number
  paused: boolean
  buffering: boolean
  eof: boolean
  aid: number | null
  sid: number | null
  tracks: MpvTrack[]
  error: string | null
}

export interface MpvAudioStateEvent {
  seq: number
  event: string
  timePos: number
  duration: number
  cacheEnd: number
  paused: boolean
  buffering: boolean
  ended: boolean
  error: string | null
}

export interface MpvSubtitleInput {
  id: string
  url: string
  title?: string | null
  lang?: string | null
  select?: boolean
}

export interface MpvLoadVideoRequest {
  url: string
  headers?: Record<string, string>
  startSecs?: number
  autoPlay?: boolean
  speed?: number
  volume?: number
  muted?: boolean
  subtitles?: MpvSubtitleInput[]
  initialAudioFfIndex?: number | null
  initialSubtitleFfIndex?: number | null
  disableSubtitles?: boolean
}

export interface MpvLoadAudioRequest {
  url: string
  headers?: Record<string, string>
  startSecs?: number
  autoPlay?: boolean
  speed?: number
  volume?: number
  muted?: boolean
}

interface TauriInternalsLike {
  invoke: <T = unknown>(cmd: string, args?: Record<string, unknown>) => Promise<T>
  transformCallback: (callback: (payload: unknown) => void, once?: boolean) => number
  unregisterCallback?: (id: number) => void
}

interface TauriEventEnvelope<T> {
  event: string
  id: number
  payload: T
}

const DEFAULT_CAPABILITIES: MpvCapabilities = {
  available: false,
  videoAvailable: false,
  audioAvailable: false,
  version: null,
  backend: 'html5',
  error: null,
}

export const mpvCapabilities = ref<MpvCapabilities>({ ...DEFAULT_CAPABILITIES })

let probePromise: Promise<MpvCapabilities> | null = null
let activeVideoSurfaceCount = 0

function getTauriInternals(): TauriInternalsLike | null {
  if (typeof window === 'undefined') return null
  const w = window as unknown as { __TAURI_INTERNALS__?: TauriInternalsLike }
  const internals = w.__TAURI_INTERNALS__
  if (
    internals &&
    typeof internals.invoke === 'function' &&
    typeof internals.transformCallback === 'function'
  ) {
    return internals
  }
  return null
}

export function isTauriIpcAvailable(): boolean {
  return getTauriInternals() !== null
}

async function tauriInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const internals = getTauriInternals()
  if (!internals) {
    throw new Error('Tauri IPC runtime is not available')
  }
  return internals.invoke<T>(cmd, args)
}

async function listenTauriEvent<T>(
  eventName: string,
  handler: (payload: T) => void,
): Promise<() => void> {
  const internals = getTauriInternals()
  if (!internals) {
    return () => {}
  }
  let disposed = false
  const callbackId = internals.transformCallback((raw) => {
    if (disposed) return
    const env = raw as TauriEventEnvelope<T> | null
    if (env && 'payload' in env) {
      handler(env.payload)
    }
  })

  try {
    const eventId = await internals.invoke<number>('plugin:event|listen', {
      event: eventName,
      target: { kind: 'Any' },
      handler: callbackId,
    })
    return () => {
      if (disposed) return
      disposed = true
      void internals
        .invoke('plugin:event|unlisten', { event: eventName, eventId })
        .catch(() => {})
      internals.unregisterCallback?.(callbackId)
    }
  } catch {
    disposed = true
    internals.unregisterCallback?.(callbackId)
    return () => {}
  }
}

export function probeMpvCapabilities(): Promise<MpvCapabilities> {
  if (probePromise) return probePromise
  if (!isTauriIpcAvailable()) {
    mpvCapabilities.value = { ...DEFAULT_CAPABILITIES }
    probePromise = Promise.resolve(mpvCapabilities.value)
    return probePromise
  }
  probePromise = tauriInvoke<MpvCapabilities>('mpv_capabilities')
    .then((caps) => {
      mpvCapabilities.value = caps
      return caps
    })
    .catch((err) => {
      mpvCapabilities.value = {
        ...DEFAULT_CAPABILITIES,
        error: err instanceof Error ? err.message : String(err),
      }
      return mpvCapabilities.value
    })
  return probePromise
}

export function isMpvVideoAvailable(): boolean {
  return mpvCapabilities.value.videoAvailable
}

export function isMpvAudioAvailable(): boolean {
  return mpvCapabilities.value.audioAvailable
}

export function setMpvVideoSurfaceCssActive(active: boolean): void {
  if (typeof document === 'undefined') return
  if (active) {
    activeVideoSurfaceCount += 1
    document.documentElement.classList.add('mpv-video-surface-active')
  } else {
    activeVideoSurfaceCount = Math.max(0, activeVideoSurfaceCount - 1)
    if (activeVideoSurfaceCount === 0) {
      document.documentElement.classList.remove('mpv-video-surface-active')
    }
  }
}

export function forceClearMpvVideoSurfaceCss(): void {
  activeVideoSurfaceCount = 0
  if (typeof document !== 'undefined') {
    document.documentElement.classList.remove('mpv-video-surface-active')
  }
}

export function resolveMpvAuthHeaders(rawUrl: string): Record<string, string> {
  const auth = getActiveAuthHeader()
  if (!auth.Authorization) return {}
  const trimmed = rawUrl.trim()
  if (trimmed.startsWith('/') && !trimmed.startsWith('//')) {
    return auth
  }
  const activeBase = getActiveAppServerBaseUrl()
  if (!activeBase) return {}
  try {
    const baseOrigin = new URL(activeBase).origin
    const targetOrigin = new URL(trimmed).origin
    return targetOrigin === baseOrigin ? auth : {}
  } catch {
    return {}
  }
}

export const mpvBridge = {
  probeCapabilities: probeMpvCapabilities,
  isVideoAvailable: isMpvVideoAvailable,
  isAudioAvailable: isMpvAudioAvailable,

  loadVideo(request: MpvLoadVideoRequest): Promise<number> {
    const headers = {
      ...resolveMpvAuthHeaders(request.url),
      ...(request.headers ?? {}),
    }
    return tauriInvoke<number>('mpv_video_load', {
      request: {
        ...request,
        headers,
      },
    })
  },
  setVideoPaused(paused: boolean): Promise<void> {
    return tauriInvoke<void>('mpv_video_set_paused', { paused })
  },
  seekVideo(positionSecs: number): Promise<void> {
    return tauriInvoke<void>('mpv_video_seek', { positionSecs })
  },
  setVideoVolume(volume: number): Promise<void> {
    return tauriInvoke<void>('mpv_video_set_volume', { volume })
  },
  setVideoMute(muted: boolean): Promise<void> {
    return tauriInvoke<void>('mpv_video_set_mute', { muted })
  },
  setVideoSpeed(speed: number): Promise<void> {
    return tauriInvoke<void>('mpv_video_set_speed', { speed })
  },
  setVideoAudioTrack(trackId: number | null): Promise<void> {
    return tauriInvoke<void>('mpv_video_set_audio_track', { trackId })
  },
  setVideoSubtitleTrack(trackId: number | null): Promise<void> {
    return tauriInvoke<void>('mpv_video_set_subtitle_track', { trackId })
  },
  addVideoSubtitle(
    url: string,
    opts?: { title?: string | null; lang?: string | null; select?: boolean },
  ): Promise<void> {
    return tauriInvoke<void>('mpv_video_add_subtitle', {
      url,
      title: opts?.title ?? null,
      lang: opts?.lang ?? null,
      select: opts?.select ?? true,
    })
  },
  setVideoVisible(visible: boolean): Promise<void> {
    return tauriInvoke<void>('mpv_video_set_visible', { visible })
  },
  stopVideo(): Promise<void> {
    return tauriInvoke<void>('mpv_video_stop')
  },
  listenVideoState(handler: (payload: MpvVideoStateEvent) => void): Promise<() => void> {
    return listenTauriEvent<MpvVideoStateEvent>('mpv://video-state', handler)
  },

  loadAudio(request: MpvLoadAudioRequest): Promise<number> {
    const headers = {
      ...resolveMpvAuthHeaders(request.url),
      ...(request.headers ?? {}),
    }
    return tauriInvoke<number>('mpv_audio_load', {
      request: {
        ...request,
        headers,
      },
    })
  },
  setAudioPaused(paused: boolean): Promise<void> {
    return tauriInvoke<void>('mpv_audio_set_paused', { paused })
  },
  seekAudio(positionSecs: number): Promise<void> {
    return tauriInvoke<void>('mpv_audio_seek', { positionSecs })
  },
  setAudioVolume(volume: number): Promise<void> {
    return tauriInvoke<void>('mpv_audio_set_volume', { volume })
  },
  setAudioMute(muted: boolean): Promise<void> {
    return tauriInvoke<void>('mpv_audio_set_mute', { muted })
  },
  setAudioSpeed(speed: number): Promise<void> {
    return tauriInvoke<void>('mpv_audio_set_speed', { speed })
  },
  stopAudio(): Promise<void> {
    return tauriInvoke<void>('mpv_audio_stop')
  },
  listenAudioState(handler: (payload: MpvAudioStateEvent) => void): Promise<() => void> {
    return listenTauriEvent<MpvAudioStateEvent>('mpv://audio-state', handler)
  },
}
