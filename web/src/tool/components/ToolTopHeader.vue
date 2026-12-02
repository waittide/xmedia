<script setup lang="ts">
import {
  Button,
  Dialog,
  DialogContent,
  DialogTitle,
  FormField,
  SegmentedControl,
} from '@/components/ui'
import { computed, ref, type Component } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuAlertTriangle,
  LuClock,
  LuLoader2,
  LuLock,
  LuMonitor,
  LuMoon,
  LuPanelLeftClose,
  LuPanelLeftOpen,
  LuSearch,
  LuSettings,
  LuSun,
  LuWrench,
} from 'vue-icons-plus/lu'
import { useThemeStore } from '@/stores/theme'
import type { MediaKind } from '@/types/api'
import { useToolWorkspaceStore } from '../stores/workspace'
import { useToolTaskStore } from '../tasks'
import type { MediaFileEntry, ToolStatusDto } from '../types'

defineProps<{
  isCompact: boolean
  activeDomain: MediaKind
  activeNav: 'home' | 'items' | 'settings'
  tasksOpen: boolean
  domainTabs: Array<{ value: MediaKind; label: string; icon: Component }>
  searchQuery: string
  searchPlaceholder: string
  status: ToolStatusDto | null
  scrolled?: boolean
}>()

const emit = defineEmits<{
  toggleSidebar: []
  navigateHome: []
  switchDomain: [domain: MediaKind]
  'update:searchQuery': [value: string]
  lock: []
  toggleTasks: []
  toggleSettings: []
}>()

const { t } = useI18n()
const themeStore = useThemeStore()
const taskStore = useToolTaskStore()
const workspaceStore = useToolWorkspaceStore()
const mobileSearchOpen = ref(false)

const searchPreviewItems = computed<MediaFileEntry[]>(() =>
  workspaceStore.filteredFiles.slice(0, 12),
)

function pickMobileSearchItem(file: MediaFileEntry): void {
  mobileSearchOpen.value = false
  void workspaceStore.inspectEntry(file)
}

const activeTaskPillLabel = computed<string>(() => {
  const task = taskStore.activeTask
  if (!task) return ''
  const verb =
    task.kind === 'scrape'
      ? t('tool.header.verbScrape')
      : task.kind === 'rename'
        ? t('tool.header.verbRename')
        : t('tool.header.verbScan')
  if (task.total !== null && task.total > 0) {
    return `${verb} ${task.processed}/${task.total}`
  }
  if (task.processed > 0) {
    return `${verb} ${task.processed}`
  }
  return verb
})

const taskButtonTooltip = computed<string>(() => {
  if (taskStore.activeTask) {
    return t('tool.header.taskActiveTooltip', { title: taskStore.activeTask.title })
  }
  if (taskStore.unresolvedCount > 0) {
    return t('tool.header.taskUnresolvedTooltip', { count: taskStore.unresolvedCount })
  }
  return t('tool.tasks.title')
})

const searchFieldRef = ref<InstanceType<typeof FormField> | null>(null)

const themeModeTooltip = computed(() => {
  if (themeStore.themeMode === 'light') return `${t('theme.modeTitle')}: ${t('theme.light')}`
  if (themeStore.themeMode === 'dark') return `${t('theme.modeTitle')}: ${t('theme.dark')}`
  return `${t('theme.modeTitle')}: ${t('theme.system')}`
})

function cycleThemeMode(): void {
  if (themeStore.themeMode === 'system') themeStore.setThemeMode('light')
  else if (themeStore.themeMode === 'light') themeStore.setThemeMode('dark')
  else themeStore.setThemeMode('system')
}

function focusSearch(): void {
  if (typeof window !== 'undefined' && window.innerWidth < 600) {
    mobileSearchOpen.value = true
    return
  }
  searchFieldRef.value?.focus()
  searchFieldRef.value?.select()
}

defineExpose({ focusSearch })
</script>

<template><header
    class="flex h-[calc(4rem+var(--safe-area-top))] shrink-0 items-center justify-between gap-3 bg-background pt-[var(--safe-area-top)] pl-[calc(var(--safe-area-left)+0.75rem)] pr-[calc(var(--safe-area-right)+0.75rem)] transition-colors duration-150 select-none sm:pl-[calc(var(--safe-area-left)+1rem)] sm:pr-[calc(var(--safe-area-right)+1rem)] md:bg-muted"
  >
    <!-- Left: Rail/Drawer Toggle + Soft Tonal Brand + MD3 Domain Segmented Button --><div class="flex shrink-0 items-center gap-2">
      <Button variant="ghost" size="icon" :title="isCompact ? t('tool.nav.expandSidebar') : t('tool.nav.collapseSidebar')" :aria-label="isCompact ? t('tool.nav.expandSidebar') : t('tool.nav.collapseSidebar')" @click="emit('toggleSidebar')"><component :is="isCompact ? LuPanelLeftOpen : LuPanelLeftClose" class="size-4" aria-hidden="true" /></Button><button
        type="button"
        class="flex cursor-pointer items-center gap-2.5 rounded-full py-1 pr-2.5 pl-1 text-left"
        @click="emit('navigateHome')"
      >
        <div
          class="flex h-9 w-9 items-center justify-center rounded-md bg-primary text-primary-foreground"
        >
          <LuWrench class="h-[18px] w-[18px]" aria-hidden="true" />
        </div><div class="hidden lg:block">
          <div class="text-sm font-medium leading-tight text-foreground">
            {{ t('tool.brand') }}
          </div><div class="text-[11px] font-medium text-muted-foreground">
            {{ t('tool.brandSub') }}
          </div>
        </div>
      </button><!-- MD3 Segmented Domain Switcher --><div class="ml-1 hidden md:block">
        <SegmentedControl size="sm" :model-value="activeDomain" :options="domainTabs" @update:model-value="emit('switchDomain', $event)" />
      </div>
    </div><!-- Center: Desktop MD3 Search Field --><div class="mx-auto hidden w-full max-w-xl sm:block">
      <FormField ref="searchFieldRef" :model-value="searchQuery" type="search" clearable :placeholder="searchPlaceholder" :aria-label="searchPlaceholder" @update:model-value="emit('update:searchQuery', $event)"><template v-if="!searchQuery" #trailing>
          <kbd
            class="text-[11px] font-medium hidden rounded-full bg-muted px-2 py-0.5 font-mono text-muted-foreground sm:inline"
          >
            ⌘K
          </kbd>
        </template></FormField>
    </div><!-- Right: Status Chip + Circular MD3 Icon Buttons --><div class="flex shrink-0 items-center gap-1">
      <Button :variant="((v) => v === 'filled' ? 'default' : v === 'tonal' ? 'secondary' : v === 'outlined' ? 'outline' : 'ghost')(searchQuery ? 'tonal' : 'standard')" size="icon" :title="searchPlaceholder" :aria-label="searchPlaceholder" @click="mobileSearchOpen = true" class="sm:hidden" :class="(Boolean(searchQuery)) ? 'bg-accent text-accent-foreground' : ''"><component :is="LuSearch" class="size-4" aria-hidden="true" /></Button><span
        v-if="status && !status.ffmpeg.ffprobe_available"
        class="text-xs font-medium hidden items-center gap-1.5 rounded-full bg-warning/15 px-3 py-1 text-warning sm:inline-flex"
        :title="t('tool.header.noFfprobeTooltip')"
      >
        <LuAlertTriangle class="h-3.5 w-3.5" aria-hidden="true" /><span>{{ t('tool.header.noFfprobe') }}</span>
      </span><Button variant="ghost" size="icon" :title="themeModeTooltip" :aria-label="themeModeTooltip" @click="cycleThemeMode"><component :is="
          themeStore.themeMode === 'system'
            ? LuMonitor
            : themeStore.themeMode === 'light'
              ? LuSun
              : LuMoon
        " class="size-4" aria-hidden="true" /></Button><Button variant="secondary" v-if="status?.requires_password" :title="t('tool.actions.lock')" @click="emit('lock')"><component :is="LuLock" class="size-4 shrink-0" aria-hidden="true" /><span class="hidden sm:inline">{{ t('tool.actions.lock') }}</span></Button><!-- Persistent Task Progress Pill / Drawer Toggle --><button
        v-if="taskStore.activeTask"
        type="button"
        class="text-xs font-medium inline-flex h-9 cursor-pointer items-center gap-1.5 rounded-full bg-primary px-3 text-primary-foreground transition hover:opacity-95"
        :class="tasksOpen ? 'ring-2 ring-primary/50' : ''"
        :title="taskButtonTooltip"
        :aria-label="taskButtonTooltip"
        @click="emit('toggleTasks')"
      >
        <LuLoader2 class="h-3.5 w-3.5 shrink-0 animate-spin" aria-hidden="true" /><span class="font-mono whitespace-nowrap">{{ activeTaskPillLabel }}</span>
      </button><div v-else class="relative hidden sm:inline-flex">
        <Button :variant="((v) => v === 'filled' ? 'default' : v === 'tonal' ? 'secondary' : v === 'outlined' ? 'outline' : 'ghost')(tasksOpen ? 'tonal' : 'standard')" size="icon" :title="taskButtonTooltip" :aria-label="taskButtonTooltip" @click="emit('toggleTasks')" :class="(tasksOpen) ? 'bg-accent text-accent-foreground' : ''"><component :is="LuClock" class="size-4" aria-hidden="true" /></Button><span
          v-if="taskStore.unresolvedCount > 0"
          class="pointer-events-none absolute -top-0.5 -right-0.5 flex min-w-4 items-center justify-center rounded-full bg-destructive px-1 text-[10px] font-medium text-destructive-foreground ring-2 ring-background"
        >
          {{ taskStore.unresolvedCount > 99 ? '99+' : taskStore.unresolvedCount }}
        </span>
      </div><Button :variant="((v) => v === 'filled' ? 'default' : v === 'tonal' ? 'secondary' : v === 'outlined' ? 'outline' : 'ghost')(activeNav === 'settings' ? 'tonal' : 'standard')" size="icon" :title="t('nav.settings')" :aria-label="t('nav.settings')" @click="emit('toggleSettings')" class="hidden sm:inline-flex" :class="(activeNav === 'settings') ? 'bg-accent text-accent-foreground' : ''"><component :is="LuSettings" class="size-4" aria-hidden="true" /></Button>
    </div><Dialog :open="mobileSearchOpen" @update:open="(v: boolean) => { if (!v) { mobileSearchOpen = false } }"><DialogContent :show-close-button="false" class="top-[18%] translate-y-0 gap-0 overflow-hidden p-0 sm:max-w-lg"><DialogTitle class="sr-only">Search</DialogTitle><form class="flex items-center border-b border-border px-3" @submit.prevent="mobileSearchOpen = false"><input type="search" :value="searchQuery" :placeholder="searchPlaceholder" :aria-label="searchPlaceholder" @input="emit('update:searchQuery', ($event.target as HTMLInputElement).value)" class="flex h-11 w-full bg-transparent py-3 text-sm text-foreground placeholder:text-muted-foreground outline-none" /></form><div class="max-h-[60dvh] overflow-y-auto p-2"><div
        v-if="searchPreviewItems.length > 0"
        class="divide-y divide-border/35 overflow-hidden rounded-lg bg-card"
      >
        <div v-for="item in searchPreviewItems" :key="`${item.root_id}::${item.rel_path}`" @click="pickMobileSearchItem(item)" class="flex w-full items-center gap-3 rounded-md px-3 py-2 text-left text-sm transition-colors"><div class="min-w-0 flex-1"><p class="truncate font-medium text-foreground">{{ item.display_title }}</p><p class="truncate text-xs text-muted-foreground">{{ item.rel_path }}</p></div><span class="shrink-0 text-xs text-muted-foreground">{{ item.extension.toUpperCase() }}</span></div>
      </div><MdEmptyState
        v-else
        compact
        :icon="LuSearch"
        :title="t('tool.browser.emptyFilteredTitle')"
        :description="t('tool.browser.emptyFilteredDesc')"
      /></div></DialogContent></Dialog>
  </header></template>
