import {
  createRouter,
  createWebHistory,
  type LocationQuery,
  type LocationQueryRaw,
} from 'vue-router'
import { setUnauthorizedHandler } from '@/api/client'
import { beginRouteNavigation, endRouteNavigation } from '@/composables/useNavigationStack'
import { getDomainPlugin } from '@/sources/domainRegistry'
import { useAppClientStore } from '@/stores/appServers'
import { useAuthStore } from '@/stores/auth'
import { useDomainStore } from '@/stores/domain'
import { useThemeStore } from '@/stores/theme'
import type { MediaKind } from '@/types/api'

const EmptyRootRedirectView = { render: () => null }

const DESKTOP_SETTINGS_MEDIA_QUERY = '(min-width: 840px)'

export function ensureDomainLocale(domain: MediaKind): Promise<void> {
  return getDomainPlugin(domain).ensureLocale()
}

function resolvePreferredDomain(
  preferred: MediaKind,
  enabled: MediaKind[],
): MediaKind | null {
  if (enabled.includes(preferred)) return preferred
  return enabled[0] ?? null
}

function firstQueryString(query: LocationQuery, keys: readonly string[]): string {
  for (const key of keys) {
    const raw = query[key]
    if (typeof raw === 'string' && raw.trim()) return raw.trim()
    if (Array.isArray(raw)) {
      const hit = raw.find((v): v is string => typeof v === 'string' && v.trim().length > 0)
      if (hit) return hit.trim()
    }
  }
  return ''
}

function redirectNonLocalScopeToExplore(domain: MediaKind) {
  return (to: { query: LocationQuery }) => {
    const rawScope = firstQueryString(to.query, ['scope'])
    if (rawScope === 'pool' || rawScope === 'online' || rawScope === 'remote') {
      return { path: `/${domain}/explore`, query: to.query, replace: true }
    }
    return true
  }
}

export const router = createRouter({
  history: createWebHistory(),
  routes: [
    {
      path: '/setup',
      name: 'setup',
      component: () => import('@/views/SetupView.vue'),
      meta: { public: true, fullscreen: true },
    },
    {
      path: '/login',
      name: 'login',
      component: () => import('@/views/LoginView.vue'),
      meta: { public: true, fullscreen: true },
    },
    {
      path: '/app-onboarding',
      name: 'app-onboarding',
      component: () => import('@/views/AppOnboardingView.vue'),
      meta: { fullscreen: true },
    },

    // Standalone Fullscreen Readers & Players (static `/play/online` MUST precede `/play/:id`)
    {
      path: '/book/play/online',
      name: 'book-online-reader',
      component: () => import('@/domains/book/views/OnlineReaderView.vue'),
      meta: { domain: 'book' as MediaKind, fullscreen: true },
    },
    {
      path: '/book/play/:id',
      name: 'book-reader',
      component: () => import('@/domains/book/views/ReaderView.vue'),
      meta: { domain: 'book' as MediaKind, fullscreen: true },
    },
    {
      path: '/comic/play/online',
      name: 'comic-online-reader',
      component: () => import('@/domains/comic/views/OnlineComicReaderView.vue'),
      meta: { domain: 'comic' as MediaKind, fullscreen: true },
    },
    {
      path: '/comic/play/:id',
      name: 'comic-reader',
      component: () => import('@/domains/comic/views/ReaderView.vue'),
      meta: { domain: 'comic' as MediaKind, fullscreen: true },
    },
    {
      path: '/video/play/online',
      name: 'video-online-player',
      component: () => import('@/domains/video/views/OnlineVideoPlayerView.vue'),
      meta: { domain: 'video' as MediaKind, fullscreen: true },
    },
    {
      path: '/video/play/:id',
      name: 'video-player',
      component: () => import('@/domains/video/views/VideoPlayerView.vue'),
      meta: { domain: 'video' as MediaKind, fullscreen: true },
    },

    // Unified Workspace Shell — Canonical Isomorphic IA (§1.1)
    {
      path: '/',
      component: () => import('@/layouts/WorkspaceLayout.vue'),
      children: [
        {
          path: '',
          name: 'root',
          component: EmptyRootRedirectView,
        },

        // 1. Book Domain (/book -> /book/library)
        {
          path: 'book',
          name: 'book-home',
          redirect: (to) => ({ path: '/book/library', query: to.query }),
          meta: { domain: 'book' as MediaKind },
        },
        {
          path: 'book/library',
          name: 'book-library',
          component: () => import('@/domains/book/views/CatalogView.vue'),
          beforeEnter: redirectNonLocalScopeToExplore('book'),
          meta: { domain: 'book' as MediaKind },
        },
        {
          path: 'book/explore',
          name: 'book-explore',
          component: () => import('@/views/DomainExploreView.vue'),
          meta: { domain: 'book' as MediaKind },
        },
        {
          path: 'book/search',
          name: 'book-search',
          component: () => import('@/views/DomainSearchView.vue'),
          meta: { domain: 'book' as MediaKind },
        },
        {
          path: 'book/history',
          name: 'book-history',
          redirect: '/book/settings/history',
          meta: { domain: 'book' as MediaKind },
        },
        {
          path: 'book/settings/:section?',
          name: 'book-settings',
          component: () => import('@/views/DomainSettingsView.vue'),
          meta: { domain: 'book' as MediaKind },
        },
        {
          path: 'book/item/online',
          name: 'book-online-detail',
          component: () => import('@/domains/book/views/OnlineBookDetailView.vue'),
          meta: { domain: 'book' as MediaKind },
        },
        {
          path: 'book/item/:id',
          name: 'book-detail',
          component: () => import('@/domains/book/views/BookDetailView.vue'),
          meta: { domain: 'book' as MediaKind },
        },

        // 2. Comic Domain (/comic -> /comic/library)
        {
          path: 'comic',
          name: 'comic-home',
          redirect: (to) => ({ path: '/comic/library', query: to.query }),
          meta: { domain: 'comic' as MediaKind },
        },
        {
          path: 'comic/library',
          name: 'comic-library',
          component: () => import('@/domains/comic/views/SeriesListView.vue'),
          beforeEnter: redirectNonLocalScopeToExplore('comic'),
          meta: { domain: 'comic' as MediaKind },
        },
        {
          path: 'comic/explore',
          name: 'comic-explore',
          component: () => import('@/views/DomainExploreView.vue'),
          meta: { domain: 'comic' as MediaKind },
        },
        {
          path: 'comic/search',
          name: 'comic-search',
          component: () => import('@/views/DomainSearchView.vue'),
          meta: { domain: 'comic' as MediaKind },
        },
        {
          path: 'comic/history',
          name: 'comic-history',
          redirect: '/comic/settings/history',
          meta: { domain: 'comic' as MediaKind },
        },
        {
          path: 'comic/settings/:section?',
          name: 'comic-settings',
          component: () => import('@/views/DomainSettingsView.vue'),
          meta: { domain: 'comic' as MediaKind },
        },
        {
          path: 'comic/item/online',
          name: 'comic-online-detail',
          component: () => import('@/domains/comic/views/OnlineComicDetailView.vue'),
          meta: { domain: 'comic' as MediaKind },
        },
        {
          path: 'comic/item/:id',
          name: 'comic-series-detail',
          component: () => import('@/domains/comic/views/SeriesDetailView.vue'),
          meta: { domain: 'comic' as MediaKind },
        },

        // 3. Music Domain (/music -> /music/library)
        {
          path: 'music',
          name: 'music-home',
          redirect: (to) => ({ path: '/music/library', query: to.query }),
          meta: { domain: 'music' as MediaKind },
        },
        {
          path: 'music/library',
          name: 'music-library',
          component: () => import('@/domains/music/views/SongsView.vue'),
          beforeEnter: redirectNonLocalScopeToExplore('music'),
          meta: { domain: 'music' as MediaKind },
        },
        {
          path: 'music/explore',
          name: 'music-explore',
          component: () => import('@/views/DomainExploreView.vue'),
          meta: { domain: 'music' as MediaKind },
        },
        {
          path: 'music/search',
          name: 'music-search',
          component: () => import('@/views/DomainSearchView.vue'),
          meta: { domain: 'music' as MediaKind },
        },
        {
          path: 'music/history',
          name: 'music-history',
          redirect: '/music/settings/history',
          meta: { domain: 'music' as MediaKind },
        },
        {
          path: 'music/settings/:section?',
          name: 'music-settings',
          component: () => import('@/views/DomainSettingsView.vue'),
          meta: { domain: 'music' as MediaKind },
        },
        {
          // Placeholder until Wave 4B introduces online track/album detail resolution
          path: 'music/item/online',
          name: 'music-online-detail',
          redirect: (to) => {
            const query: LocationQueryRaw = { scope: 'online' }
            const source = firstQueryString(to.query, ['source', 'sourceId', 'source_id'])
            const q = firstQueryString(to.query, ['q', 'title', 'name'])
            if (source) query.source = source
            if (q) query.q = q
            return { path: '/music/explore', query }
          },
          meta: { domain: 'music' as MediaKind },
        },
        {
          path: 'music/playlist/:id',
          name: 'music-playlist-detail',
          component: () => import('@/domains/music/views/PlaylistDetailView.vue'),
          meta: { domain: 'music' as MediaKind },
        },
        {
          path: 'music/item/:id',
          name: 'music-album-detail',
          component: () => import('@/domains/music/views/AlbumDetailView.vue'),
          meta: { domain: 'music' as MediaKind },
        },

        // 4. Video Domain (/video -> /video/library)
        {
          path: 'video',
          name: 'video-home',
          redirect: (to) => ({ path: '/video/library', query: to.query }),
          meta: { domain: 'video' as MediaKind },
        },
        {
          path: 'video/library',
          name: 'video-library',
          component: () => import('@/domains/video/views/CatalogView.vue'),
          beforeEnter: redirectNonLocalScopeToExplore('video'),
          meta: { domain: 'video' as MediaKind },
        },
        {
          path: 'video/explore',
          name: 'video-explore',
          component: () => import('@/views/DomainExploreView.vue'),
          meta: { domain: 'video' as MediaKind },
        },
        {
          path: 'video/search',
          name: 'video-search',
          component: () => import('@/views/DomainSearchView.vue'),
          meta: { domain: 'video' as MediaKind },
        },
        {
          path: 'video/history',
          name: 'video-history',
          redirect: '/video/settings/history',
          meta: { domain: 'video' as MediaKind },
        },
        {
          path: 'video/settings/:section?',
          name: 'video-settings',
          component: () => import('@/views/DomainSettingsView.vue'),
          meta: { domain: 'video' as MediaKind },
        },
        {
          path: 'video/item/online',
          name: 'video-online-detail',
          component: () => import('@/domains/video/views/OnlineVideoDetailView.vue'),
          meta: { domain: 'video' as MediaKind },
        },
        {
          path: 'video/item/:id',
          name: 'video-show-detail',
          component: () => import('@/domains/video/views/ShowDetailView.vue'),
          meta: { domain: 'video' as MediaKind },
        },

        // 5. Global System Settings (/settings & /settings/:section, entered via Sidebar)
        {
          path: 'settings',
          name: 'settings',
          component: () => import('@/views/SettingsView.vue'),
          beforeEnter: () => {
            if (
              typeof window !== 'undefined' &&
              typeof window.matchMedia === 'function' &&
              window.matchMedia(DESKTOP_SETTINGS_MEDIA_QUERY).matches
            ) {
              return { path: '/settings/appearance', replace: true }
            }
            return true
          },
        },
        {
          path: 'settings/:section(appearance|account|users|scraper|sync|about)',
          name: 'settings-section',
          component: () => import('@/views/SettingsView.vue'),
          beforeEnter: (to) => {
            const appClient = useAppClientStore()
            if (appClient.isStandaloneApp && to.params.section === 'account') {
              return { path: '/settings', replace: true }
            }
            if (!appClient.isStandaloneApp && to.params.section === 'sync') {
              return { path: '/settings', replace: true }
            }
            return true
          },
        },
        {
          path: 'settings/users/:userId',
          name: 'settings-user',
          component: () => import('@/views/SettingsView.vue'),
        },
        {
          path: 'settings/scraper/providers/:providerId',
          name: 'settings-scraper-provider',
          component: () => import('@/views/SettingsScraperProviderView.vue'),
        },
      ],
    },

    {
      path: '/:pathMatch(.*)*',
      redirect: '/',
    },
  ],
})

setUnauthorizedHandler(() => {
  const appClient = useAppClientStore()
  const auth = useAuthStore()
  auth.clearLocalSession()
  if (appClient.isStandaloneApp) {
    void appClient
      .fetchAutoSession()
      .then((session) => {
        auth.applySession(session)
      })
      .catch(() => {
        // ignore transient auto-session errors
      })
    return
  }
  if (
    router.currentRoute.value.name !== 'login' &&
    router.currentRoute.value.name !== 'setup'
  ) {
    void router.replace('/login')
  }
})

router.beforeEach(async (to) => {
  beginRouteNavigation()
  const auth = useAuthStore()
  const domainStore = useDomainStore()
  const themeStore = useThemeStore()
  const appClient = useAppClientStore()

  await appClient.bootstrap()

  if (appClient.isStandaloneApp) {
    try {
      await auth.bootstrap()
    } catch {
      // transient startup error; allow auto-session attempt below
    }

    if (!auth.isAuthenticated) {
      try {
        const session = await appClient.fetchAutoSession()
        auth.applySession(session)
        if (!auth.initialized) {
          await auth.bootstrap().catch(() => {})
        }
      } catch {
        if (!to.meta.public) {
          return { name: 'login' }
        }
      }
    }

    if (!appClient.onboardingCompleted) {
      if (to.name !== 'app-onboarding') {
        return { name: 'app-onboarding', replace: true }
      }
      return true
    }

    if (to.name === 'app-onboarding' || to.name === 'login' || to.name === 'setup') {
      return '/'
    }
  } else {
    try {
      await auth.bootstrap()
    } catch {
      if (!auth.isAuthenticated && !to.meta.public) {
        return { name: 'login' }
      }
    }

    if (auth.needsSetup) {
      if (to.name !== 'setup') return { name: 'setup' }
      return true
    }

    if (to.name === 'setup') {
      return auth.isAuthenticated ? '/' : { name: 'login' }
    }

    if (to.name === 'app-onboarding') {
      return '/'
    }

    if (!auth.isAuthenticated && !to.meta.public) {
      return { name: 'login' }
    }

    if (auth.isAuthenticated && to.name === 'login' && !to.query.pair) {
      return '/'
    }
  }

  if (to.name === 'root') {
    const preferred = themeStore.activeDomainPref ?? domainStore.activeDomain
    const target = resolvePreferredDomain(preferred, auth.enabledModules)
    return target ? { path: `/${target}/library`, replace: true } : { name: 'settings', replace: true }
  }

  if (to.name === 'settings' && to.query.tab === 'users') {
    return { path: '/settings/users', replace: true }
  }
  if ((to.name === 'settings-user' || (to.name === 'settings-section' && to.params.section === 'users')) &&
      (!auth.isAdmin || appClient.isStandaloneApp)) {
    return { name: 'settings', replace: true }
  }

  const isSettingsTarget =
    to.name === 'settings' ||
    to.name === 'settings-section' ||
    to.name === 'settings-user' ||
    to.name === 'settings-scraper-provider'
  const routeDomain = to.meta.domain as MediaKind | undefined
  if (routeDomain && !auth.hasModule(routeDomain)) {
    const fallback = resolvePreferredDomain(domainStore.activeDomain, auth.enabledModules)
    if (fallback && fallback !== routeDomain) {
      return `/${fallback}/library`
    }
    if (!fallback && !isSettingsTarget) {
      return { name: 'settings' }
    }
  }

  if (routeDomain) {
    await ensureDomainLocale(routeDomain)
  } else if (isSettingsTarget) {
    const domains = new Set<MediaKind>([
      'book',
      'comic',
      domainStore.activeDomain,
      ...auth.enabledModules,
    ])
    await Promise.all([...domains].map((d) => ensureDomainLocale(d)))
  }

  domainStore.syncFromPath(to.fullPath)
  if (auth.isAuthenticated && routeDomain) {
    themeStore.rememberActiveDomain(routeDomain)
  }

  return true
})

router.afterEach(() => {
  endRouteNavigation()
})

router.onError(() => {
  endRouteNavigation()
})
