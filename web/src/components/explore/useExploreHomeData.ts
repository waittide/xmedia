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

export interface ExploreHeroSlide {
  key: string
  badge: string
  title: string
  meta: string
  rating?: number | null
  description?: string | null
  coverUrl: string | null
  coverAspect: 'poster' | 'video' | 'square'
  progressPercent?: number | null
  primaryLabel: string
  primaryTo?: RouteLocationRaw
  onPrimary?: () => void
  detailLabel?: string
  detailTo?: RouteLocationRaw
}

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
  layout?: 'shelf' | 'compact-resume'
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
  const heroSlides = ref<ExploreHeroSlide[]>([])
  const shelves = ref<ExploreShelf[]>([])

  let loadSeq = 0

  async function load(targetDomain: MediaKind = domain.value): Promise<void> {
    const seq = ++loadSeq
    loading.value = true
    error.value = null

    try {
      if (targetDomain === 'video') {
        const data = await videoApi.homeOverview()
        if (seq !== loadSeq) return

        const slides: ExploreHeroSlide[] = []
        const seenHeroShowIds = new Set<string>()
        const showById = new Map(data.recent_shows.map((sh) => [sh.id, sh]))

        for (const v of data.continue_watching.slice(0, 2)) {
          const epTag = formatEpisodeTag(v)
          const showKey = v.show_id ?? v.id
          seenHeroShowIds.add(showKey)
          const matchedShow = v.show_id ? showById.get(v.show_id) : undefined
          const detailTo: RouteLocationRaw = v.show_id
            ? { path: `/video/item/${encodeURIComponent(v.show_id)}` }
            : { path: `/video/item/${encodeURIComponent(v.id)}`, query: { kind: 'movie' } }
          const metaParts = [
            v.year || matchedShow?.year ? String(v.year || matchedShow?.year) : '',
            v.studio || matchedShow?.studio || '',
            epTag,
            v.duration_secs > 0 ? formatDuration(v.duration_secs) : '',
          ].filter(Boolean)

          slides.push({
            key: `cw-${v.id}`,
            badge: epTag
              ? `${t('domainUi.continueWatching')} · ${epTag}`
              : t('domainUi.continueWatching'),
            title: v.show_title || v.title,
            meta: metaParts.join(' · '),
            rating: v.rating ?? matchedShow?.rating ?? null,
            description: v.summary || matchedShow?.summary || null,
            coverUrl: buildVideoPosterUrl(matchedShow?.poster_key ?? v.poster_key, 720),
            coverAspect: matchedShow?.poster_key ? 'poster' : 'video',
            progressPercent: computeVideoProgress(v),
            primaryLabel: t('common.playNow'),
            primaryTo: { path: `/video/play/${encodeURIComponent(v.id)}` },
            detailLabel: t('common.viewDetails'),
            detailTo,
          })
        }

        for (const sh of data.recent_shows) {
          if (slides.length >= 5) break
          if (seenHeroShowIds.has(sh.id)) continue
          seenHeroShowIds.add(sh.id)
          const metaParts = [
            sh.year ? String(sh.year) : '',
            sh.studio ?? '',
            sh.season_count > 0 ? `${sh.season_count} S` : '',
            sh.episode_count > 0 ? `${sh.episode_count} EP` : '',
          ].filter(Boolean)
          slides.push({
            key: `show-${sh.id}`,
            badge: t('domainUi.exploreFeaturedBadge'),
            title: sh.title,
            meta: metaParts.join(' · '),
            rating: sh.rating ?? null,
            description: sh.summary || null,
            coverUrl: buildVideoPosterUrl(sh.poster_key, 720),
            coverAspect: 'poster',
            primaryLabel: t('common.viewDetails'),
            primaryTo: { path: `/video/item/${encodeURIComponent(sh.id)}` },
          })
        }

        const standaloneMovies = data.recent_videos.filter((v) => !v.show_id)
        for (const mv of standaloneMovies) {
          if (slides.length >= 5) break
          if (seenHeroShowIds.has(mv.id)) continue
          seenHeroShowIds.add(mv.id)
          const metaParts = [
            mv.year ? String(mv.year) : '',
            mv.studio ?? '',
            mv.duration_secs > 0 ? formatDuration(mv.duration_secs) : '',
            mv.resolution ?? '',
          ].filter(Boolean)
          slides.push({
            key: `movie-${mv.id}`,
            badge: t('domainUi.exploreFeaturedBadge'),
            title: mv.title,
            meta: metaParts.join(' · '),
            rating: mv.rating ?? null,
            description: mv.summary || null,
            coverUrl: buildVideoPosterUrl(mv.poster_key, 720),
            coverAspect: 'poster',
            primaryLabel: t('common.playNow'),
            primaryTo: { path: `/video/play/${encodeURIComponent(mv.id)}` },
            detailLabel: t('common.viewDetails'),
            detailTo: { path: `/video/item/${encodeURIComponent(mv.id)}`, query: { kind: 'movie' } },
          })
        }

        const nextShelves: ExploreShelf[] = []
        if (data.continue_watching.length > 0) {
          nextShelves.push({
            key: 'video-continue',
            title: t('domainUi.continueWatching'),
            seeAllTo: libraryRoute('video'),
            layout: 'compact-resume',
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
                meta: [remain ? `-${remain}` : '', pct != null ? `${pct}%` : '']
                  .filter(Boolean)
                  .join(' · '),
                coverUrl: buildVideoPosterUrl(v.poster_key, 400),
                aspect: 'video',
                badgeTopLeft: epTag || undefined,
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

        heroSlides.value = slides
        shelves.value = nextShelves
        return
      }

      if (targetDomain === 'comic') {
        const data = await comicApi.homeOverview()
        if (seq !== loadSeq) return

        const slides: ExploreHeroSlide[] = []
        const seenIds = new Set<string>()

        for (const item of data.continue_reading.slice(0, 2)) {
          const s = item.series
          const p = item.pointer
          seenIds.add(s.id)
          const pct =
            p.total_pages > 0
              ? Math.min(100, Math.round((p.current_page / p.total_pages) * 100))
              : null
          slides.push({
            key: `comic-cw-${s.id}`,
            badge: t('domainUi.continueReading'),
            title: s.title,
            meta: [
              p.chapter_title || (p.chapter_number ? `#${p.chapter_number}` : ''),
              s.writers.slice(0, 2).join(', '),
            ]
              .filter(Boolean)
              .join(' · '),
            coverUrl: s.cover_url,
            coverAspect: 'poster',
            progressPercent: pct,
            primaryLabel: t('common.startReading'),
            primaryTo: { path: `/comic/play/${encodeURIComponent(p.chapter_id)}` },
            detailLabel: t('common.viewDetails'),
            detailTo: { path: `/comic/item/${encodeURIComponent(s.id)}` },
          })
        }

        for (const s of [...data.recently_updated, ...data.recently_added]) {
          if (slides.length >= 5) break
          if (seenIds.has(s.id)) continue
          seenIds.add(s.id)
          slides.push({
            key: `comic-${s.id}`,
            badge: t('domainUi.exploreFeaturedBadge'),
            title: s.title,
            meta: [
              s.writers.slice(0, 2).join(', '),
              s.chapter_count > 0 ? `${s.chapter_count} Ch` : '',
            ]
              .filter(Boolean)
              .join(' · '),
            coverUrl: s.cover_url,
            coverAspect: 'poster',
            primaryLabel: t('common.viewDetails'),
            primaryTo: { path: `/comic/item/${encodeURIComponent(s.id)}` },
          })
        }

        const nextShelves: ExploreShelf[] = []
        if (data.continue_reading.length > 0) {
          nextShelves.push({
            key: 'comic-continue',
            title: t('domainUi.continueReading'),
            seeAllTo: libraryRoute('comic'),
            layout: 'compact-resume',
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
                meta:
                  p.total_pages > 0
                    ? `${p.current_page}/${p.total_pages}${pct != null ? ` · ${pct}%` : ''}`
                    : undefined,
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

        heroSlides.value = slides
        shelves.value = nextShelves
        return
      }

      if (targetDomain === 'book') {
        const data = await bookApi.homeOverview()
        if (seq !== loadSeq) return

        const slides: ExploreHeroSlide[] = []
        const seenIds = new Set<string>()

        for (const b of data.continue_reading.slice(0, 2)) {
          seenIds.add(b.id)
          const pct = b.progress ? Math.min(100, Math.round(b.progress.progress_percent)) : null
          slides.push({
            key: `book-cw-${b.id}`,
            badge: t('domainUi.continueReading'),
            title: b.metadata.title,
            meta: [
              b.metadata.authors.slice(0, 2).join(', '),
              b.format.toUpperCase(),
            ]
              .filter(Boolean)
              .join(' · '),
            rating: b.metadata.rating ?? null,
            description: b.metadata.description ?? null,
            coverUrl: b.has_cover ? bookApi.coverUrl(b.id, b.updated_at) : null,
            coverAspect: 'poster',
            progressPercent: pct,
            primaryLabel: t('common.startReading'),
            primaryTo: { path: `/book/play/${encodeURIComponent(b.id)}` },
            detailLabel: t('common.viewDetails'),
            detailTo: { path: `/book/item/${encodeURIComponent(b.id)}` },
          })
        }

        for (const b of data.recently_added) {
          if (slides.length >= 5) break
          if (seenIds.has(b.id)) continue
          seenIds.add(b.id)
          slides.push({
            key: `book-${b.id}`,
            badge: t('domainUi.exploreFeaturedBadge'),
            title: b.metadata.title,
            meta: [
              b.metadata.authors.slice(0, 2).join(', '),
              b.metadata.publisher ?? '',
              b.format.toUpperCase(),
            ]
              .filter(Boolean)
              .join(' · '),
            rating: b.metadata.rating ?? null,
            description: b.metadata.description ?? null,
            coverUrl: b.has_cover ? bookApi.coverUrl(b.id, b.updated_at) : null,
            coverAspect: 'poster',
            primaryLabel: t('common.startReading'),
            primaryTo: { path: `/book/play/${encodeURIComponent(b.id)}` },
            detailLabel: t('common.viewDetails'),
            detailTo: { path: `/book/item/${encodeURIComponent(b.id)}` },
          })
        }

        const nextShelves: ExploreShelf[] = []
        if (data.continue_reading.length > 0) {
          nextShelves.push({
            key: 'book-continue',
            title: t('domainUi.continueReading'),
            seeAllTo: libraryRoute('book'),
            layout: 'compact-resume',
            aspect: 'poster',
            items: data.continue_reading.map((b) => {
              const pct = b.progress
                ? Math.min(100, Math.round(b.progress.progress_percent))
                : null
              return {
                key: b.id,
                title: b.metadata.title,
                subtitle: b.metadata.authors.join(', ') || b.format.toUpperCase(),
                meta: [b.format.toUpperCase(), pct != null ? `${pct}%` : '']
                  .filter(Boolean)
                  .join(' · '),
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

        heroSlides.value = slides
        shelves.value = nextShelves
        return
      }

      // Music domain
      const data = await musicApi.homeOverview()
      if (seq !== loadSeq) return

      const slides: ExploreHeroSlide[] = []
      const seenAlbumIds = new Set<string>()
      const albumPool = [...data.frequent_albums, ...data.recent_added_albums]
      for (const alb of albumPool) {
        if (slides.length >= 5) break
        if (seenAlbumIds.has(alb.id)) continue
        seenAlbumIds.add(alb.id)
        slides.push({
          key: `alb-${alb.id}`,
          badge: t('domainUi.exploreFeaturedBadge'),
          title: alb.title,
          meta: [
            alb.album_artist_name,
            alb.year ? String(alb.year) : '',
            alb.genre ?? '',
            alb.track_count > 0 ? `${alb.track_count} Tracks` : '',
          ]
            .filter(Boolean)
            .join(' · '),
          coverUrl: alb.cover_key ? buildMusicCoverUrl(alb.id, 640) : null,
          coverAspect: 'square',
          primaryLabel: t('common.viewDetails'),
          primaryTo: { path: `/music/item/${encodeURIComponent(alb.id)}` },
        })
      }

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

      heroSlides.value = slides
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
    heroSlides,
    shelves,
    load,
  }
}
