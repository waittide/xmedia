import { ref, type Ref } from 'vue'
import { useI18n } from 'vue-i18n'
import type { RouteLocationRaw } from 'vue-router'
import { withAuthToken } from '@/api/client'
import { api as bookApi } from '@/domains/book/api'
import type { BookHomeOverviewDto } from '@/domains/book/types'
import { api as comicApi } from '@/domains/comic/api'
import type { HomeOverviewDto as ComicHomeOverviewDto } from '@/domains/comic/types'
import { api as musicApi, buildCoverUrl as buildMusicCoverUrl } from '@/domains/music/api'
import type { HomeOverviewDto as MusicHomeOverviewDto } from '@/domains/music/types'
import { api as videoApi, buildPosterUrl as buildVideoPosterUrl } from '@/domains/video/api'
import type { VideoSummaryDto } from '@/domains/video/types'
import { libraryRoute } from '@/sources'
import { useSnackbarStore } from '@/stores/snackbar'
import type { MediaKind } from '@/types/api'
import { formatDuration } from '@/utils/format'

export interface ExploreShelfItem {
  key: string
  title: string
  subtitle?: string
  meta?: string
  coverUrl: string | null
  aspect: 'poster' | 'video' | 'square'
  badgeTopLeft?: string
  badgeTopRight?: string
  progressPercent?: number | null
  to?: RouteLocationRaw
  onClick?: () => void
}

export interface ExploreShelf {
  key: string
  title: string
  seeAllTo?: RouteLocationRaw
  aspect: 'poster' | 'video' | 'square'
  items: ExploreShelfItem[]
}

export interface ExplorePoolPreviewItem {
  id: string
  libraryId: string
  title: string
  subtitle?: string
  badge?: string
  durationSecs?: number
  coverUrl: string | null
  bound: boolean
}

const MAX_POOL_PREVIEW = 12

function formatRemainingDuration(v: VideoSummaryDto): string {
  const p = v.progress
  if (!p || p.completed) return ''
  const total = v.duration_secs || p.duration_secs || 0
  if (total <= 0) return ''
  const remain = Math.max(0, Math.round(total - p.position_secs))
  if (remain <= 0) return ''
  return formatDuration(remain)
}

function formatEpisodeTag(v: VideoSummaryDto): string {
  if (v.season_number != null && v.episode_number != null) {
    return `S${String(v.season_number).padStart(2, '0')}E${String(v.episode_number).padStart(2, '0')}`
  }
  if (v.episode_number != null) {
    return `E${String(v.episode_number).padStart(2, '0')}`
  }
  return ''
}

function computeVideoProgress(v: VideoSummaryDto): number | null {
  const p = v.progress
  if (!p) return null
  if (p.completed) return 100
  const dur = Math.max(1, v.duration_secs || p.duration_secs || 1)
  const pct = Math.min(100, Math.round((p.position_secs / dur) * 100))
  return pct > 0 ? pct : null
}

function authCover(url: string | null | undefined): string | null {
  if (!url) return null
  return withAuthToken(url)
}

function prioritizeUnbound(items: ExplorePoolPreviewItem[]): ExplorePoolPreviewItem[] {
  const unbound = items.filter((item) => !item.bound)
  if (unbound.length === 0) return []
  return unbound.slice(0, MAX_POOL_PREVIEW)
}

export function useExploreHomeData(domain: Ref<MediaKind>) {
  const { t } = useI18n()
  const snackbarStore = useSnackbarStore()

  const loading = ref(false)
  const error = ref<string | null>(null)
  const shelves = ref<ExploreShelf[]>([])
  const bookOverview = ref<BookHomeOverviewDto | null>(null)
  const comicOverview = ref<ComicHomeOverviewDto | null>(null)
  const musicOverview = ref<MusicHomeOverviewDto | null>(null)
  const refreshingRandomMusic = ref(false)
  const poolCovers = ref<Record<string, string | null>>({})
  const poolPreview = ref<ExplorePoolPreviewItem[]>([])
  const bindingPoolIds = ref<Set<string>>(new Set())

  let loadSeq = 0
  let coverSeq = 0
  let lastDomain: MediaKind | null = null

  async function loadPoolCovers(
    targetDomain: MediaKind,
    libraryIds: readonly string[],
  ): Promise<void> {
    const seq = ++coverSeq
    if (libraryIds.length === 0) {
      poolCovers.value = {}
      poolPreview.value = []
      return
    }
    const collectedPreview: ExplorePoolPreviewItem[] = []

    const entries = await Promise.all(
      libraryIds.map(async (libId): Promise<[string, string | null]> => {
        try {
          if (targetDomain === 'video') {
            const res = await videoApi.listPool({ library_id: libId })
            const pk =
              res.shows.find((s) => s.poster_key)?.poster_key ??
              res.movies.find((m) => m.poster_key)?.poster_key ??
              null
            for (const sh of res.shows.slice(0, 12)) {
              collectedPreview.push({
                id: sh.id,
                libraryId: libId,
                title: sh.title,
                subtitle: [
                  sh.year ? String(sh.year) : '',
                  sh.episode_count > 0 ? `${sh.episode_count} EP` : '',
                ]
                  .filter(Boolean)
                  .join(' · '),
                badge: sh.rating != null ? `★ ${sh.rating.toFixed(1)}` : undefined,
                coverUrl: buildVideoPosterUrl(sh.poster_key, 480),
                bound: sh.bound,
              })
            }
            for (const mv of res.movies.slice(0, 6)) {
              collectedPreview.push({
                id: mv.id,
                libraryId: libId,
                title: mv.title,
                subtitle: [
                  mv.year ? String(mv.year) : '',
                  mv.duration_secs > 0 ? formatDuration(mv.duration_secs) : '',
                ]
                  .filter(Boolean)
                  .join(' · '),
                badge: mv.rating != null ? `★ ${mv.rating.toFixed(1)}` : undefined,
                coverUrl: buildVideoPosterUrl(mv.poster_key, 480),
                bound: mv.bound,
              })
            }
            return [libId, buildVideoPosterUrl(pk, 560)]
          }

          if (targetDomain === 'comic') {
            const list = await comicApi.listPool({ library_id: libId })
            const rawUrl = list.find((s) => s.cover_url)?.cover_url ?? null
            for (const s of list.slice(0, 14)) {
              collectedPreview.push({
                id: s.id,
                libraryId: libId,
                title: s.title,
                subtitle: s.writers?.[0] || undefined,
                badge: s.chapter_count > 0 ? `${s.chapter_count} Ch` : undefined,
                coverUrl: authCover(s.cover_url),
                bound: s.bound,
              })
            }
            return [libId, authCover(rawUrl)]
          }

          if (targetDomain === 'book') {
            const res = await bookApi.listPool({ library_id: libId, page: 1, page_size: 14 })
            const first = res.items.find((b) => b.has_cover)
            for (const b of res.items) {
              collectedPreview.push({
                id: b.id,
                libraryId: libId,
                title: b.metadata.title,
                subtitle: b.metadata.authors.join(', ') || b.format.toUpperCase(),
                badge: b.format.toUpperCase(),
                coverUrl: b.has_cover ? bookApi.coverUrl(b.id, b.updated_at) : null,
                bound: b.bound,
              })
            }
            return [libId, first ? bookApi.coverUrl(first.id, first.updated_at) : null]
          }

          const res = await musicApi.listPool({ library_id: libId, page: 1, page_size: 12 })
          const first = res.items.find((tr) => tr.cover_key)
          for (const tr of res.items) {
            collectedPreview.push({
              id: tr.id,
              libraryId: libId,
              title: tr.title,
              subtitle: [tr.artist_name, tr.album_title].filter(Boolean).join(' · '),
              badge: tr.is_lossless ? tr.format.toUpperCase() : undefined,
              durationSecs: tr.duration_secs,
              coverUrl: tr.cover_key ? buildMusicCoverUrl(tr.id, 240) : null,
              bound: tr.bound,
            })
          }
          return [libId, first ? buildMusicCoverUrl(first.id, 400) : null]
        } catch {
          return [libId, null]
        }
      }),
    )
    if (seq !== coverSeq) return
    poolCovers.value = Object.fromEntries(entries)
    poolPreview.value = prioritizeUnbound(collectedPreview)
  }

  async function bindPoolPreviewItem(
    targetDomain: MediaKind,
    item: ExplorePoolPreviewItem,
  ): Promise<void> {
    if (item.bound || bindingPoolIds.value.has(item.id)) return
    const nextBusy = new Set(bindingPoolIds.value)
    nextBusy.add(item.id)
    bindingPoolIds.value = nextBusy
    try {
      if (targetDomain === 'video') {
        await videoApi.bindItems({ item_ids: [item.id] })
      } else if (targetDomain === 'comic') {
        await comicApi.bindItems({ item_ids: [item.id] })
      } else if (targetDomain === 'book') {
        await bookApi.bindItems({ item_ids: [item.id] })
      } else {
        await musicApi.bindItems({ item_ids: [item.id] })
      }
      poolPreview.value = poolPreview.value.map((p) =>
        p.id === item.id ? { ...p, bound: true } : p,
      )
      snackbarStore.show(t('pool.boundToast', { count: 1 }))
      void load(targetDomain)
    } catch (err) {
      snackbarStore.show({
        message: err instanceof Error ? err.message : String(err),
        tone: 'error',
      })
    } finally {
      const done = new Set(bindingPoolIds.value)
      done.delete(item.id)
      bindingPoolIds.value = done
    }
  }

  async function refreshRandomMusic(): Promise<void> {
    if (refreshingRandomMusic.value || !musicOverview.value) return
    refreshingRandomMusic.value = true
    try {
      const nextRandom = await musicApi.randomTracks(16)
      if (musicOverview.value) {
        musicOverview.value = {
          ...musicOverview.value,
          random_tracks: nextRandom,
        }
      }
    } catch {
      // keep existing list if random refresh fails
    } finally {
      refreshingRandomMusic.value = false
    }
  }

  async function load(targetDomain: MediaKind = domain.value): Promise<void> {
    const seq = ++loadSeq
    if (lastDomain !== targetDomain) {
      shelves.value = []
      poolCovers.value = {}
      poolPreview.value = []
      bookOverview.value = null
      comicOverview.value = null
      musicOverview.value = null
      lastDomain = targetDomain
    }
    loading.value = true
    error.value = null

    try {
      if (targetDomain === 'video') {
        const data = await videoApi.homeOverview()
        if (seq !== loadSeq) return

        const standaloneMovies = data.recent_videos.filter((v) => !v.show_id)
        const nextShelves: ExploreShelf[] = []
        if (data.continue_watching.length > 0) {
          nextShelves.push({
            key: 'video-continue',
            title: t('domainUi.continueWatching'),
            seeAllTo: libraryRoute('video'),
            aspect: 'video',
            items: data.continue_watching.map((v) => {
              const epTag = formatEpisodeTag(v)
              const pct = computeVideoProgress(v)
              const remain = formatRemainingDuration(v)
              return {
                key: v.id,
                title: v.show_title || v.title,
                subtitle: v.show_title
                  ? [epTag, v.title].filter(Boolean).join(' · ')
                  : (v.year ? String(v.year) : undefined),
                coverUrl: buildVideoPosterUrl(v.poster_key, 560),
                aspect: 'video',
                badgeTopLeft: epTag || undefined,
                badgeTopRight: remain
                  ? `-${remain}`
                  : v.duration_secs > 0
                    ? formatDuration(v.duration_secs)
                    : undefined,
                progressPercent: pct,
                to: { path: `/video/play/${encodeURIComponent(v.id)}` },
              }
            }),
          })
        }

        if (data.recent_shows.length > 0) {
          nextShelves.push({
            key: 'video-shows',
            title: t('domainUi.exploreRecentShows'),
            seeAllTo: libraryRoute('video', { view: 'shows' }),
            aspect: 'poster',
            items: data.recent_shows.map((sh) => ({
              key: sh.id,
              title: sh.title,
              subtitle: [
                sh.year ? String(sh.year) : '',
                sh.episode_count > 0 ? `${sh.episode_count} EP` : '',
              ]
                .filter(Boolean)
                .join(' · '),
              coverUrl: buildVideoPosterUrl(sh.poster_key, 480),
              aspect: 'poster',
              badgeTopRight: sh.rating != null ? `★ ${sh.rating.toFixed(1)}` : undefined,
              progressPercent:
                sh.episode_count > 0 && sh.watched_episode_count > 0
                  ? Math.min(100, Math.round((sh.watched_episode_count / sh.episode_count) * 100))
                  : null,
              to: { path: `/video/item/${encodeURIComponent(sh.id)}` },
            })),
          })
        }

        if (standaloneMovies.length > 0) {
          nextShelves.push({
            key: 'video-movies',
            title: t('domainUi.exploreRecentMovies'),
            seeAllTo: libraryRoute('video', { view: 'movies' }),
            aspect: 'poster',
            items: standaloneMovies.map((mv) => ({
              key: mv.id,
              title: mv.title,
              subtitle: [
                mv.year ? String(mv.year) : '',
                mv.duration_secs > 0 ? formatDuration(mv.duration_secs) : '',
              ]
                .filter(Boolean)
                .join(' · '),
              coverUrl: buildVideoPosterUrl(mv.poster_key, 480),
              aspect: 'poster',
              badgeTopRight: mv.rating != null ? `★ ${mv.rating.toFixed(1)}` : undefined,
              progressPercent: computeVideoProgress(mv),
              to: { path: `/video/item/${encodeURIComponent(mv.id)}`, query: { kind: 'movie' } },
            })),
          })
        }

        shelves.value = nextShelves
        return
      }

      if (targetDomain === 'book') {
        const data = await bookApi.homeOverview()
        if (seq !== loadSeq) return
        bookOverview.value = data
        return
      }

      if (targetDomain === 'comic') {
        const data = await comicApi.homeOverview()
        if (seq !== loadSeq) return
        comicOverview.value = data
        return
      }

      const data = await musicApi.homeOverview()
      if (seq !== loadSeq) return
      musicOverview.value = data
    } catch (err) {
      if (seq !== loadSeq) return
      error.value = err instanceof Error ? err.message : String(err)
    } finally {
      if (seq === loadSeq) {
        loading.value = false
      }
    }
  }

  return {
    loading,
    error,
    shelves,
    bookOverview,
    comicOverview,
    musicOverview,
    refreshingRandomMusic,
    poolCovers,
    poolPreview,
    bindingPoolIds,
    load,
    loadPoolCovers,
    bindPoolPreviewItem,
    refreshRandomMusic,
  }
}
