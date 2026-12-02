<script setup lang="ts">
import {
  Button,
  TabBar,
} from '@/components/ui'
import { computed, onBeforeUnmount, ref, watch, type Component } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuAlertCircle,
  LuArrowLeft,
  LuBookOpen,
  LuCheckCircle2,
  LuClapperboard,
  LuDisc3,
  LuFileSignature,
  LuLayers,
  LuLibrary,
  LuPalette,
  LuSparkles,
} from 'vue-icons-plus/lu'
import AppearanceSettingsPanel from '@/components/AppearanceSettingsPanel.vue'
import type { MediaKind } from '@/types/api'
import type { ToolSettingsTab } from '../router'
import { useToolWorkspaceStore } from '../stores/workspace'
import ToolRootsSettingsTab from './settings/ToolRootsSettingsTab.vue'
import ToolScrapersSettingsTab from './settings/ToolScrapersSettingsTab.vue'
import ToolTemplatesSettingsTab from './settings/ToolTemplatesSettingsTab.vue'

export type { ToolSettingsTab }

const { t } = useI18n()
const workspaceStore = useToolWorkspaceStore()

const activeTab = computed<ToolSettingsTab>(() => workspaceStore.settingsInitialTab)
const settings = computed(() => workspaceStore.settings)
const ffmpegStatus = computed(() => workspaceStore.toolStatus?.ffmpeg ?? null)
const domainSubTab = ref<MediaKind>(workspaceStore.activeDomain)
const savedBanner = ref(false)
const errorMsg = ref<string | null>(null)

watch(
  () => workspaceStore.activeDomain,
  (dom) => {
    domainSubTab.value = dom
  },
)

function selectSettingsTab(tab: ToolSettingsTab): void {
  void workspaceStore.openSettingsTab(tab)
}

function selectDomainSubTab(dom: MediaKind): void {
  domainSubTab.value = dom
  void workspaceStore.switchDomain(dom)
}

let savedBannerTimer: ReturnType<typeof setTimeout> | null = null

function flashSavedBanner(): void {
  if (savedBannerTimer) clearTimeout(savedBannerTimer)
  savedBanner.value = true
  savedBannerTimer = setTimeout(() => {
    savedBannerTimer = null
    savedBanner.value = false
  }, 2200)
}

onBeforeUnmount(() => {
  if (savedBannerTimer) {
    clearTimeout(savedBannerTimer)
    savedBannerTimer = null
  }
})

const domainTabItems = computed<{ value: MediaKind; label: string; icon: Component }[]>(() => [
  { value: 'book', label: t('tool.domains.book'), icon: LuBookOpen },
  { value: 'comic', label: t('tool.domains.comic'), icon: LuLayers },
  { value: 'music', label: t('tool.domains.music'), icon: LuDisc3 },
  { value: 'video', label: t('tool.domains.video'), icon: LuClapperboard },
])
</script>

<template><div class="px-4 py-6 sm:px-6 sm:py-8">
    <div class="mx-auto w-full max-w-7xl">
      <!-- Top Header --><div class="mb-8 flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 class="text-2xl font-semibold tracking-tight text-foreground">
            {{ t('settings.title') }}
          </h1><p v-if="t('tool.settings.subtitle')" class="text-xs mt-1 text-muted-foreground">
            {{ t('tool.settings.subtitle') }}
          </p>
        </div><Button variant="secondary" @click="workspaceStore.exitSettings()"><component :is="LuArrowLeft" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.settings.backToWorkbench') }}</Button>
      </div><div class="grid grid-cols-1 gap-6 lg:grid-cols-[210px_minmax(0,1fr)]">
        <!-- Left Settings Category Rail --><nav class="no-scrollbar -m-1 flex gap-1 overflow-x-auto overflow-y-hidden p-1 lg:flex-col lg:overflow-visible">
          <button
            type="button"
            class="text-xs font-medium flex h-10 shrink-0 cursor-pointer items-center gap-2.5 rounded-full px-4 text-left"
            :class="activeTab === 'appearance' ? 'bg-secondary text-secondary-foreground' : 'text-muted-foreground hover:text-foreground'"
            @click="selectSettingsTab('appearance')"
          >
            <LuPalette class="h-4 w-4" aria-hidden="true" /><span>{{ t('settings.navAppearance') }}</span>
          </button><button
            type="button"
            class="text-xs font-medium flex h-10 shrink-0 cursor-pointer items-center gap-2.5 rounded-full px-4 text-left"
            :class="activeTab === 'scrapers' ? 'bg-secondary text-secondary-foreground' : 'text-muted-foreground hover:text-foreground'"
            @click="selectSettingsTab('scrapers')"
          >
            <LuSparkles class="h-4 w-4" aria-hidden="true" /><span>{{ t('tool.settings.tabScrapers') }}</span>
          </button><div class="my-2 hidden h-px bg-border/50 lg:block" /><button
            type="button"
            class="text-xs font-medium flex h-10 shrink-0 cursor-pointer items-center gap-2.5 rounded-full px-4 text-left"
            :class="activeTab === 'roots' ? 'bg-secondary text-secondary-foreground' : 'text-muted-foreground hover:text-foreground'"
            @click="selectSettingsTab('roots')"
          >
            <LuLibrary class="h-4 w-4" aria-hidden="true" /><span>{{ t('tool.settings.tabRoots') }}</span>
          </button><button
            type="button"
            class="text-xs font-medium flex h-10 shrink-0 cursor-pointer items-center gap-2.5 rounded-full px-4 text-left"
            :class="activeTab === 'templates' ? 'bg-secondary text-secondary-foreground' : 'text-muted-foreground hover:text-foreground'"
            @click="selectSettingsTab('templates')"
          >
            <LuFileSignature class="h-4 w-4" aria-hidden="true" /><span>{{ t('tool.settings.tabTemplates') }}</span>
          </button>
        </nav><!-- Right Content Area --><div class="min-w-0 space-y-6">
          <div
            v-if="errorMsg"
            role="alert"
            class="text-xs flex items-center gap-2 rounded-lg bg-destructive/15 px-4 py-3 text-destructive"
          >
            <LuAlertCircle class="h-4 w-4 shrink-0" aria-hidden="true" /><span>{{ errorMsg }}</span>
          </div><div
            v-if="savedBanner"
            class="text-xs flex items-center gap-2 rounded-lg bg-success/15 px-4 py-3 font-medium text-success"
          >
            <LuCheckCircle2 class="h-4 w-4 shrink-0" aria-hidden="true" /><span>{{ t('tool.settings.savedBanner') }}</span>
          </div><!-- Domain Isolation Sub-Tab Bar --><TabBar v-if="activeTab !== 'appearance'" :model-value="domainSubTab" :tabs="domainTabItems" :aria-label="t('tool.settings.domainsAriaLabel')" @update:model-value="selectDomainSubTab($event)" /><template v-if="activeTab === 'appearance'">
            <AppearanceSettingsPanel />
          </template><ToolScrapersSettingsTab
            v-else-if="activeTab === 'scrapers'"
            :settings="settings"
            :domain-sub-tab="domainSubTab"
            :ffmpeg-status="ffmpegStatus"
            @updated="workspaceStore.handleSettingsUpdated($event)"
            @error="errorMsg = $event"
            @saved="flashSavedBanner"
          /><ToolRootsSettingsTab
            v-else-if="activeTab === 'roots'"
            :settings="settings"
            :domain-sub-tab="domainSubTab"
            @updated="workspaceStore.handleSettingsUpdated($event)"
            @error="errorMsg = $event"
            @saved="flashSavedBanner"
          /><ToolTemplatesSettingsTab
            v-else-if="activeTab === 'templates'"
            :settings="settings"
            :domain-sub-tab="domainSubTab"
            @updated="workspaceStore.handleSettingsUpdated($event)"
            @error="errorMsg = $event"
            @saved="flashSavedBanner"
          />
        </div>
      </div>
    </div>
  </div></template>
