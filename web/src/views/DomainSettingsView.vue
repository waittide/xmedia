<script setup lang="ts">
import { computed, inject, ref, watch, type Component } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter, type LocationQueryRaw } from 'vue-router'
import {
  LuAlertCircle,
  LuGlobe,
  LuLibrary,
} from 'vue-icons-plus/lu'
import SettingsDomainDataSourcesTab from '@/components/settings/SettingsDomainDataSourcesTab.vue'
import SettingsLibrariesTab from '@/components/settings/SettingsLibrariesTab.vue'
import { readSingleQuery } from '@/components/settings/sections'
import { WORKSPACE_TOP_BAR_HOST_KEY } from '@/layouts/topBarHost'
import { useAuthStore } from '@/stores/auth'
import { useDomainStore } from '@/stores/domain'
import type { MediaKind } from '@/types/api'

defineOptions({ name: 'DomainSettingsView' })

type DomainSettingsTab = 'sources' | 'libraries'

interface TabItem {
  id: DomainSettingsTab
  label: string
  icon: Component
  adminOnly?: boolean
}

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const authStore = useAuthStore()
const domainStore = useDomainStore()
const hasTopBarHost = inject(WORKSPACE_TOP_BAR_HOST_KEY, false)

const domain = computed<MediaKind>(() => {
  const metaDomain = route.meta.domain
  if (
    metaDomain === 'book' ||
    metaDomain === 'comic' ||
    metaDomain === 'music' ||
    metaDomain === 'video'
  ) {
    return metaDomain
  }
  return domainStore.activeDomain
})

function resolveTabFromQuery(): DomainSettingsTab {
  const raw = readSingleQuery(route.query, 'tab').toLowerCase()
  if ((raw === 'libraries' || raw === 'domain-libraries') && authStore.isAdmin) {
    return 'libraries'
  }
  return 'sources'
}

const activeTab = ref<DomainSettingsTab>(resolveTabFromQuery())
const focusKind = ref<string>(readSingleQuery(route.query, 'kind'))
const errorMsg = ref('')

const tabs = computed<TabItem[]>(() => {
  const all: TabItem[] = [
    {
      id: 'sources',
      label: t('settings.navSources'),
      icon: LuGlobe,
    },
    {
      id: 'libraries',
      label: t('settings.navLibraries'),
      icon: LuLibrary,
      adminOnly: true,
    },
  ]
  return all.filter((item) => !item.adminOnly || authStore.isAdmin)
})

const pageTitle = computed(() => t(`settings.domainSettingsTitle.${domain.value}`))

function syncRoute(tab: DomainSettingsTab): void {
  const query: LocationQueryRaw = {}
  if (tab !== 'sources') {
    query.tab = tab
  }
  void router.replace({
    path: `/${domain.value}/settings`,
    query: Object.keys(query).length > 0 ? query : undefined,
  })
}

function selectTab(tab: DomainSettingsTab): void {
  activeTab.value = tab
  focusKind.value = ''
  errorMsg.value = ''
  syncRoute(tab)
}

watch(
  () => [route.path, route.query.tab, route.query.kind] as const,
  () => {
    activeTab.value = resolveTabFromQuery()
    focusKind.value = readSingleQuery(route.query, 'kind')
    errorMsg.value = ''
  },
)
</script>

<template>
  <div class="px-4 pt-1 pb-6 sm:px-6 sm:pt-3 sm:pb-8 lg:px-8">
    <div class="mx-auto flex w-full max-w-5xl flex-col gap-4 sm:gap-5">
      <!-- Standalone Fallback Title (only when rendered outside WorkspaceLayout) -->
      <h1 v-if="!hasTopBarHost" class="text-title-large truncate text-on-surface">
        {{ pageTitle }}
      </h1>

      <!-- Clean MD3 Secondary Tabs (shown when Admin has both Sources & Libraries) -->
      <div
        v-if="tabs.length > 1"
        role="tablist"
        :aria-label="t('settings.navLabel')"
        class="no-scrollbar flex w-full items-stretch overflow-x-auto overflow-y-hidden border-b border-outline-variant/40 sm:w-auto sm:self-start"
      >
        <button
          v-for="item in tabs"
          :key="item.id"
          type="button"
          role="tab"
          :data-domain-settings-tab="item.id"
          :aria-selected="activeTab === item.id"
          class="md-state text-title-small relative inline-flex h-10 flex-1 shrink-0 cursor-pointer items-center justify-center gap-1.5 px-3 whitespace-nowrap transition-colors duration-150 ease-standard outline-none select-none sm:flex-none sm:px-4"
          :class="
            activeTab === item.id
              ? 'font-medium text-primary'
              : 'text-on-surface-variant hover:text-on-surface'
          "
          @click="selectTab(item.id)"
        >
          <component :is="item.icon" class="h-4 w-4 shrink-0" aria-hidden="true" />
          <span>{{ item.label }}</span>
          <span
            v-if="activeTab === item.id"
            aria-hidden="true"
            class="pointer-events-none absolute right-2 bottom-0 left-2 mx-auto h-[3px] rounded-t-[3px] bg-primary sm:right-3 sm:left-3"
          />
        </button>
      </div>

      <div
        v-if="errorMsg"
        role="alert"
        class="text-body-small flex items-center gap-2 rounded-corner-md bg-error-container px-4 py-3 text-on-error-container"
      >
        <LuAlertCircle class="h-4 w-4 shrink-0" />
        <span>{{ errorMsg }}</span>
      </div>

      <!-- 1. Domain Local Libraries (Admin) -->
      <SettingsLibrariesTab
        v-if="activeTab === 'libraries' && authStore.isAdmin"
        :locked-domain="domain"
        @error="errorMsg = $event"
      />

      <!-- 2. Domain Online Sources & Remote Servers -->
      <SettingsDomainDataSourcesTab
        v-else
        :domain="domain"
        :focus-kind="focusKind"
        hide-domain-selector
        @error="errorMsg = $event"
      />
    </div>
  </div>
</template>
