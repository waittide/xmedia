import { ref, type Ref } from 'vue'
import { useI18n } from 'vue-i18n'
import type { RouteLocationRaw } from 'vue-router'
import { api as bookApi } from '@/domains/book/api'
import { api as comicApi } from '@/domains/comic/api'
import { api as musicApi, buildCoverUrl as buildMusicCoverUrl } from '@/domains/music/api'
import { usePlayerStore as useMusicPlayerStore } from '@/domains/music/player'
import { api as videoApi, buildPosterUrl as buildVideoPosterUrl } from '@/domains/video/api'
import type { VideoSummaryDto } from '@/domains/video/types'
import { libraryRoute } from '@/sources'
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

export function useExploreHomeData(domain: Ref<MediaKind>) {
  const { t } = useI18n()
  const musicPlayer = useMusicPlayerStore()

  const loading = ref(false)
  const error = ref<string | null>(null)
  const shelves = ref<ExploreShelf[]>([])
  const poolCovers = ref<Record<string, string | null>>({})

  let loadSeq = 0
  let coverSeq = 0

  async function loadPoolCovers(
    targetDomain: MediaKind,
    libraryIds: readonly string[],
  ): Promise<void> {
    const seq = ++coverSeq
    if (libraryIds.length === 0) {
      poolCovers.value = {}
      return
    }
    const entries = await Promise.all(
      libraryIds.map(async (libId): Promise<[string, string | null]> => {
        try {
          if (targetDomain === 'video') {
            const res = await videoApi.listPool({ library_id: libId })
            const pk =
              res.shows.find((s) => s.poster_key)?.poster_key ??
              res.movies.find((m) => m.poster_key)?.poster_key ??
              null
            return [libId, buildVideoPosterUrl(pk, 560)]
          }
          if (targetDomain === 'comic') {
            const list = await comicApi.listPool({ library_id: libId })
            const url = list.find((s) => s.cover_url)?.cover_url ?? null
            return [libId, url]
          }
          if (targetDomain === 'book') {
            const res = await bookApi.listPool({ library_id: libId, page: 1, page_size: 4 })
            const first = res.items.find((b) => b.has_cover)
            return [libId, first ? bookApi.coverUrl(first.id, first.updated_at) : null]
          }
          const res = await musicApi.listPool({ library_id: libId, page: 1, page_size: 4 })
          const first = res.items.find((tr) => tr.cover_key)
          return [libId, first ? buildMusicCoverUrl(first.id, 400) : null]
        } catch {
          return [libId, null]
        }
      }),
    )
    if (seq !== coverSeq) return
    poolCovers.value = Object.fromEntries(entries)
  }

  async function load(targetDomain: MediaKind = domain.value): Promise<void> {
    const seq = ++loadSeq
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

      if (targetDomain === 'comic') {
        const data = await comicApi.homeOverview()
        if (seq !== loadSeq) return

        const nextShelves: ExploreShelf[] = []
        if (data.continue_reading.length > 0) {
          nextShelves.push({
            key: 'comic-continue',
            title: t('domainUi.continueReading'),
            seeAllTo: libraryRoute('comic'),
            aspect: 'poster',
            items: data.continue_reading.map(({ series: s, pointer: p }) => {
              const pct =
                p.total_pages > 0
                  ? Math.min(100, Math.round((p.current_page / p.total_pages) * 100))
                  : null
              return {
                key: s.id,
                title: s.title,
                subtitle:
                  p.chapter_title || (p.chapter_number ? `#${p.chapter_number}` : undefined),
                coverUrl: s.cover_url,
                aspect: 'poster',
                progressPercent: pct,
                to: { path: `/comic/play/${encodeURIComponent(p.chapter_id)}` },
              }
            }),
          })
        }
        if (data.recently_updated.length > 0) {
          nextShelves.push({
            key: 'comic-updated',
            title: t('domainUi.exploreRecentlyUpdated'),
            seeAllTo: libraryRoute('comic'),
            aspect: 'poster',
            items: data.recently_updated.map((s) => ({
              key: s.id,
              title: s.title,
              subtitle: [
                s.writers[0] ?? '',
                s.chapter_count > 0 ? `${s.chapter_count} Ch` : '',
              ]
                .filter(Boolean)
                .join(' · '),
              coverUrl: s.cover_url,
              aspect: 'poster',
              to: { path: `/comic/item/${encodeURIComponent(s.id)}` },
            })),
          })
        }
        if (data.recently_added.length > 0) {
          nextShelves.push({
            key: 'comic-added',
            title: t('domainUi.recentlyAdded'),
            seeAllTo: libraryRoute('comic'),
            aspect: 'poster',
            items: data.recently_added.map((s) => ({
              key: s.id,
              title: s.title,
              subtitle: [
                s.writers[0] ?? '',
                s.chapter_count > 0 ? `${s.chapter_count} Ch` : '',
              ]
                .filter(Boolean)
                .join(' · '),
              coverUrl: s.cover_url,
              aspect: 'poster',
              to: { path: `/comic/item/${encodeURIComponent(s.id)}` },
            })),
          })
        }

        shelves.value = nextShelves
        return
      }

      if (targetDomain === 'book') {
        const data = await bookApi.homeOverview()
        if (seq !== loadSeq) return

        const nextShelves: ExploreShelf[] = []
        if (data.continue_reading.length > 0) {
          nextShelves.push({
            key: 'book-continue',
            title: t('domainUi.continueReading'),
            seeAllTo: libraryRoute('book'),
            aspect: 'poster',
            items: data.continue_reading.map((b) => {
              const pct = b.progress
                ? Math.min(100, Math.round(b.progress.progress_percent))
                : null
              return {
                key: b.id,
                title: b.metadata.title,
                subtitle: b.metadata.authors.join(', ') || b.format.toUpperCase(),
                coverUrl: b.has_cover ? bookApi.coverUrl(b.id, b.updated_at) : null,
                aspect: 'poster',
                badgeTopLeft: b.format.toUpperCase(),
                progressPercent: pct,
                to: { path: `/book/play/${encodeURIComponent(b.id)}` },
              }
            }),
          })
        }
        if (data.recently_added.length > 0) {
          nextShelves.push({
            key: 'book-added',
            title: t('domainUi.recentlyAdded'),
            seeAllTo: libraryRoute('book'),
            aspect: 'poster',
            items: data.recently_added.map((b) => ({
              key: b.id,
              title: b.metadata.title,
              subtitle: b.metadata.authors.join(', ') || b.format.toUpperCase(),
              coverUrl: b.has_cover ? bookApi.coverUrl(b.id, b.updated_at) : null,
              aspect: 'poster',
              badgeTopRight:
                b.metadata.rating != null ? `★ ${b.metadata.rating.toFixed(1)}` : undefined,
              to: { path: `/book/item/${encodeURIComponent(b.id)}` },
            })),
          })
        }

        shelves.value = nextShelves
        return
      }

      // Music domain
      const data = await musicApi.homeOverview()
      if (seq !== loadSeq) return

      const nextShelves: ExploreShelf[] = []
      if (data.recent_played_tracks.length > 0) {
        const tracks = data.recent_played_tracks
        nextShelves.push({
          key: 'music-recent-tracks',
          title: t('domainUi.exploreRecentTracks'),
          seeAllTo: libraryRoute('music'),
          aspect: 'square',
          items: tracks.map((tr, idx) => ({
            key: tr.id,
            title: tr.title,
            subtitle: tr.artist_name || tr.album_title,
            coverUrl: tr.cover_key ? buildMusicCoverUrl(tr.id, 400) : null,
            aspect: 'square',
            badgeTopRight: tr.duration_secs > 0 ? formatDuration(tr.duration_secs) : undefined,
            onClick: () => {
              musicPlayer.playQueue(tracks, idx)
            },
          })),
        })
      }
      if (data.frequent_albums.length > 0) {
        nextShelves.push({
          key: 'music-frequent-albums',
          title: t('domainUi.exploreFrequentAlbums'),
          seeAllTo: libraryRoute('music', { view: 'albums' }),
          aspect: 'square',
          items: data.frequent_albums.map((alb) => ({
            key: alb.id,
            title: alb.title,
            subtitle: [alb.album_artist_name, alb.year ? String(alb.year) : '']
              .filter(Boolean)
              .join(' · '),
            coverUrl: alb.cover_key ? buildMusicCoverUrl(alb.id, 400) : null,
            aspect: 'square',
            to: { path: `/music/item/${encodeURIComponent(alb.id)}` },
          })),
        })
      }
      if (data.recent_added_albums.length > 0) {
        nextShelves.push({
          key: 'music-recent-albums',
          title: t('domainUi.exploreRecentAlbums'),
          seeAllTo: libraryRoute('music', { view: 'albums' }),
          aspect: 'square',
          items: data.recent_added_albums.map((alb) => ({
            key: alb.id,
            title: alb.title,
            subtitle: [alb.album_artist_name, alb.year ? String(alb.year) : '']
              .filter(Boolean)
              .join(' · '),
            coverUrl: alb.cover_key ? buildMusicCoverUrl(alb.id, 400) : null,
            aspect: 'square',
            to: { path: `/music/item/${encodeURIComponent(alb.id)}` },
          })),
        })
      }

      shelves.value = nextShelves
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
    poolCovers,
    load,
    loadPoolCovers,
  }
}
