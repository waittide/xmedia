<script setup lang="ts">
import type { Component } from 'vue'
import { RouterLink } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { LuPanelLeftClose, LuPanelLeftOpen, LuSettings } from 'vue-icons-plus/lu'
import {
  Button,
  MdDomainIcons,
  Separator,
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/ui'
import { useThemeStore } from '@/stores/theme'
import type { MediaKind } from '@/types/api'
import type { MobileDomainSubTab } from './NavigationBar.vue'

export interface DomainNavTab {
  kind: MediaKind
  label: string
  icon?: Component
}

withDefaults(
  defineProps<{
    domainTabs: DomainNavTab[]
    activeDomain: MediaKind
    domainSubTabs?: readonly MobileDomainSubTab[]
    isSettingsRoute: boolean
    bindDataNav?: boolean
  }>(),
  {
    domainSubTabs: () => [],
    bindDataNav: false,
  },
)

const emit = defineEmits<{
  switchDomain: [kind: MediaKind]
  navigateSubTab: [tab: MobileDomainSubTab]
  openSettings: []
}>()

const { t } = useI18n()
const themeStore = useThemeStore()
</script>

<template>
  <aside
    :aria-label="t('nav.navigation')"
    class="hidden shrink-0 flex-col border-r border-sidebar-border bg-sidebar text-sidebar-foreground transition-[width] duration-150 select-none sm:flex pt-[var(--safe-area-top)] pb-[var(--safe-area-bottom)] pl-[var(--safe-area-left)]"
    :class="themeStore.showSidebarLabels ? 'w-56' : 'w-14'"
  >
    <!-- Sidebar Brand Header -->
    <div
      class="flex h-14 shrink-0 items-center border-b border-sidebar-border px-2.5"
      :class="themeStore.showSidebarLabels ? 'justify-between gap-2' : 'justify-center'"
    >
      <RouterLink
        :to="'/' + activeDomain + '/library'"
        :aria-label="t('app.name')"
        class="flex min-w-0 items-center gap-2.5 rounded-md px-1 py-1 text-sidebar-foreground transition-colors hover:bg-sidebar-accent"
      >
        <img
          :src="themeStore.appIconSrc"
          alt=""
          aria-hidden="true"
          class="size-7 shrink-0 rounded-md select-none"
        />
        <span
          v-if="themeStore.showSidebarLabels"
          class="truncate text-sm font-semibold tracking-tight text-foreground"
        >
          {{ t('app.name') }}
        </span>
      </RouterLink>

      <Button
        v-if="themeStore.showSidebarLabels"
        variant="ghost"
        size="icon-xs"
        class="text-muted-foreground hover:text-foreground"
        :title="t('nav.collapseSidebar')"
        :aria-label="t('nav.collapseSidebar')"
        @click="themeStore.setShowSidebarLabels(false)"
      >
        <LuPanelLeftClose class="size-4" aria-hidden="true" />
      </Button>
    </div>

    <!-- Scrollable Sidebar Content -->
    <div class="flex flex-1 flex-col gap-4 overflow-y-auto px-2 py-3">
      <!-- Media Domains Group -->
      <div class="flex flex-col gap-0.5">
        <p
          v-if="themeStore.showSidebarLabels"
          class="mb-1 px-2 text-[11px] font-medium tracking-wider text-muted-foreground uppercase"
        >
          {{ t('app.name') }}
        </p>

        <template v-for="tab in domainTabs" :key="tab.kind">
          <Tooltip v-if="!themeStore.showSidebarLabels">
            <TooltipTrigger as-child>
              <button
                type="button"
                :data-domain-switch="tab.kind"
                :aria-label="tab.label"
                :aria-current="!isSettingsRoute && activeDomain === tab.kind ? 'page' : undefined"
                class="flex h-9 w-full cursor-pointer items-center justify-center rounded-md transition-colors outline-none focus-visible:ring-2 focus-visible:ring-sidebar-ring"
                :class="
                  !isSettingsRoute && activeDomain === tab.kind
                    ? 'bg-sidebar-accent text-sidebar-accent-foreground font-medium'
                    : 'text-sidebar-foreground/75 hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground'
                "
                @click="emit('switchDomain', tab.kind)"
              >
                <MdDomainIcons
                  :kind="tab.kind"
                  :active="!isSettingsRoute && activeDomain === tab.kind"
                  class="size-4 shrink-0"
                />
              </button>
            </TooltipTrigger>
            <TooltipContent side="right">{{ tab.label }}</TooltipContent>
          </Tooltip>

          <button
            v-else
            type="button"
            :data-domain-switch="tab.kind"
            :aria-label="tab.label"
            :aria-current="!isSettingsRoute && activeDomain === tab.kind ? 'page' : undefined"
            class="flex h-9 w-full cursor-pointer items-center gap-2.5 rounded-md px-2.5 text-sm transition-colors outline-none focus-visible:ring-2 focus-visible:ring-sidebar-ring"
            :class="
              !isSettingsRoute && activeDomain === tab.kind
                ? 'bg-sidebar-accent text-sidebar-accent-foreground font-medium'
                : 'text-sidebar-foreground/80 hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground'
            "
            @click="emit('switchDomain', tab.kind)"
          >
            <MdDomainIcons
              :kind="tab.kind"
              :active="!isSettingsRoute && activeDomain === tab.kind"
              class="size-4 shrink-0"
            />
            <span class="truncate">{{ tab.label }}</span>
          </button>
        </template>
      </div>

      <!-- Current Domain Sub-Navigation Group -->
      <template v-if="!isSettingsRoute && domainSubTabs.length > 0">
        <Separator class="bg-sidebar-border" />
        <div class="flex flex-col gap-0.5">
          <p
            v-if="themeStore.showSidebarLabels"
            class="mb-1 px-2 text-[11px] font-medium tracking-wider text-muted-foreground uppercase"
          >
            {{ t(`app.domains.${activeDomain}`) }}
          </p>

          <template v-for="sub in domainSubTabs" :key="'side-sub-' + sub.key">
            <Tooltip v-if="!themeStore.showSidebarLabels">
              <TooltipTrigger as-child>
                <button
                  type="button"
                  :data-nav="bindDataNav ? sub.key : undefined"
                  :aria-label="sub.label"
                  :aria-current="sub.active ? 'page' : undefined"
                  class="flex h-9 w-full cursor-pointer items-center justify-center rounded-md transition-colors outline-none focus-visible:ring-2 focus-visible:ring-sidebar-ring"
                  :class="
                    sub.active
                      ? 'bg-sidebar-accent text-sidebar-accent-foreground font-medium'
                      : 'text-sidebar-foreground/75 hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground'
                  "
                  @click="emit('navigateSubTab', sub)"
                >
                  <component :is="sub.icon" class="size-4 shrink-0" aria-hidden="true" />
                </button>
              </TooltipTrigger>
              <TooltipContent side="right">{{ sub.label }}</TooltipContent>
            </Tooltip>

            <button
              v-else
              type="button"
              :data-nav="bindDataNav ? sub.key : undefined"
              :aria-label="sub.label"
              :aria-current="sub.active ? 'page' : undefined"
              class="flex h-9 w-full cursor-pointer items-center gap-2.5 rounded-md px-2.5 text-sm transition-colors outline-none focus-visible:ring-2 focus-visible:ring-sidebar-ring"
              :class="
                sub.active
                  ? 'bg-sidebar-accent text-sidebar-accent-foreground font-medium'
                  : 'text-sidebar-foreground/80 hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground'
              "
              @click="emit('navigateSubTab', sub)"
            >
              <component :is="sub.icon" class="size-4 shrink-0" aria-hidden="true" />
              <span class="truncate">{{ sub.label }}</span>
            </button>
          </template>
        </div>
      </template>
    </div>

    <!-- Bottom Global Settings & Expand Toggle -->
    <div class="mt-auto flex flex-col gap-1 border-t border-sidebar-border p-2">
      <Tooltip v-if="!themeStore.showSidebarLabels">
        <TooltipTrigger as-child>
          <button
            type="button"
            data-rail-settings
            :aria-label="t('nav.settings')"
            :aria-current="isSettingsRoute ? 'page' : undefined"
            class="flex h-9 w-full cursor-pointer items-center justify-center rounded-md transition-colors outline-none focus-visible:ring-2 focus-visible:ring-sidebar-ring"
            :class="
              isSettingsRoute
                ? 'bg-sidebar-accent text-sidebar-accent-foreground font-medium'
                : 'text-sidebar-foreground/75 hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground'
            "
            @click="emit('openSettings')"
          >
            <LuSettings class="size-4 shrink-0" aria-hidden="true" />
          </button>
        </TooltipTrigger>
        <TooltipContent side="right">{{ t('nav.settings') }}</TooltipContent>
      </Tooltip>

      <button
        v-else
        type="button"
        data-rail-settings
        :aria-label="t('nav.settings')"
        :aria-current="isSettingsRoute ? 'page' : undefined"
        class="flex h-9 w-full cursor-pointer items-center gap-2.5 rounded-md px-2.5 text-sm transition-colors outline-none focus-visible:ring-2 focus-visible:ring-sidebar-ring"
        :class="
          isSettingsRoute
            ? 'bg-sidebar-accent text-sidebar-accent-foreground font-medium'
            : 'text-sidebar-foreground/80 hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground'
        "
        @click="emit('openSettings')"
      >
        <LuSettings class="size-4 shrink-0" aria-hidden="true" />
        <span class="truncate">{{ t('nav.settings') }}</span>
      </button>

      <Button
        v-if="!themeStore.showSidebarLabels"
        variant="ghost"
        size="icon-sm"
        class="mx-auto text-muted-foreground hover:text-foreground"
        :title="t('nav.expandSidebar')"
        :aria-label="t('nav.expandSidebar')"
        @click="themeStore.setShowSidebarLabels(true)"
      >
        <LuPanelLeftOpen class="size-4" aria-hidden="true" />
      </Button>
    </div>
  </aside>
</template>
