<script setup lang="ts">
import type { Component } from 'vue'
import { RouterLink } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { LuSettings } from 'vue-icons-plus/lu'
import { MdDomainIcons } from '@/components/ui'
import { useThemeStore } from '@/stores/theme'
import type { MediaKind } from '@/types/api'

export interface DomainNavTab {
  kind: MediaKind
  label: string
  icon?: Component
}

defineProps<{
  domainTabs: DomainNavTab[]
  activeDomain: MediaKind
  isSettingsRoute: boolean
}>()

const emit = defineEmits<{
  switchDomain: [kind: MediaKind]
  openSettings: []
}>()

const { t } = useI18n()
const themeStore = useThemeStore()
</script>

<template>
  <nav
    :aria-label="t('nav.navigation')"
    class="hidden shrink-0 flex-col items-center bg-surface-container pt-[calc(var(--safe-area-top)+0.75rem)] pb-[calc(var(--safe-area-bottom)+0.75rem)] pl-[var(--safe-area-left)] transition-[width] duration-150 ease-standard select-none sm:flex"
    :class="themeStore.showSidebarLabels ? 'w-20' : 'w-16'"
  >
    <div class="flex w-full flex-col items-center gap-3">
      <!-- Brand mark -->
      <RouterLink
        :to="'/' + activeDomain + '/library'"
        :aria-label="t('app.name')"
        class="md-state md-touch-target mb-1 flex h-10 w-10 items-center justify-center rounded-corner-md"
      >
        <img
          :src="themeStore.appIconSrc"
          alt=""
          aria-hidden="true"
          class="h-10 w-10 select-none"
        />
      </RouterLink>

      <!-- Top-level 4-domain destinations with 24dp filled/outlined MD3 icons -->
      <button
        v-for="tab in domainTabs"
        :key="tab.kind"
        type="button"
        :data-domain-switch="tab.kind"
        :aria-label="tab.label"
        :title="!themeStore.showSidebarLabels ? tab.label : undefined"
        :aria-current="!isSettingsRoute && activeDomain === tab.kind ? 'page' : undefined"
        class="group flex w-full cursor-pointer flex-col items-center gap-1 py-1 outline-none"
        @click="emit('switchDomain', tab.kind)"
      >
        <span
          class="md-state md-state-target flex items-center justify-center rounded-corner-full transition-colors duration-150 ease-standard group-focus-visible:outline-3 group-focus-visible:outline-offset-2 group-focus-visible:outline-secondary"
          :class="[
            themeStore.showSidebarLabels ? 'h-8 w-14' : 'h-10 w-10',
            !isSettingsRoute && activeDomain === tab.kind
              ? 'bg-secondary-container text-on-secondary-container'
              : 'text-on-surface-variant group-hover:text-on-surface',
          ]"
        >
          <MdDomainIcons
            :kind="tab.kind"
            :active="!isSettingsRoute && activeDomain === tab.kind"
            class="h-6 w-6 shrink-0"
          />
        </span>
        <span
          v-if="themeStore.showSidebarLabels"
          class="text-label-medium max-w-[72px] truncate"
          :class="
            !isSettingsRoute && activeDomain === tab.kind
              ? 'font-semibold text-on-surface'
              : 'text-on-surface-variant group-hover:text-on-surface'
          "
        >
          {{ tab.label }}
        </span>
      </button>
    </div>

    <!-- Bottom Global Settings Destination -->
    <div class="mt-auto flex w-full flex-col items-center pt-3">
      <button
        type="button"
        data-rail-settings
        :aria-label="t('nav.settings')"
        :title="!themeStore.showSidebarLabels ? t('nav.settings') : undefined"
        :aria-current="isSettingsRoute ? 'page' : undefined"
        class="group flex w-full cursor-pointer flex-col items-center gap-1 py-1 outline-none"
        @click="emit('openSettings')"
      >
        <span
          class="md-state md-state-target flex items-center justify-center rounded-corner-full transition-colors duration-150 ease-standard group-focus-visible:outline-3 group-focus-visible:outline-offset-2 group-focus-visible:outline-secondary"
          :class="[
            themeStore.showSidebarLabels ? 'h-8 w-14' : 'h-10 w-10',
            isSettingsRoute
              ? 'bg-secondary-container text-on-secondary-container'
              : 'text-on-surface-variant group-hover:text-on-surface',
          ]"
        >
          <LuSettings class="h-5 w-5 shrink-0" aria-hidden="true" />
        </span>
        <span
          v-if="themeStore.showSidebarLabels"
          class="text-label-medium max-w-[72px] truncate"
          :class="
            isSettingsRoute
              ? 'font-semibold text-on-surface'
              : 'text-on-surface-variant group-hover:text-on-surface'
          "
        >
          {{ t('nav.domainSettings') }}
        </span>
      </button>
    </div>
  </nav>
</template>
