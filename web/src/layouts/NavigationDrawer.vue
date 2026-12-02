<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { LuListChecks, LuSettings } from 'vue-icons-plus/lu'
import {
  Badge,
  MdDomainIcons,
  Separator,
  Sheet,
  SheetContent,
  SheetTitle,
} from '@/components/ui'
import { useThemeStore } from '@/stores/theme'
import type { MediaKind } from '@/types/api'
import type { DomainNavTab } from './NavigationRail.vue'

withDefaults(
  defineProps<{
    open: boolean
    domainTabs: DomainNavTab[]
    activeDomain: MediaKind
    isSettingsRoute: boolean
    activeTaskCount?: number
    failedTaskCount?: number
  }>(),
  {
    activeTaskCount: 0,
    failedTaskCount: 0,
  },
)

const emit = defineEmits<{
  close: []
  switchDomain: [kind: MediaKind]
  openSettings: []
  openTasks: []
}>()

const { t } = useI18n()
const themeStore = useThemeStore()

function selectDomain(kind: MediaKind): void {
  emit('close')
  emit('switchDomain', kind)
}

function handleOpenSettings(): void {
  emit('close')
  emit('openSettings')
}

function handleOpenTasks(): void {
  emit('close')
  emit('openTasks')
}
</script>

<template>
  <Sheet :open="open" @update:open="(val) => { if (!val) emit('close') }">
    <SheetContent
      side="left"
      data-mobile-domain-drawer
      class="w-72 max-w-[82vw] gap-0 bg-sidebar p-0 text-sidebar-foreground sm:hidden"
    >
      <div class="flex h-14 shrink-0 items-center gap-2.5 border-b border-sidebar-border px-4 pr-10">
        <img
          :src="themeStore.appIconSrc"
          alt=""
          aria-hidden="true"
          class="size-7 shrink-0 rounded-md select-none"
        />
        <SheetTitle class="truncate text-sm font-semibold text-foreground">
          {{ t('app.name') }}
        </SheetTitle>
      </div>

      <div class="flex flex-1 flex-col gap-1 overflow-y-auto p-3">
        <button
          v-for="tab in domainTabs"
          :key="tab.kind"
          type="button"
          :data-drawer-domain-switch="tab.kind"
          :aria-current="!isSettingsRoute && activeDomain === tab.kind ? 'page' : undefined"
          class="flex h-10 w-full cursor-pointer items-center gap-3 rounded-md px-3 text-left text-sm transition-colors"
          :class="
            !isSettingsRoute && activeDomain === tab.kind
              ? 'bg-sidebar-accent font-medium text-sidebar-accent-foreground'
              : 'text-sidebar-foreground/80 hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground'
          "
          @click="selectDomain(tab.kind)"
        >
          <MdDomainIcons
            :kind="tab.kind"
            :active="!isSettingsRoute && activeDomain === tab.kind"
            class="size-4 shrink-0"
          />
          <span class="truncate">{{ tab.label }}</span>
        </button>

        <Separator class="my-2 bg-sidebar-border" />

        <button
          type="button"
          class="flex h-10 w-full cursor-pointer items-center justify-between gap-3 rounded-md px-3 text-left text-sm text-sidebar-foreground/80 transition-colors hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground"
          @click="handleOpenTasks"
        >
          <span class="flex min-w-0 items-center gap-3">
            <LuListChecks class="size-4 shrink-0" aria-hidden="true" />
            <span class="truncate">{{ t('transfers.openTasks') }}</span>
          </span>
          <Badge v-if="activeTaskCount > 0" variant="default" class="px-1.5 py-0 text-[11px]">
            {{ activeTaskCount }}
          </Badge>
          <Badge v-else-if="failedTaskCount > 0" variant="destructive" class="px-1.5 py-0 text-[11px]">
            {{ failedTaskCount }}
          </Badge>
        </button>

        <button
          type="button"
          data-drawer-settings
          :aria-current="isSettingsRoute ? 'page' : undefined"
          class="flex h-10 w-full cursor-pointer items-center gap-3 rounded-md px-3 text-left text-sm transition-colors"
          :class="
            isSettingsRoute
              ? 'bg-sidebar-accent font-medium text-sidebar-accent-foreground'
              : 'text-sidebar-foreground/80 hover:bg-sidebar-accent/70 hover:text-sidebar-accent-foreground'
          "
          @click="handleOpenSettings"
        >
          <LuSettings class="size-4 shrink-0" aria-hidden="true" />
          <span class="truncate">{{ t('nav.settings') }}</span>
        </button>
      </div>
    </SheetContent>
  </Sheet>
</template>
