<script setup lang="ts">
import type { Component } from 'vue'
import type { RouteLocationRaw } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { useThemeStore } from '@/stores/theme'

export interface MobileDomainSubTab {
  key: 'library' | 'explore' | 'settings'
  label: string
  icon: Component
  active: boolean
  to: RouteLocationRaw
}

withDefaults(
  defineProps<{
    tabs: readonly MobileDomainSubTab[]
    bindDataNav?: boolean
  }>(),
  {
    bindDataNav: false,
  },
)

const emit = defineEmits<{
  navigate: [tab: MobileDomainSubTab]
}>()

const { t } = useI18n()
const themeStore = useThemeStore()
</script>

<template>
  <nav
    v-if="tabs.length > 0"
    data-mobile-bottom-nav
    :data-compact="themeStore.showNavLabels ? '0' : '1'"
    :aria-label="t('nav.navigation')"
    class="safe-pb safe-px relative z-20 shrink-0 border-t border-border bg-background/95 backdrop-blur-xs select-none sm:hidden"
  >
    <div
      class="grid items-center"
      :class="themeStore.showNavLabels ? 'h-14' : 'h-12'"
      :style="{ gridTemplateColumns: `repeat(${tabs.length}, minmax(0, 1fr))` }"
    >
      <button
        v-for="tab in tabs"
        :key="`bar-${tab.key}`"
        type="button"
        :data-nav="bindDataNav ? tab.key : undefined"
        :aria-current="tab.active ? 'page' : undefined"
        :aria-label="tab.label"
        :title="tab.label"
        class="flex h-full cursor-pointer flex-col items-center justify-center gap-0.5 outline-none transition-colors"
        :class="tab.active ? 'text-foreground' : 'text-muted-foreground hover:text-foreground'"
        @click="emit('navigate', tab)"
      >
        <span
          class="flex items-center justify-center rounded-md px-3 py-1 transition-colors"
          :class="tab.active ? 'bg-accent text-accent-foreground' : ''"
        >
          <component :is="tab.icon" class="size-[18px] shrink-0" aria-hidden="true" />
        </span>
        <span
          v-if="themeStore.showNavLabels"
          class="max-w-full truncate px-1 text-[11px] leading-tight"
          :class="tab.active ? 'font-medium text-foreground' : 'text-muted-foreground'"
        >
          {{ tab.label }}
        </span>
      </button>
    </div>
  </nav>
</template>
