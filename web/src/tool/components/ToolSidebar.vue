<script setup lang="ts">
import { ref, type Component } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuChevronDown,
  LuChevronRight,
  LuFolderPlus,
  LuHardDrive,
  LuHome,
  LuLibrary,
} from 'vue-icons-plus/lu'
import { Badge, Button, Separator } from '@/components/ui'
import { useEscapeStack } from '@/composables/useEscapeStack'
import { useFocusTrap } from '@/composables/useFocusTrap'
import { useThemeStore } from '@/stores/theme'
import type { MediaKind } from '@/types/api'
import type { ManagedRootDto } from '../types'

const props = defineProps<{
  mobileMenuOpen: boolean
  collapsed: boolean
  isCompact: boolean
  activeDomain: MediaKind
  activeNav: 'home' | 'items' | 'settings'
  domainTabs: Array<{ value: MediaKind; label: string; icon: Component }>
  totalItems: number
  domainRoots: ManagedRootDto[]
  activeRootId: string
}>()

const emit = defineEmits<{
  closeMobile: []
  switchDomain: [domain: MediaKind]
  navigatePrimary: [nav: 'home' | 'items']
  openSettingsRoots: []
  selectRoot: [rootId: string]
}>()

const { t } = useI18n()
const themeStore = useThemeStore()
const rootsFolded = ref(false)
const asideRef = ref<HTMLElement | null>(null)
const escapeStack = useEscapeStack()
escapeStack.register(
  () => props.mobileMenuOpen,
  () => emit('closeMobile'),
)
useFocusTrap(asideRef, () => props.mobileMenuOpen)
</script>

<template>
  <Transition name="md-fade">
    <div
      v-if="mobileMenuOpen"
      class="fixed inset-0 z-30 bg-black/50 backdrop-blur-[1px] sm:hidden"
      @click="emit('closeMobile')"
    />
  </Transition>

  <aside
    ref="asideRef"
    :role="mobileMenuOpen ? 'dialog' : undefined"
    :aria-modal="mobileMenuOpen ? 'true' : undefined"
    :aria-label="t('tool.brand')"
    class="fixed top-[calc(3.5rem+var(--safe-area-top))] bottom-0 left-0 z-40 flex shrink-0 flex-col border-r border-sidebar-border bg-sidebar text-sidebar-foreground pb-[var(--safe-area-bottom)] transition-[width,transform] duration-200 select-none sm:static sm:pb-0"
    :class="[
      mobileMenuOpen ? 'w-72 translate-x-0 shadow-lg sm:shadow-none' : '-translate-x-full sm:translate-x-0',
      collapsed ? (themeStore.showSidebarLabels ? 'sm:w-16' : 'sm:w-14') : 'sm:w-60',
    ]"
  >
    <!-- Mobile 4-Domain Switcher -->
    <div class="grid grid-cols-2 gap-1.5 border-b border-sidebar-border p-3 sm:hidden">
      <button
        v-for="tab in domainTabs"
        :key="`mob-${tab.value}`"
        type="button"
        class="flex h-9 cursor-pointer items-center justify-center gap-1.5 rounded-md px-2.5 text-xs font-medium transition-colors"
        :class="
          activeDomain === tab.value
            ? 'bg-sidebar-accent text-sidebar-accent-foreground'
            : 'text-sidebar-foreground/75 hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground'
        "
        @click="emit('switchDomain', tab.value)"
      >
        <component :is="tab.icon" class="size-4 shrink-0" aria-hidden="true" />
        <span class="truncate">{{ tab.label }}</span>
      </button>
    </div>

    <!-- Compact Icon Sidebar -->
    <nav
      v-if="isCompact"
      class="hidden flex-1 flex-col items-center gap-1.5 overflow-y-auto px-2 py-3 sm:flex"
    >
      <button
        type="button"
        :aria-label="t('tool.nav.home')"
        :title="t('tool.nav.home')"
        class="flex size-9 cursor-pointer items-center justify-center rounded-md transition-colors outline-none focus-visible:ring-2 focus-visible:ring-sidebar-ring"
        :class="
          activeNav === 'home'
            ? 'bg-sidebar-accent text-sidebar-accent-foreground'
            : 'text-sidebar-foreground/75 hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground'
        "
        @click="emit('navigatePrimary', 'home')"
      >
        <LuHome class="size-4" aria-hidden="true" />
      </button>

      <button
        type="button"
        :aria-label="t('tool.nav.items')"
        :title="t('tool.nav.items')"
        class="flex size-9 cursor-pointer items-center justify-center rounded-md transition-colors outline-none focus-visible:ring-2 focus-visible:ring-sidebar-ring"
        :class="
          activeNav === 'items' && !activeRootId
            ? 'bg-sidebar-accent text-sidebar-accent-foreground'
            : 'text-sidebar-foreground/75 hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground'
        "
        @click="emit('navigatePrimary', 'items')"
      >
        <LuLibrary class="size-4" aria-hidden="true" />
      </button>

      <Separator class="my-1 w-7 bg-sidebar-border" />

      <Button
        variant="ghost"
        size="icon-sm"
        :title="t('tool.roots.title')"
        :aria-label="t('tool.roots.title')"
        @click="emit('openSettingsRoots')"
      >
        <LuHardDrive class="size-4" aria-hidden="true" />
      </Button>
    </nav>

    <!-- Expanded Classic shadcn Sidebar -->
    <nav v-else class="flex-1 space-y-1 overflow-y-auto p-2.5">
      <button
        type="button"
        class="flex h-9 w-full cursor-pointer items-center gap-2.5 rounded-md px-2.5 text-sm transition-colors outline-none focus-visible:ring-2 focus-visible:ring-sidebar-ring"
        :class="
          activeNav === 'home'
            ? 'bg-sidebar-accent font-medium text-sidebar-accent-foreground'
            : 'text-sidebar-foreground/80 hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground'
        "
        @click="emit('navigatePrimary', 'home')"
      >
        <LuHome class="size-4 shrink-0" aria-hidden="true" />
        <span class="truncate">{{ t('tool.nav.home') }}</span>
      </button>

      <button
        type="button"
        class="flex h-9 w-full cursor-pointer items-center gap-2.5 rounded-md px-2.5 text-sm transition-colors outline-none focus-visible:ring-2 focus-visible:ring-sidebar-ring"
        :class="
          activeNav === 'items' && !activeRootId
            ? 'bg-sidebar-accent font-medium text-sidebar-accent-foreground'
            : 'text-sidebar-foreground/80 hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground'
        "
        @click="emit('navigatePrimary', 'items')"
      >
        <LuLibrary class="size-4 shrink-0" aria-hidden="true" />
        <span class="flex-1 truncate text-left">{{ t('tool.nav.items') }}</span>
        <Badge variant="secondary" class="px-1.5 py-0 font-mono text-[10px] tabular-nums">
          {{ totalItems }}
        </Badge>
      </button>

      <Separator class="my-3 bg-sidebar-border" />

      <!-- Mounted Directories -->
      <div>
        <div class="mb-1 flex items-center justify-between px-2">
          <button
            type="button"
            class="flex min-w-0 flex-1 cursor-pointer items-center gap-1 py-1 text-left text-[11px] font-medium tracking-wider text-muted-foreground uppercase transition-colors hover:text-foreground"
            @click="rootsFolded = !rootsFolded"
          >
            <LuChevronRight v-if="rootsFolded" class="size-3.5 shrink-0" aria-hidden="true" />
            <LuChevronDown v-else class="size-3.5 shrink-0" aria-hidden="true" />
            <span class="truncate">{{ t('tool.roots.title') }}</span>
          </button>
          <Button
            variant="ghost"
            size="icon-xs"
            :title="t('tool.roots.add')"
            :aria-label="t('tool.roots.add')"
            @click="emit('openSettingsRoots')"
          >
            <LuFolderPlus class="size-3.5" aria-hidden="true" />
          </Button>
        </div>

        <div v-if="!rootsFolded" class="space-y-0.5">
          <button
            v-if="domainRoots.length === 0"
            type="button"
            class="flex w-full cursor-pointer items-center gap-2 rounded-md border border-dashed border-border bg-background/50 px-3 py-2 text-left text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
            @click="emit('openSettingsRoots')"
          >
            <LuFolderPlus class="size-3.5 shrink-0" aria-hidden="true" />
            <span>{{ t('tool.roots.addBtn') }}</span>
          </button>

          <button
            v-for="r in domainRoots"
            :key="r.id"
            type="button"
            class="flex h-8 w-full cursor-pointer items-center gap-2 rounded-md px-2.5 text-sm transition-colors outline-none focus-visible:ring-2 focus-visible:ring-sidebar-ring"
            :class="
              activeNav === 'items' && activeRootId === r.id
                ? 'bg-sidebar-accent font-medium text-sidebar-accent-foreground'
                : 'text-sidebar-foreground/80 hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground'
            "
            :title="r.path"
            @click="emit('selectRoot', r.id)"
          >
            <LuHardDrive class="size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
            <span class="flex-1 truncate text-left">{{ r.name }}</span>
          </button>
        </div>
      </div>
    </nav>
  </aside>
</template>
