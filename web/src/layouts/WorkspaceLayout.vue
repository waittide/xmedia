<script setup lang="ts">
import {
  computed,
  nextTick,
  onBeforeUnmount,
  onMounted,
  provide,
  ref,
  watch,
  type Component,
} from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import {
  LuArrowLeft,
  LuCompass,
  LuLibrary,
  LuListChecks,
  LuLogOut,
  LuMenu,
  LuMonitor,
  LuMoon,
  LuSettings,
  LuSun,
  LuUpload,
} from 'vue-icons-plus/lu'
import BackgroundTasksDrawer from '@/components/BackgroundTasksDrawer.vue'
import { MdBadge, MdIconButton, MdMenu, MdMenuItem } from '@/components/ui'
import {
  clearAllBrowseSessions,
  consumeShouldRestoreScroll,
  getLastWorkspaceRoute,
  getSavedRouteScroll,
  rememberLastWorkspaceRoute,
  saveRouteScroll,
} from '@/composables/useBrowseSessionCache'
import { useMediaFocus } from '@/composables/useMediaFocus'
import { useShowMusicBar } from '@/composables/useShowMusicBar'
import LyricsOverlay from '@/domains/music/components/LyricsOverlay.vue'
import PlayerBar from '@/domains/music/components/PlayerBar.vue'
import QueueDrawer from '@/domains/music/components/QueueDrawer.vue'
import { usePlayerStore } from '@/domains/music/player'
import { ensureDomainLocale } from '@/router'
import { useAppClientStore } from '@/stores/appServers'
import { useAuthStore } from '@/stores/auth'
import { useBackgroundDownloadTasks } from '@/stores/backgroundTasks'
import { useDomainStore } from '@/stores/domain'
import { useEventsStore } from '@/stores/events'
import { useThemeStore } from '@/stores/theme'
import { useUploadStore } from '@/stores/uploads'
import type { ThemeMode } from '@/theme/shadcn'
import type { MediaKind } from '@/types/api'
import { extractFilesFromDataTransfer } from '@/utils/fileDrop'
import NavigationBar, { type MobileDomainSubTab } from './NavigationBar.vue'
import NavigationDrawer from './NavigationDrawer.vue'
import NavigationRail, { type DomainNavTab } from './NavigationRail.vue'
import { WORKSPACE_TOP_BAR_ACTIONS_ID, WORKSPACE_TOP_BAR_HOST_KEY } from './topBarHost'

provide(WORKSPACE_TOP_BAR_HOST_KEY, true)

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const appClientStore = useAppClientStore()
const authStore = useAuthStore()
const domainStore = useDomainStore()
const eventsStore = useEventsStore()
const backgroundDownloads = useBackgroundDownloadTasks()
const playerStore = usePlayerStore()
const mediaFocus = useMediaFocus()
const themeStore = useThemeStore()
const uploadStore = useUploadStore()

const showMusicBar = useShowMusicBar()
const mobileDrawerOpen = ref(false)
const tasksDrawerOpen = ref(false)
const dragDepth = ref(0)
const mainScrollRef = ref<HTMLElement | null>(null)
const isContentScrolled = ref(false)

const compactViewportMedia =
  typeof window !== 'undefined' ? window.matchMedia('(max-width: 599.98px)') : null
const isCompactViewport = ref(compactViewportMedia ? compactViewportMedia.matches : false)
function onCompactViewportChange(ev: MediaQueryListEvent): void {
  isCompactViewport.value = ev.matches
  if (!ev.matches) {
    mobileDrawerOpen.value = false
  }
}

const subpageViewportMedia =
  typeof window !== 'undefined' ? window.matchMedia('(max-width: 839.98px)') : null
const isSubpageViewport = ref(subpageViewportMedia ? subpageViewportMedia.matches : false)
function onSubpageViewportChange(ev: MediaQueryListEvent): void {
  isSubpageViewport.value = ev.matches
}

watch(
  [() => authStore.isAuthenticated, () => authStore.user?.id],
  ([isAuth]) => {
    if (isAuth) {
      void backgroundDownloads.refreshAll()
    }
  },
  { immediate: true },
)

const activeScrollFullPath = ref(route.fullPath)
let restoringMainScroll = false
let cancelPendingScrollRestore: (() => void) | null = null

function stopPendingScrollRestore(): void {
  if (cancelPendingScrollRestore) {
    cancelPendingScrollRestore()
    cancelPendingScrollRestore = null
  }
  restoringMainScroll = false
}

function restoreMainScrollPosition(targetTop: number): void {
  stopPendingScrollRestore()
  const el = mainScrollRef.value
  if (!el) return
  if (targetTop <= 0) {
    el.scrollTop = 0
    isContentScrolled.value = false
    return
  }

  restoringMainScroll = true
  const applyTop = (): boolean => {
    const container = mainScrollRef.value
    if (!container) return true
    container.scrollTop = targetTop
    isContentScrolled.value = Math.max(0, container.scrollTop) > 4
    return Math.abs(container.scrollTop - targetTop) <= 2
  }

  if (applyTop()) {
    restoringMainScroll = false
    return
  }

  let resizeObserver: ResizeObserver | null = null
  let mutationObserver: MutationObserver | null = null
  let timeoutId: ReturnType<typeof setTimeout> | null = null

  const cleanup = (): void => {
    resizeObserver?.disconnect()
    resizeObserver = null
    mutationObserver?.disconnect()
    mutationObserver = null
    if (timeoutId !== null) {
      clearTimeout(timeoutId)
      timeoutId = null
    }
    el.removeEventListener('wheel', onUserInterrupt)
    el.removeEventListener('touchstart', onUserInterrupt)
    el.removeEventListener('pointerdown', onUserInterrupt)
    if (cancelPendingScrollRestore === cleanup) {
      cancelPendingScrollRestore = null
    }
    restoringMainScroll = false
  }

  const onUserInterrupt = (): void => {
    cleanup()
    if (mainScrollRef.value) {
      saveRouteScroll(activeScrollFullPath.value, mainScrollRef.value.scrollTop)
    }
  }

  const tryApplyAndFinish = (): void => {
    if (applyTop()) {
      cleanup()
    }
  }

  cancelPendingScrollRestore = cleanup
  el.addEventListener('wheel', onUserInterrupt, { passive: true })
  el.addEventListener('touchstart', onUserInterrupt, { passive: true })
  el.addEventListener('pointerdown', onUserInterrupt, { passive: true })

  if (typeof ResizeObserver !== 'undefined') {
    resizeObserver = new ResizeObserver(() => {
      tryApplyAndFinish()
    })
    resizeObserver.observe(el)
    if (el.firstElementChild) {
      resizeObserver.observe(el.firstElementChild)
    }
  }

  if (typeof MutationObserver !== 'undefined') {
    mutationObserver = new MutationObserver(() => {
      if (resizeObserver && el.firstElementChild) {
        resizeObserver.observe(el.firstElementChild)
      }
      tryApplyAndFinish()
    })
    mutationObserver.observe(el, { childList: true, subtree: false })
  }

  void nextTick(() => {
    tryApplyAndFinish()
  })

  timeoutId = setTimeout(() => {
    tryApplyAndFinish()
    cleanup()
  }, 1500)
}

function syncScrollForRoute(
  nextFullPath: string,
  prevFullPath: string | null,
  prevQuery?: Record<string, unknown>,
): void {
  const shouldRestore = consumeShouldRestoreScroll(nextFullPath, prevFullPath)
  activeScrollFullPath.value = nextFullPath
  rememberLastWorkspaceRoute(nextFullPath)

  if (shouldRestore) {
    restoreMainScrollPosition(getSavedRouteScroll(nextFullPath))
    return
  }

  stopPendingScrollRestore()
  const prevPath = prevFullPath ? (prevFullPath.split('?')[0] ?? prevFullPath) : null
  const nextPath = nextFullPath.split('?')[0] ?? nextFullPath
  const structuralQueryChanged =
    prevQuery !== undefined &&
    (route.query.page !== prevQuery.page ||
      route.query.tab !== prevQuery.tab ||
      route.query.view !== prevQuery.view ||
      route.query.scope !== prevQuery.scope ||
      route.query.collection !== prevQuery.collection)

  if (prevPath === null || nextPath !== prevPath || structuralQueryChanged) {
    if (mainScrollRef.value) {
      mainScrollRef.value.scrollTop = 0
      isContentScrolled.value = false
    }
  }
}

watch(
  () => route.fullPath,
  (nextFullPath, prevFullPath) => {
    let parsedPrevQuery: Record<string, unknown> | undefined
    if (prevFullPath && prevFullPath.includes('?')) {
      const qs = prevFullPath.slice(prevFullPath.indexOf('?') + 1).split('#')[0] ?? ''
      parsedPrevQuery = Object.fromEntries(new URLSearchParams(qs).entries())
    } else if (prevFullPath) {
      parsedPrevQuery = {}
    }
    syncScrollForRoute(nextFullPath, prevFullPath ?? null, parsedPrevQuery)
  },
)

function onMainScroll(ev: Event): void {
  const el = ev.target as HTMLElement | null
  if (!el) return
  const top = Math.max(0, el.scrollTop)
  isContentScrolled.value = top > 4
  if (!restoringMainScroll) {
    saveRouteScroll(activeScrollFullPath.value, top)
  }
}

const isSettingsRoute = computed(() => route.path.startsWith('/settings'))

const domainTabs = computed<DomainNavTab[]>(() => {
  const all: DomainNavTab[] = [
    { kind: 'book', label: t('app.domains.book') },
    { kind: 'comic', label: t('app.domains.comic') },
    { kind: 'music', label: t('app.domains.music') },
    { kind: 'video', label: t('app.domains.video') },
  ]
  return all.filter((item) => authStore.hasModule(item.kind))
})

const domainSubTabs = computed<MobileDomainSubTab[]>(() => {
  const d = domainStore.activeDomain
  const inDomain = !isSettingsRoute.value

  const isExplore =
    inDomain &&
    (route.path.startsWith(`/${d}/explore`) || route.path.startsWith(`/${d}/item/online`))
  const isDomainSettings =
    inDomain && (route.path === `/${d}/history` || route.path.startsWith(`/${d}/settings`))
  const isLibrary =
    inDomain &&
    !isExplore &&
    !isDomainSettings &&
    (route.path === `/${d}` ||
      route.path.startsWith(`/${d}/library`) ||
      route.path.startsWith(`/${d}/item/`))

  return [
    {
      key: 'library',
      label: t('nav.library'),
      icon: LuLibrary,
      active: isLibrary,
      to: `/${d}/library`,
    },
    {
      key: 'explore',
      label: t('nav.explore'),
      icon: LuCompass,
      active: isExplore,
      to: `/${d}/explore`,
    },
    {
      key: 'settings',
      label: t('nav.domainSettings'),
      icon: LuSettings,
      active: isDomainSettings,
      to: `/${d}/settings`,
    },
  ]
})

function resolveSettingsSectionLabel(section: string, d: MediaKind): string {
  switch (section) {
    case 'reading':
    case 'preferences':
      return t('settings.navDomainAppearance')
    case 'cache':
      return d === 'book' ? t('settings.navDomainCache') : ''
    case 'history':
      return t('settings.navDomainHistory')
    case 'sources':
      return t('settings.navDomainPlugins')
    case 'remote':
      return t('settings.navDomainRemote')
    case 'protocols':
      return t('settings.navDomainProtocols')
    case 'libraries':
      return t('settings.navDomainLocalLibs')
    case 'appearance':
      return t('settings.navAppearance')
    case 'account':
      return t('settings.navAccountSecurity')
    case 'about':
      return t('settings.navAbout')
    default:
      return ''
  }
}

const activeSettingsSubpage = computed<{ title: string; backTo: string } | null>(() => {
  const d = domainStore.activeDomain

  if (route.path === `/${d}/history`) {
    return {
      title: t(`history.domainTitle.${d}`),
      backTo: `/${d}/settings`,
    }
  }

  if (route.path.startsWith(`/${d}/settings`)) {
    const paramSection = typeof route.params.section === 'string' ? route.params.section.trim() : ''
    const queryTab = typeof route.query.tab === 'string' ? route.query.tab.trim() : ''
    const queryKind = typeof route.query.kind === 'string' ? route.query.kind.trim() : ''
    const resolved =
      paramSection ||
      (queryKind === 'remote' ? 'remote' : queryTab === 'domain-libraries' ? 'libraries' : queryTab)
    const label = resolveSettingsSectionLabel(resolved, d)
    if (label) {
      return {
        title: label,
        backTo: `/${d}/settings`,
      }
    }
  }

  if (route.path.startsWith('/settings/')) {
    const paramSection = typeof route.params.section === 'string' ? route.params.section.trim() : ''
    const label = resolveSettingsSectionLabel(paramSection, d)
    if (label) {
      return {
        title: label,
        backTo: '/settings',
      }
    }
  }

  return null
})

const topBarTitle = computed(() => {
  const d = domainStore.activeDomain
  if (isSubpageViewport.value && activeSettingsSubpage.value) {
    return activeSettingsSubpage.value.title
  }
  if (isSettingsRoute.value) return t('settings.title')
  if (isCompactViewport.value) {
    if (route.path.startsWith(`/${d}/explore`)) {
      return t('nav.explore')
    }
    if (route.path.startsWith(`/${d}/settings`)) {
      return t(`settings.domainSettingsTitle.${d}`)
    }
  }
  return t(`app.domains.${d}`)
})

async function switchDomain(kind: MediaKind): Promise<void> {
  const alreadyInDomain =
    !isSettingsRoute.value && domainStore.activeDomain === kind && route.meta.domain === kind
  const target = alreadyInDomain ? `/${kind}/library` : domainStore.getLastRoute(kind)
  await ensureDomainLocale(kind)
  domainStore.setActiveDomain(kind)
  themeStore.rememberActiveDomain(kind)
  await router.push(target)
}

function navigateTab(tab: MobileDomainSubTab): void {
  void router.push(tab.to)
}

function onDragEnter(ev: DragEvent): void {
  if (!authStore.isAdmin) return
  if (!ev.dataTransfer?.types.includes('Files')) return
  dragDepth.value += 1
}

function onDragLeave(): void {
  dragDepth.value = Math.max(0, dragDepth.value - 1)
}

async function onDropFiles(ev: DragEvent): Promise<void> {
  dragDepth.value = 0
  if (!authStore.isAdmin || !ev.dataTransfer) return
  const { files, fromDirectory } = await extractFilesFromDataTransfer(ev.dataTransfer)
  if (files.length > 0 || fromDirectory) {
    uploadStore.enqueueFiles(files, { fromDirectory })
  }
}

const globalActiveTaskCount = computed(() => {
  const activeScans = eventsStore.scanTaskList.filter((sc) => sc.status === 'running').length
  const activeUploads = uploadStore.tasks.filter(
    (task) => task.status === 'queued' || task.status === 'uploading',
  ).length
  return activeScans + activeUploads + backgroundDownloads.activeCount.value
})

const globalFailedTaskCount = computed(() => {
  const failedScans = eventsStore.scanTaskList.filter((sc) => sc.status === 'failed').length
  return failedScans + uploadStore.failedCount + backgroundDownloads.failedCount.value
})

const globalTotalTaskCount = computed(
  () =>
    eventsStore.scanTaskList.length +
    uploadStore.tasks.length +
    backgroundDownloads.totalCount.value,
)

function openTasksDrawer(): void {
  tasksDrawerOpen.value = true
  if (authStore.isAuthenticated) {
    void backgroundDownloads.refreshAll()
  }
}

const themeModeOptions = computed<Array<{ value: ThemeMode; label: string; icon: Component }>>(
  () => [
    { value: 'system', label: t('theme.system'), icon: LuMonitor },
    { value: 'light', label: t('theme.light'), icon: LuSun },
    { value: 'dark', label: t('theme.dark'), icon: LuMoon },
  ],
)

const userInitials = computed(() => {
  const label = authStore.user?.display_name || authStore.user?.username || 'U'
  return label.slice(0, 1).toUpperCase()
})

const accountButtonLabel = computed(
  () => authStore.user?.display_name || authStore.user?.username || t('settings.navAccount'),
)

async function handleSignOut(): Promise<void> {
  tasksDrawerOpen.value = false
  clearAllBrowseSessions()
  mediaFocus.pauseAll()
  playerStore.pause()
  eventsStore.disconnect()
  await authStore.logout()
  await router.replace('/login')
}

onMounted(() => {
  compactViewportMedia?.addEventListener('change', onCompactViewportChange)
  subpageViewportMedia?.addEventListener('change', onSubpageViewportChange)
  const prevWorkspaceFullPath = getLastWorkspaceRoute()
  syncScrollForRoute(route.fullPath, prevWorkspaceFullPath)
})

onBeforeUnmount(() => {
  stopPendingScrollRestore()
  compactViewportMedia?.removeEventListener('change', onCompactViewportChange)
  subpageViewportMedia?.removeEventListener('change', onSubpageViewportChange)
})
</script>

<template>
  <div
    data-workspace-shell
    :data-has-player="showMusicBar ? '1' : '0'"
    class="relative grid h-screen w-screen grid-cols-1 grid-rows-[auto_minmax(0,1fr)_auto_auto] overflow-hidden bg-surface text-on-surface supports-[height:100dvh]:h-dvh sm:grid-cols-[auto_minmax(0,1fr)] sm:grid-rows-[auto_minmax(0,1fr)_auto]"
    @dragenter.prevent="onDragEnter"
    @dragover.prevent
    @dragleave.prevent="onDragLeave"
    @drop.prevent="onDropFiles"
  >
    <!-- Full-Window Drag & Drop Upload Overlay -->
    <div
      v-if="dragDepth > 0"
      class="pointer-events-none fixed inset-3 z-[var(--z-modal)] flex flex-col items-center justify-center rounded-corner-xl border-2 border-dashed border-primary bg-surface-container-high/95"
    >
      <div
        class="mb-3 flex h-14 w-14 items-center justify-center rounded-corner-lg bg-primary-container text-on-primary-container"
      >
        <LuUpload class="h-7 w-7" aria-hidden="true" />
      </div>
      <p class="text-title-medium text-on-surface">
        {{ t('transfers.dropOverlayTitle') }}
      </p>
      <p class="text-body-small mt-1 px-4 text-center text-on-surface-variant">
        {{ t('transfers.dropOverlayHint') }}
      </p>
    </div>

    <!-- Medium / Expanded (>=600px): MD3 Navigation Rail (Col 1, spans all rows) -->
    <NavigationRail
      class="sm:col-start-1 sm:row-span-3"
      :domain-tabs="domainTabs"
      :active-domain="domainStore.activeDomain"
      :is-settings-route="isSettingsRoute"
      @switch-domain="switchDomain"
      @open-settings="router.push('/settings')"
    />

    <!-- Top Region: Single Unified MD3 Top App Bar (Inline sub-nav on >=600px + Page Action Host) -->
    <div
      class="safe-pt safe-px col-start-1 row-start-1 z-20 shrink-0 transition-colors duration-150 ease-standard select-none sm:col-start-2 sm:pl-0"
      :class="isContentScrolled ? 'bg-surface-container' : 'bg-surface'"
    >
      <header class="flex h-14 items-center justify-between gap-2 px-4 sm:h-15 md:px-6 lg:px-8">
        <div class="flex min-w-0 flex-1 items-center gap-1.5 sm:gap-3">
          <MdIconButton
            v-if="activeSettingsSubpage"
            class="-ml-2 md:hidden"
            :icon="LuArrowLeft"
            :aria-label="t('common.back')"
            @click="router.push(activeSettingsSubpage.backTo)"
          />
          <MdIconButton
            v-else-if="domainTabs.length > 0"
            data-mobile-drawer-trigger
            class="-ml-2 sm:hidden"
            :icon="LuMenu"
            :aria-label="t('nav.expandSidebar')"
            @click="mobileDrawerOpen = true"
          />
          <h1 class="text-title-large shrink-0 truncate text-on-surface">
            {{ topBarTitle }}
          </h1>

          <!-- Desktop (>=600px) Inline Domain Sub-Navigation Pills -->
          <nav
            v-if="!isSettingsRoute && domainSubTabs.length > 0 && !(isSubpageViewport && activeSettingsSubpage)"
            :aria-label="t('nav.navigation')"
            class="no-scrollbar ml-1 hidden items-center gap-0.5 overflow-x-auto rounded-corner-full bg-surface-container-low p-1 sm:inline-flex"
          >
            <button
              v-for="tab in domainSubTabs"
              :key="tab.key"
              type="button"
              :data-nav="!isCompactViewport ? tab.key : undefined"
              :aria-label="tab.label"
              :title="!themeStore.showNavLabels ? tab.label : undefined"
              :aria-current="tab.active ? 'page' : undefined"
              class="md-state text-label-large inline-flex h-8 shrink-0 cursor-pointer items-center justify-center gap-1.5 rounded-corner-full whitespace-nowrap transition-colors duration-150 ease-standard"
              :class="[
                themeStore.showNavLabels ? 'px-3.5' : 'px-2.5',
                tab.active
                  ? 'bg-secondary-container font-medium text-on-secondary-container'
                  : 'text-on-surface-variant hover:text-on-surface',
              ]"
              @click="navigateTab(tab)"
            >
              <component :is="tab.icon" class="h-4 w-4 shrink-0" aria-hidden="true" />
              <span v-if="themeStore.showNavLabels">{{ tab.label }}</span>
            </button>
          </nav>
        </div>

        <!-- Right Actions: Page-Contributed Actions + Account Panel -->
        <div class="flex min-w-0 shrink-0 items-center gap-1 sm:gap-1.5">
          <div
            :id="WORKSPACE_TOP_BAR_ACTIONS_ID"
            class="flex min-w-0 items-center gap-0.5 sm:gap-1.5"
          />

          <!-- Global Background Tasks Indicator (visible across Web Desktop, Standalone App, and Mobile) -->
          <span
            v-if="globalTotalTaskCount > 0"
            class="relative inline-flex"
          >
            <MdIconButton
              size="sm"
              variant="standard"
              :icon="LuListChecks"
              :aria-label="t('transfers.openTasks')"
              :tooltip="t('transfers.openTasks')"
              @click="openTasksDrawer"
            />
            <MdBadge
              v-if="globalActiveTaskCount > 0"
              :value="globalActiveTaskCount"
              :max="99"
              tone="primary"
              class="pointer-events-none absolute -top-0.5 -right-0.5"
            />
            <MdBadge
              v-else-if="globalFailedTaskCount > 0"
              dot
              tone="error"
              class="pointer-events-none absolute top-0.5 right-0.5"
            />
          </span>

          <!-- Web Desktop (>=600px) User Account Menu (omitted in Standalone App & Mobile) -->
          <div
            v-if="!appClientStore.isStandaloneApp"
            class="hidden sm:inline-flex"
          >
            <MdMenu
              placement="bottom-end"
              :min-width="284"
              :max-width="320"
              :aria-label="accountButtonLabel"
            >
              <template #trigger="{ toggle, triggerAttrs }">
                <button
                  type="button"
                  v-bind="triggerAttrs"
                  data-account-menu
                  :aria-label="accountButtonLabel"
                  class="md-state md-touch-target text-label-large relative ml-0.5 inline-flex h-10 w-10 cursor-pointer items-center justify-center rounded-corner-full bg-primary-container text-on-primary-container"
                  @click="toggle"
                >
                  {{ userInitials }}
                  <MdBadge
                    v-if="globalActiveTaskCount > 0"
                    :value="globalActiveTaskCount"
                    :max="99"
                    tone="primary"
                    class="pointer-events-none absolute -top-0.5 -right-0.5"
                  />
                  <MdBadge
                    v-else-if="globalFailedTaskCount > 0"
                    dot
                    tone="error"
                    class="pointer-events-none absolute top-0.5 right-0.5"
                  />
                </button>
              </template>

              <template #default>
                <div class="px-2.5 pt-1.5 pb-2">
                  <p class="text-title-small truncate text-on-surface">
                    {{ authStore.user?.display_name || authStore.user?.username }}
                  </p>
                  <p class="text-body-small truncate text-on-surface-variant">
                    @{{ authStore.user?.username }} ·
                    {{ authStore.isAdmin ? t('auth.roleAdmin') : t('auth.roleMember') }}
                  </p>
                </div>

                <!-- Compact 3-state Theme Mode Switcher -->
                <div class="px-2 pb-2">
                  <div
                    role="radiogroup"
                    :aria-label="t('theme.modeTitle')"
                    class="grid grid-cols-[minmax(0,1.25fr)_minmax(0,1fr)_minmax(0,1fr)] gap-1 rounded-corner-full bg-surface-container-high p-1"
                  >
                    <button
                      v-for="opt in themeModeOptions"
                      :key="opt.value"
                      type="button"
                      role="radio"
                      :aria-checked="themeStore.themeMode === opt.value"
                      :title="opt.label"
                      class="md-state text-label-small flex cursor-pointer items-center justify-center gap-1 rounded-corner-full px-1.5 py-1.5 whitespace-nowrap"
                      :class="
                        themeStore.themeMode === opt.value
                          ? 'bg-secondary-container text-on-secondary-container'
                          : 'text-on-surface-variant hover:text-on-surface'
                      "
                      @click="themeStore.setThemeMode(opt.value)"
                    >
                      <component :is="opt.icon" class="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                      <span>{{ opt.label }}</span>
                    </button>
                  </div>
                </div>

                <hr class="mx-1.5 my-1.5 border-outline-variant/50" />

                <MdMenuItem
                  :icon="LuListChecks"
                  :label="t('transfers.openTasks')"
                  :trailing-text="globalActiveTaskCount > 0 ? String(globalActiveTaskCount) : ''"
                  @select="openTasksDrawer"
                />

                <MdMenuItem
                  :icon="LuSettings"
                  :label="t('nav.settings')"
                  to="/settings"
                />

                <MdMenuItem
                  :icon="LuLogOut"
                  :label="t('auth.signOut')"
                  destructive
                  @select="handleSignOut"
                />
              </template>
            </MdMenu>
          </div>
        </div>
      </header>
    </div>

    <!-- Main Scrollable Route Viewport -->
    <main
      ref="mainScrollRef"
      class="col-start-1 row-start-2 min-h-0 min-w-0 overflow-y-auto overscroll-y-none bg-surface sm:col-start-2"
      @scroll.passive="onMainScroll"
    >
      <RouterView v-slot="{ Component }">
        <component :is="Component" />
      </RouterView>
    </main>

    <!-- Grid-Flow Global Player Bar (never fixed, never overlaps Nav Bar or main) -->
    <div
      v-if="showMusicBar"
      class="col-start-1 row-start-3 min-w-0 sm:col-start-2 sm:pb-[var(--safe-area-bottom)]"
    >
      <PlayerBar />
    </div>

    <!-- Compact (<600px): MD3 Bottom Navigation Bar (Domain Sub-Tabs, omitted on Global Settings) -->
    <NavigationBar
      v-if="!isSettingsRoute"
      class="col-start-1 row-start-4"
      :tabs="domainSubTabs"
      :bind-data-nav="isCompactViewport"
      @navigate="navigateTab"
    />

    <!-- Player Side Sheets & Fullscreen Lyrics Overlay -->
    <template v-if="showMusicBar">
      <QueueDrawer />
      <LyricsOverlay />
    </template>

    <!-- Compact (<600px): MD3 Modal Navigation Drawer (Domain Switcher + Global Settings) -->
    <NavigationDrawer
      :open="mobileDrawerOpen"
      :domain-tabs="domainTabs"
      :active-domain="domainStore.activeDomain"
      :is-settings-route="isSettingsRoute"
      :active-task-count="globalActiveTaskCount"
      :failed-task-count="globalFailedTaskCount"
      @close="mobileDrawerOpen = false"
      @switch-domain="switchDomain"
      @open-settings="router.push('/settings')"
      @open-tasks="openTasksDrawer"
    />

    <!-- Global Background Tasks Sheet -->
    <BackgroundTasksDrawer
      :open="tasksDrawerOpen"
      @close="tasksDrawerOpen = false"
    />
  </div>
</template>
