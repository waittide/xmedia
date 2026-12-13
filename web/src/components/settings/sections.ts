import type { Component } from 'vue'
import type {
  LocationQuery,
  RouteLocationNormalizedLoaded,
  RouteLocationRaw,
  Router,
} from 'vue-router'
import {
  LuBookOpen,
  LuClapperboard,
  LuDisc3,
  LuInfo,
  LuKeyRound,
  LuLayers,
  LuPalette,
  LuRefreshCw,
  LuSparkles,
  LuUsers,
} from 'vue-icons-plus/lu'
import { isMediaKind, libraryRoute, type LibraryRouteParams } from '@/sources'
import type { MediaKind } from '@/types/api'

export type SettingsSection = 'appearance' | 'account' | 'users' | 'scraper' | 'sync' | 'about'

export interface SettingsSectionDef {
  id: SettingsSection
  labelKey: string
  summaryKey: string
  icon: Component
  adminOnly?: boolean
  /** `data-settings-tab` attribute value */
  testId: string
}

export const SETTINGS_SECTIONS: readonly SettingsSectionDef[] = [
  {
    id: 'appearance',
    labelKey: 'settings.navAppearance',
    summaryKey: 'settings.summaryAppearance',
    icon: LuPalette,
    testId: 'appearance',
  },
  {
    id: 'account',
    labelKey: 'settings.navAccountSecurity',
    summaryKey: 'settings.summaryAccount',
    icon: LuKeyRound,
    testId: 'account',
  },
  {
    id: 'users',
    labelKey: 'settings.navUsers',
    summaryKey: 'settings.summaryUsers',
    icon: LuUsers,
    adminOnly: true,
    testId: 'users',
  },
  {
    id: 'scraper',
    labelKey: 'scraper.navTitle',
    summaryKey: 'scraper.navSummary',
    icon: LuSparkles,
    adminOnly: true,
    testId: 'scraper',
  },
  {
    id: 'sync',
    labelKey: 'settings.navSync',
    summaryKey: 'settings.summarySync',
    icon: LuRefreshCw,
    testId: 'sync',
  },
  {
    id: 'about',
    labelKey: 'settings.navAbout',
    summaryKey: 'settings.summaryAbout',
    icon: LuInfo,
    testId: 'about',
  },
]

export function resolveLibraryRoute(
  _router: Router,
  domain: MediaKind,
  params?: LibraryRouteParams,
): RouteLocationRaw {
  return libraryRoute(domain, params)
}

export const DOMAIN_ICONS: Record<MediaKind, Component> = {
  book: LuBookOpen,
  comic: LuLayers,
  music: LuDisc3,
  video: LuClapperboard,
}

const SECTION_SET = new Set<string>(SETTINGS_SECTIONS.map((s) => s.id))

export function isSettingsSection(value: unknown): value is SettingsSection {
  return typeof value === 'string' && SECTION_SET.has(value)
}

export function readSingleQuery(query: LocationQuery, key: string): string {
  const raw = query[key]
  if (typeof raw === 'string') return raw.trim()
  if (Array.isArray(raw)) {
    const first = raw.find((v): v is string => typeof v === 'string' && v.trim().length > 0)
    return first ? first.trim() : ''
  }
  return ''
}

export function hasExplicitSectionInRoute(route: RouteLocationNormalizedLoaded): boolean {
  const paramSection = typeof route.params.section === 'string' ? route.params.section : ''
  if (route.name === 'settings-user' || isSettingsSection(paramSection)) return true
  const rawTab = readSingleQuery(route.query, 'tab')
  return rawTab.length > 0
}

export function resolveSectionFromRoute(
  route: RouteLocationNormalizedLoaded,
): SettingsSection {
  const paramSection = typeof route.params.section === 'string' ? route.params.section : ''
  if (route.name === 'settings-user') return 'users'
  if (isSettingsSection(paramSection)) {
    return paramSection
  }

  const rawTab = readSingleQuery(route.query, 'tab')
  if (
    rawTab === 'general' ||
    rawTab === 'about' ||
    rawTab === 'protocols' ||
    rawTab === 'opds'
  ) {
    return 'about'
  }
  if (rawTab === 'users') return 'users'
  if (rawTab === 'account' || rawTab === 'profile') {
    return 'account'
  }
  return 'appearance'
}

export function resolveDomainFromQuery(
  route: RouteLocationNormalizedLoaded,
  enabledModules: MediaKind[],
  fallbackDomain: MediaKind,
): MediaKind {
  const rawDomain = readSingleQuery(route.query, 'domain')
  if (isMediaKind(rawDomain) && enabledModules.includes(rawDomain)) {
    return rawDomain
  }
  if (enabledModules.includes(fallbackDomain)) {
    return fallbackDomain
  }
  return enabledModules[0] ?? 'book'
}
