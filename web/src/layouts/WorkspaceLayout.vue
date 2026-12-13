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
  LuSearch,
  LuSettings,
  LuSun,
  LuUpload,
} from 'vue-icons-plus/lu'
import BackgroundTasksDrawer from '@/components/BackgroundTasksDrawer.vue'
import GlobalSearchDialog from '@/components/GlobalSearchDialog.vue'
import {
  Badge,
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui'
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
import { clearAllSwr } from '@/composables/useSwrCache'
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
const globalSearchOpen = ref(false)

function handleGlobalKeydown(ev: KeyboardEvent): void {
  if ((ev.ctrlKey || ev.metaKey) && ev.key.toLowerCase() === 'k') {
    ev.preventDefault()
    globalSearchOpen.value = !globalSearchOpen.value
  }
}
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
    { kind: 'video', label: t('app.domains.video') },
    { kind: 'music', label: t('app.domains.music') },
  ]
  return all.filter((item) => authStore.hasModule(item.kind))
})

const domainSubTabs = computed<MobileDomainSubTab[]>(() => {
  const d = domainStore.activeDomain
  const inDomain = !isSettingsRoute.value

  const isSearch = route.path === `/${d}/search`
  const isExplore =
    inDomain &&
    (route.path.startsWith(`/${d}/explore`) ||
      route.path.startsWith(`/${d}/item/online`) ||
      (isSearch && window.history.state?.back?.startsWith(`/${d}/explore`)))
  const isDomainSettings =
    inDomain && (route.path === `/${d}/history` || route.path.startsWith(`/${d}/settings`))
  const isLibrary =
    inDomain &&
    !isExplore &&
    !isDomainSettings &&
    (isSearch ||
      route.path === `/${d}` ||
      route.path.startsWith(`/${d}/library`) ||
      route.path.startsWith(`/${d}/playlist/`) ||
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
    case 'store':
      return t('settings.navDomainStore')
    case 'repositories':
    case 'remote':
      return t('settings.navDomainRepositories')
    case 'protocols':
      return t('settings.navDomainProtocols')
    case 'libraries':
      return t('settings.navDomainLocalLibs')
    case 'appearance':
      return t('settings.navAppearance')
    case 'users':
      return t('settings.navUsers')
    case 'account':
      return t('settings.navAccountSecurity')
    case 'scraper':
      return t('scraper.navTitle')
    case 'sync':
      return t('settings.navSync')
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
      (queryKind === 'remote' || queryKind === 'repositories'
        ? 'repositories'
        : queryTab === 'domain-libraries'
          ? 'libraries'
          : queryTab)
    const label = resolveSettingsSectionLabel(resolved, d)
    if (label) {
      return {
        title: label,
        backTo: `/${d}/settings`,
      }
    }
  }

  if (route.name === 'settings-user') {
    return {
      title: route.params.userId === 'new' ? t('admin.createUserTitle') : t('settings.navUsers'),
      backTo: '/settings/users',
    }
  }

  if (route.path.startsWith('/settings/scraper/providers/')) {
    return {
      title: t('scraper.providerSettingsBtn'),
      backTo: '/settings/scraper?tab=settings',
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

function returnToSettings(path: string): void {
  if (window.history.state?.back === path) router.back()
  else void router.replace(path)
}

function returnFromSearch(): void {
  if (window.history.state?.back) router.back()
  else void router.replace(`/${domainStore.activeDomain}/library`)
}

const topBarTitle = computed(() => {
  const d = domainStore.activeDomain
  if (isSubpageViewport.value && activeSettingsSubpage.value) {
    return activeSettingsSubpage.value.title
  }
  if (isSettingsRoute.value) return t('settings.title')
  if (route.path === `/${d}/search`) return t('unifiedSearch.title')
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

async function handleDrawerSwitchDomain(kind: MediaKind): Promise<void> {
  await switchDomain(kind)
  mobileDrawerOpen.value = false
}

async function handleDrawerOpenSettings(): Promise<void> {
  await router.push('/settings')
  mobileDrawerOpen.value = false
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
  clearAllSwr()
  mediaFocus.pauseAll()
  playerStore.pause()
  eventsStore.disconnect()
  await authStore.logout()
  await router.replace('/login')
}

onMounted(() => {
  window.addEventListener('keydown', handleGlobalKeydown)
  compactViewportMedia?.addEventListener('change', onCompactViewportChange)
  subpageViewportMedia?.addEventListener('change', onSubpageViewportChange)
  const prevWorkspaceFullPath = getLastWorkspaceRoute()
  syncScrollForRoute(route.fullPath, prevWorkspaceFullPath)
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', handleGlobalKeydown)
  stopPendingScrollRestore()
  compactViewportMedia?.removeEventListener('change', onCompactViewportChange)
  subpageViewportMedia?.removeEventListener('change', onSubpageViewportChange)
})
</script>

<template>
  <div
    data-workspace-shell
    :data-has-player="showMusicBar ? '1' : '0'"
    class="relative grid h-screen w-screen grid-cols-1 grid-rows-[auto_minmax(0,1fr)_auto_auto] overflow-hidden bg-background text-foreground supports-[height:100dvh]:h-dvh sm:grid-cols-[auto_minmax(0,1fr)] sm:grid-rows-[auto_minmax(0,1fr)_auto]"
    @dragenter.prevent="onDragEnter"
    @dragover.prevent
    @dragleave.prevent="onDragLeave"
    @drop.prevent="onDropFiles"
  >
    <!-- Full-Window Drag & Drop Upload Overlay -->
    <div
      v-if="dragDepth > 0"
      class="pointer-events-none fixed inset-3 z-[var(--z-modal)] flex flex-col items-center justify-center rounded-xl border-2 border-dashed border-primary bg-background/95 backdrop-blur-xs"
    >
      <div class="mb-3 flex size-12 items-center justify-center rounded-lg border border-border bg-muted text-foreground">
        <LuUpload class="size-6" aria-hidden="true" />
      </div>
      <p class="text-base font-semibold text-foreground">
        {{ t('transfers.dropOverlayTitle') }}
      </p>
      <p class="mt-1 px-4 text-center text-xs text-muted-foreground">
        {{ t('transfers.dropOverlayHint') }}
      </p>
    </div>

    <!-- Desktop (>=600px): Classic shadcn Collapsible Sidebar -->
    <NavigationRail
      class="sm:col-start-1 sm:row-span-3"
      :domain-tabs="domainTabs"
      :active-domain="domainStore.activeDomain"
      :domain-sub-tabs="domainSubTabs"
      :is-settings-route="isSettingsRoute"
      :bind-data-nav="!isCompactViewport"
      @switch-domain="switchDomain"
      @navigate-sub-tab="navigateTab"
      @open-settings="router.push('/settings')"
    />

    <!-- Top Site Header (Clean shadcn 1px bottom border) -->
    <div
      class="safe-pt safe-px col-start-1 row-start-1 z-20 shrink-0 border-b border-border bg-background/95 backdrop-blur-xs select-none sm:col-start-2 sm:pl-0"
      :class="isContentScrolled ? 'shadow-2xs' : ''"
    >
      <header class="flex h-14 items-center justify-between gap-1 px-3 sm:gap-2 sm:px-4 md:px-6">
        <div class="flex min-w-0 flex-1 items-center gap-1 sm:gap-2">
          <Button
            v-if="activeSettingsSubpage"
            variant="ghost"
            size="icon-sm"
            class="-ml-1.5 size-10 sm:size-8 md:hidden"
            :aria-label="t('common.back')"
            @click="returnToSettings(activeSettingsSubpage.backTo)"
          >
            <LuArrowLeft class="size-4" aria-hidden="true" />
          </Button>
          <Button
            v-else-if="route.path === `/${domainStore.activeDomain}/search`"
            variant="ghost"
            size="icon"
            class="-ml-1.5 size-10 sm:size-9"
            :aria-label="t('common.back')"
            @click="returnFromSearch"
          >
            <LuArrowLeft class="size-5" aria-hidden="true" />
          </Button>
          <Button
            v-else-if="domainTabs.length > 0"
            data-mobile-drawer-trigger
            variant="ghost"
            size="icon-sm"
            class="-ml-1.5 size-10 sm:hidden"
            :aria-label="t('nav.expandSidebar')"
            @click="mobileDrawerOpen = true"
          >
            <LuMenu class="size-5" aria-hidden="true" />
          </Button>
          <h1 class="truncate text-base font-semibold tracking-tight text-foreground">
            {{ topBarTitle }}
          </h1>
        </div>

        <!-- Right Header Controls: ⌘K Search + Page Actions + Tasks + Account -->
        <div class="flex min-w-0 shrink-0 items-center gap-1 sm:gap-1.5">
          <button
            type="button"
            class="hidden h-8 w-44 cursor-pointer items-center justify-between gap-2 rounded-md border border-input bg-muted/40 px-2.5 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground md:inline-flex lg:w-52"
            :aria-label="t('common.search')"
            @click="globalSearchOpen = true"
          >
            <span class="flex items-center gap-1.5 truncate">
              <LuSearch class="size-3.5 shrink-0" aria-hidden="true" />
              <span class="truncate">{{ t('common.search') }}…</span>
            </span>
            <kbd class="rounded border border-border bg-background px-1 py-0.5 font-mono text-[10px] leading-none text-muted-foreground">
              ⌘K
            </kbd>
          </button>

          <div
            :id="WORKSPACE_TOP_BAR_ACTIONS_ID"
            class="flex min-w-0 items-center gap-0.5 sm:gap-1 max-sm:[&_button]:min-h-10 max-sm:[&_button]:min-w-10"
          />

          <Button
            v-if="globalTotalTaskCount > 0"
            variant="ghost"
            size="icon-sm"
            class="relative max-sm:size-10"
            :aria-label="t('transfers.openTasks')"
            :title="t('transfers.openTasks')"
            @click="openTasksDrawer"
          >
            <LuListChecks class="size-4" aria-hidden="true" />
            <span
              v-if="globalActiveTaskCount > 0"
              class="absolute -top-0.5 -right-0.5 flex min-w-4 items-center justify-center rounded-full bg-primary px-1 text-[10px] font-medium text-primary-foreground"
            >
              {{ globalActiveTaskCount > 99 ? '99+' : globalActiveTaskCount }}
            </span>
            <span
              v-else-if="globalFailedTaskCount > 0"
              class="absolute top-1 right-1 size-2 rounded-full bg-destructive"
            />
          </Button>

          <!-- User Account Menu -->
          <DropdownMenu v-if="!appClientStore.isStandaloneApp" :modal="false">
            <DropdownMenuTrigger as-child>
              <button
                type="button"
                data-account-menu
                :aria-label="accountButtonLabel"
                class="relative inline-flex size-9 shrink-0 cursor-pointer sm:size-8 items-center justify-center rounded-full border border-border bg-secondary text-xs font-semibold text-secondary-foreground transition-colors hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring outline-none"
              >
                {{ userInitials }}
                <span
                  v-if="globalActiveTaskCount > 0"
                  class="absolute -top-0.5 -right-0.5 size-2 rounded-full bg-primary ring-2 ring-background"
                />
                <span
                  v-else-if="globalFailedTaskCount > 0"
                  class="absolute -top-0.5 -right-0.5 size-2 rounded-full bg-destructive ring-2 ring-background"
                />
              </button>
            </DropdownMenuTrigger>

            <DropdownMenuContent align="end" class="w-64">
              <div class="px-2 py-1.5">
                <p class="truncate text-sm font-medium text-foreground">
                  {{ authStore.user?.display_name || authStore.user?.username }}
                </p>
                <p class="truncate text-xs text-muted-foreground">
                  @{{ authStore.user?.username }} ·
                  {{ authStore.isAdmin ? t('auth.roleAdmin') : t('auth.roleMember') }}
                </p>
              </div>

              <!-- 3-state Theme Mode Switcher -->
              <div class="px-1.5 pb-1.5">
                <div
                  role="radiogroup"
                  :aria-label="t('theme.modeTitle')"
                  class="grid grid-cols-3 gap-0.5 rounded-md bg-muted p-0.5"
                >
                  <button
                    v-for="opt in themeModeOptions"
                    :key="opt.value"
                    type="button"
                    role="radio"
                    :aria-checked="themeStore.themeMode === opt.value"
                    :title="opt.label"
                    class="flex min-h-9 cursor-pointer items-center justify-center gap-1 rounded-sm sm:min-h-0 px-1.5 py-1 text-[11px] font-medium whitespace-nowrap transition-colors"
                    :class="
                      themeStore.themeMode === opt.value
                        ? 'bg-background text-foreground shadow-2xs'
                        : 'text-muted-foreground hover:text-foreground'
                    "
                    @click="themeStore.setThemeMode(opt.value)"
                  >
                    <component :is="opt.icon" class="size-3 shrink-0" aria-hidden="true" />
                    <span class="truncate">{{ opt.label }}</span>
                  </button>
                </div>
              </div>

              <DropdownMenuSeparator />

              <DropdownMenuItem @select="openTasksDrawer">
                <LuListChecks class="size-4 text-muted-foreground" />
                <span class="flex-1">{{ t('transfers.openTasks') }}</span>
                <Badge v-if="globalActiveTaskCount > 0" variant="secondary" class="px-1.5 py-0 text-[10px]">
                  {{ globalActiveTaskCount }}
                </Badge>
              </DropdownMenuItem>

              <DropdownMenuItem @select="router.push('/settings')">
                <LuSettings class="size-4 text-muted-foreground" />
                <span>{{ t('nav.settings') }}</span>
              </DropdownMenuItem>

              <DropdownMenuSeparator />

              <DropdownMenuItem variant="destructive" @select="handleSignOut">
                <LuLogOut class="size-4" />
                <span>{{ t('auth.signOut') }}</span>
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      </header>
    </div>

    <!-- Main Scrollable Route Viewport -->
    <main
      ref="mainScrollRef"
      class="safe-px col-start-1 row-start-2 min-h-0 min-w-0 overflow-y-auto overscroll-y-none bg-background wrap-anywhere sm:col-start-2 sm:pl-0"
      :class="{ 'safe-pb': !showMusicBar && (isSettingsRoute || !isCompactViewport) }"
      @scroll.passive="onMainScroll"
    >
      <RouterView v-slot="{ Component }">
        <component :is="Component" />
      </RouterView>
    </main>

    <!-- Grid-Flow Global Player Bar -->
    <div
      v-if="showMusicBar"
      class="col-start-1 row-start-3 min-w-0 bg-background pr-[calc(var(--safe-area-right)+0.5rem)] pl-[calc(var(--safe-area-left)+0.5rem)] sm:col-start-2 sm:bg-transparent sm:pr-[var(--safe-area-right)] sm:pl-0"
      :class="isSettingsRoute || !isCompactViewport ? 'safe-pb' : 'pb-1.5'"
    >
      <PlayerBar />
    </div>

    <!-- Mobile (<600px) Bottom Navigation Bar -->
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

    <!-- Mobile (<600px) Left Sheet Drawer -->
    <NavigationDrawer
      :open="mobileDrawerOpen"
      :domain-tabs="domainTabs"
      :active-domain="domainStore.activeDomain"
      :is-settings-route="isSettingsRoute"
      :active-task-count="globalActiveTaskCount"
      :failed-task-count="globalFailedTaskCount"
      @close="mobileDrawerOpen = false"
      @switch-domain="handleDrawerSwitchDomain"
      @open-settings="handleDrawerOpenSettings"
      @open-tasks="openTasksDrawer"
    />

    <!-- Global Command / Search Dialog (⌘K / Ctrl+K) -->
    <GlobalSearchDialog v-model:open="globalSearchOpen" />

    <!-- Global Background Tasks Sheet -->
    <BackgroundTasksDrawer
      :open="tasksDrawerOpen"
      @close="tasksDrawerOpen = false"
    />
  </div>
</template>
