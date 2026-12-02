<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { LuClock, LuHome, LuLibrary, LuLoader2, LuSettings } from 'vue-icons-plus/lu'
import { useThemeStore } from '@/stores/theme'
import type { PrimaryNavKey } from '../../router'

defineProps<{
  activeNav: PrimaryNavKey
  tasksDrawerOpen: boolean
  hasActiveTask: boolean
  unresolvedCount: number
}>()

const emit = defineEmits<{
  navigatePrimary: [nav: 'home' | 'items']
  toggleTasks: []
  toggleSettings: []
}>()

const { t } = useI18n()
const themeStore = useThemeStore()
</script>

<template><nav
    data-mobile-bottom-nav
    :data-compact="themeStore.showNavLabels ? '0' : '1'"
    :aria-label="t('nav.navigation')"
    class="safe-pb safe-px relative z-30 shrink-0 bg-muted select-none sm:hidden"
  >
    <div
      class="grid grid-cols-4 items-center"
      :class="themeStore.showNavLabels ? 'h-16' : 'h-13'"
    >
      <button
        type="button"
        :aria-label="t('tool.nav.home')"
        :title="t('tool.nav.home')"
        :aria-current="activeNav === 'home' && !tasksDrawerOpen ? 'page' : undefined"
        class="group flex h-full cursor-pointer flex-col items-center justify-center gap-0.5 outline-none"
        @click="emit('navigatePrimary', 'home')"
      >
        <span
          class="md-state-target flex h-8 w-14 items-center justify-center rounded-full transition-colors duration-150 group-focus-visible:outline-3 group-focus-visible:outline-offset-2 group-focus-visible:outline-secondary"
          :class="activeNav === 'home' && !tasksDrawerOpen ? 'bg-secondary text-secondary-foreground' : 'text-muted-foreground group-hover:text-foreground'"
        >
          <LuHome class="h-5 w-5 shrink-0" aria-hidden="true" />
        </span><span
          v-if="themeStore.showNavLabels"
          class="text-xs font-medium truncate"
          :class="activeNav === 'home' && !tasksDrawerOpen ? 'text-foreground' : 'text-muted-foreground'"
        >
          {{ t('tool.nav.home') }}
        </span>
      </button><button
        type="button"
        :aria-label="t('tool.nav.items')"
        :title="t('tool.nav.items')"
        :aria-current="activeNav === 'items' && !tasksDrawerOpen ? 'page' : undefined"
        class="group flex h-full cursor-pointer flex-col items-center justify-center gap-0.5 outline-none"
        @click="emit('navigatePrimary', 'items')"
      >
        <span
          class="md-state-target flex h-8 w-14 items-center justify-center rounded-full transition-colors duration-150 group-focus-visible:outline-3 group-focus-visible:outline-offset-2 group-focus-visible:outline-secondary"
          :class="activeNav === 'items' && !tasksDrawerOpen ? 'bg-secondary text-secondary-foreground' : 'text-muted-foreground group-hover:text-foreground'"
        >
          <LuLibrary class="h-5 w-5 shrink-0" aria-hidden="true" />
        </span><span
          v-if="themeStore.showNavLabels"
          class="text-xs font-medium truncate"
          :class="activeNav === 'items' && !tasksDrawerOpen ? 'text-foreground' : 'text-muted-foreground'"
        >
          {{ t('tool.nav.items') }}
        </span>
      </button><button
        type="button"
        :aria-label="t('tool.tasks.title')"
        :title="t('tool.tasks.title')"
        :aria-pressed="tasksDrawerOpen"
        class="group flex h-full cursor-pointer flex-col items-center justify-center gap-0.5 outline-none"
        @click="emit('toggleTasks')"
      >
        <span
          class="md-state-target relative flex h-8 w-14 items-center justify-center rounded-full transition-colors duration-150 group-focus-visible:outline-3 group-focus-visible:outline-offset-2 group-focus-visible:outline-secondary"
          :class="tasksDrawerOpen ? 'bg-secondary text-secondary-foreground' : 'text-muted-foreground group-hover:text-foreground'"
        >
          <LuLoader2 v-if="hasActiveTask" class="h-5 w-5 shrink-0 animate-spin" aria-hidden="true" /><LuClock v-else class="h-5 w-5 shrink-0" aria-hidden="true" /><span v-if="unresolvedCount > 0" class="pointer-events-none absolute -top-0.5 right-1 flex min-w-4 items-center justify-center rounded-full bg-destructive px-1 text-[10px] font-medium text-destructive-foreground ring-2 ring-background">{{ unresolvedCount > 99 ? '99+' : unresolvedCount }}</span>
        </span><span
          v-if="themeStore.showNavLabels"
          class="text-xs font-medium truncate"
          :class="tasksDrawerOpen ? 'text-foreground' : 'text-muted-foreground'"
        >
          {{ t('tool.tasks.title') }}
        </span>
      </button><button
        type="button"
        :aria-label="t('nav.settings')"
        :title="t('nav.settings')"
        :aria-current="activeNav === 'settings' && !tasksDrawerOpen ? 'page' : undefined"
        class="group flex h-full cursor-pointer flex-col items-center justify-center gap-0.5 outline-none"
        @click="emit('toggleSettings')"
      >
        <span
          class="md-state-target flex h-8 w-14 items-center justify-center rounded-full transition-colors duration-150 group-focus-visible:outline-3 group-focus-visible:outline-offset-2 group-focus-visible:outline-secondary"
          :class="activeNav === 'settings' && !tasksDrawerOpen ? 'bg-secondary text-secondary-foreground' : 'text-muted-foreground group-hover:text-foreground'"
        >
          <LuSettings class="h-5 w-5 shrink-0" aria-hidden="true" />
        </span><span
          v-if="themeStore.showNavLabels"
          class="text-xs font-medium truncate"
          :class="activeNav === 'settings' && !tasksDrawerOpen ? 'text-foreground' : 'text-muted-foreground'"
        >
          {{ t('nav.settings') }}
        </span>
      </button>
    </div>
  </nav></template>
