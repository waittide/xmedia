<script setup lang="ts">
import { computed, inject, ref, watch, type Component } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import {
  LuAlertCircle,
  LuChevronRight,
  LuCloud,
  LuDownload,
  LuGlobe,
  LuHistory,
  LuLibrary,
  LuPalette,
  LuRadio,
  LuStore,
} from 'vue-icons-plus/lu'
import DomainAppearancePanel from '@/components/settings/DomainAppearancePanel.vue'
import SettingsDomainDataSourcesTab from '@/components/settings/SettingsDomainDataSourcesTab.vue'
import SettingsDomainPluginsTab from '@/components/settings/SettingsDomainPluginsTab.vue'
import SettingsDomainProtocolsTab from '@/components/settings/SettingsDomainProtocolsTab.vue'
import SettingsDomainStoreTab from '@/components/settings/SettingsDomainStoreTab.vue'
import SettingsLibrariesTab from '@/components/settings/SettingsLibrariesTab.vue'
import { readSingleQuery } from '@/components/settings/sections'
import BookCacheSettingsPanel from '@/domains/book/components/BookCacheSettingsPanel.vue'
import { WORKSPACE_TOP_BAR_HOST_KEY } from '@/layouts/topBarHost'
import { getDomainPlugin, isMediaKind } from '@/sources'
import { useAppClientStore } from '@/stores/appServers'
import { useAuthStore } from '@/stores/auth'
import { useDomainStore } from '@/stores/domain'
import type { MediaKind } from '@/types/api'
import DomainHistoryView from '@/views/DomainHistoryView.vue'

defineOptions({ name: 'DomainSettingsView' })

export type DomainSettingsSection =
  | 'appearance'
  | 'cache'
  | 'history'
  | 'sources'
  | 'store'
  | 'repositories'
  | 'protocols'
  | 'libraries'

interface SettingsListItem {
  id: DomainSettingsSection
  label: string
  summary: string
  icon: Component
}

const VALID_SECTIONS = new Set<DomainSettingsSection>([
  'appearance',
  'cache',
  'history',
  'sources',
  'store',
  'repositories',
  'protocols',
  'libraries',
])

function isValidSection(raw: string): raw is DomainSettingsSection {
  return VALID_SECTIONS.has(raw as DomainSettingsSection)
}

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const authStore = useAuthStore()
const appClientStore = useAppClientStore()
const domainStore = useDomainStore()
const hasTopBarHost = inject(WORKSPACE_TOP_BAR_HOST_KEY, false)

const domain = computed<MediaKind>(() => {
  const metaDomain = route.meta.domain
  if (isMediaKind(metaDomain)) return metaDomain
  return domainStore.activeDomain
})

const hasRepositoryProtocol = computed(
  () =>
    appClientStore.isStandaloneApp &&
    Boolean(getDomainPlugin(domain.value).onlineSources.repositoryProtocol),
)

const hasStoreSupport = computed(() => {
  const adapter = getDomainPlugin(domain.value).onlineSources.getAdapter()
  return (
    typeof adapter.fetchRepoCatalog === 'function' &&
    typeof adapter.installRepoPlugins === 'function'
  )
})

const domainItems = computed<SettingsListItem[]>(() => {
  const items: SettingsListItem[] = [
    {
      id: 'appearance',
      label: t('settings.navDomainAppearance'),
      summary:
        domain.value === 'book'
          ? t('settings.summaryBookReading')
          : t('settings.displayModeHint'),
      icon: LuPalette,
    },
  ]
  if (domain.value === 'book') {
    items.push({
      id: 'cache',
      label: t('settings.navDomainCache'),
      summary: t('settings.summaryBookCache'),
      icon: LuDownload,
    })
  }
  items.push(
    {
      id: 'history',
      label: t('settings.navDomainHistory'),
      summary: t('settings.summaryHistory'),
      icon: LuHistory,
    },
    {
      id: 'sources',
      label: t('settings.navDomainPlugins'),
      summary: t('settings.summaryOnlineSources'),
      icon: LuGlobe,
    },
  )
  if (hasStoreSupport.value) {
    items.push({
      id: 'store',
      label: t('settings.navDomainStore'),
      summary: t('settings.summaryPluginStore'),
      icon: LuStore,
    })
  }
  if (hasRepositoryProtocol.value) {
    items.push({
      id: 'repositories',
      label: t('settings.navDomainRepositories'),
      summary: t('settings.summaryRepositories'),
      icon: LuCloud,
    })
  }
  if (!appClientStore.isStandaloneApp) {
    items.push({
      id: 'protocols',
      label: t('settings.navDomainProtocols'),
      summary: t('settings.protocolsGuideDesc'),
      icon: LuRadio,
    })
  }
  if (authStore.isAdmin) {
    items.push({
      id: 'libraries',
      label: t('settings.navDomainLocalLibs'),
      summary: t('settings.summaryLibraries'),
      icon: LuLibrary,
    })
  }
  return items
})

function resolveExplicitSectionFromRoute(): DomainSettingsSection | null {
  const paramRaw = typeof route.params.section === 'string' ? route.params.section.trim() : ''
  if (paramRaw === 'reading' || paramRaw === 'preferences') {
    return 'appearance'
  }
  if (paramRaw === 'remote') {
    return hasRepositoryProtocol.value ? 'repositories' : 'sources'
  }
  if (paramRaw && isValidSection(paramRaw)) {
    if (paramRaw === 'cache' && domain.value !== 'book') {
      return null
    }
    if (paramRaw === 'libraries' && !authStore.isAdmin) return null
    if (paramRaw === 'store' && !hasStoreSupport.value) return 'sources'
    if (paramRaw === 'repositories' && !hasRepositoryProtocol.value) return 'sources'
    if (paramRaw === 'protocols' && appClientStore.isStandaloneApp) return null
    return paramRaw
  }

  const rawKind = readSingleQuery(route.query, 'kind').toLowerCase()
  if (rawKind === 'remote' || rawKind === 'repositories') {
    return hasRepositoryProtocol.value ? 'repositories' : 'sources'
  }

  const rawTab = readSingleQuery(route.query, 'tab').toLowerCase()
  if (rawTab === 'appearance' || rawTab === 'reading' || rawTab === 'preferences') {
    return 'appearance'
  }
  if (rawTab === 'cache' && domain.value === 'book') {
    return 'cache'
  }
  if ((rawTab === 'libraries' || rawTab === 'domain-libraries') && authStore.isAdmin) {
    return 'libraries'
  }
  if (rawTab === 'store' && hasStoreSupport.value) return 'store'
  if (rawTab === 'sources') return 'sources'
  if (rawTab === 'history') return 'history'
  if (rawTab === 'protocols' && !appClientStore.isStandaloneApp) return 'protocols'

  return null
}

const explicitSection = computed<DomainSettingsSection | null>(() =>
  resolveExplicitSectionFromRoute(),
)

const mobileShowDetail = computed<boolean>(() => explicitSection.value !== null)

const activeSection = computed<DomainSettingsSection>(
  () => explicitSection.value ?? 'appearance',
)

const activeItem = computed<SettingsListItem>(
  () =>
    domainItems.value.find((item) => item.id === activeSection.value) ??
    domainItems.value[0]!,
)

const errorMsg = ref('')

function openSection(section: DomainSettingsSection): void {
  errorMsg.value = ''
  void router.push({ path: `/${domain.value}/settings/${section}` })
}

watch(
  () => [route.fullPath, domain.value] as const,
  () => {
    errorMsg.value = ''
  },
)
</script>

<template>
  <div class="px-4 pt-1 pb-6 sm:px-6 sm:pt-3 sm:pb-8 md:pt-4 lg:px-8">
    <div class="mx-auto w-full max-w-7xl">
      <!-- Standalone Fallback Title (only when rendered outside WorkspaceLayout) -->
      <h1 v-if="!hasTopBarHost" class="text-xl font-semibold tracking-tight mb-4 truncate text-foreground">
        {{ mobileShowDetail ? activeItem.label : t(`settings.domainSettingsTitle.${domain}`) }}
      </h1>

      <div class="grid grid-cols-1 gap-4 sm:gap-6 md:grid-cols-[240px_minmax(0,1fr)] md:gap-8">
        <!-- Left / Mobile Master List (SplicedColumnGroup on <840px, Sticky Rail on >=840px) -->
        <nav
          :aria-label="t('settings.navLabel')"
          class="md:sticky md:top-4 md:self-start"
          :class="mobileShowDetail ? 'hidden md:block' : 'block'"
        >
          <!-- Mobile / Compact Tablet Single-Line List (<840px) -->
          <div class="divide-y divide-border overflow-hidden rounded-lg bg-card border border-border md:hidden">
            <button
              v-for="item in domainItems"
              :key="`m-dom-${item.id}`"
              type="button"
              :data-domain-settings-tab="item.id"
              class="flex h-12 w-full cursor-pointer items-center gap-3 px-4 text-left transition-colors duration-150 hover:bg-accent"
              @click="openSection(item.id)"
            >
              <component
                :is="item.icon"
                class="h-5 w-5 shrink-0 text-primary"
                aria-hidden="true"
              />
              <span class="text-sm font-medium min-w-0 flex-1 truncate text-foreground">
                {{ item.label }}
              </span>
              <LuChevronRight
                class="h-4 w-4 shrink-0 text-muted-foreground"
                aria-hidden="true"
              />
            </button>
          </div>

          <!-- Desktop (>=840px) Single-Level Domain Rail -->
          <div class="hidden flex-col gap-1 md:flex">
            <button
              v-for="item in domainItems"
              :key="`d-dom-${item.id}`"
              type="button"
              :data-domain-settings-tab="item.id"
              :aria-current="activeSection === item.id ? 'page' : undefined"
              class="text-sm font-medium flex h-9 w-full cursor-pointer items-center gap-3 rounded-md px-4 text-left transition-colors"
              :class="
                activeSection === item.id
                  ? 'bg-accent font-medium text-accent-foreground'
                  : 'text-muted-foreground hover:text-foreground'
              "
              @click="openSection(item.id)"
            >
              <component :is="item.icon" class="h-[18px] w-[18px] shrink-0" aria-hidden="true" />
              <span class="truncate">{{ item.label }}</span>
            </button>
          </div>
        </nav>

        <!-- Right / Mobile Single-Item Detail Pane (Avoid `.space-y-4` to preserve E2E selectors) -->
        <div
          class="min-w-0 flex-col gap-4 sm:gap-5"
          :class="mobileShowDetail ? 'flex' : 'hidden md:flex'"
        >
          <!-- Desktop Section Heading (minimal single-line; omitted for History) -->
          <h2
            v-if="activeSection !== 'history'"
            class="text-xl font-semibold tracking-tight hidden text-foreground md:block"
          >
            {{ activeItem.label }}
          </h2>

          <div
            v-if="errorMsg"
            role="alert"
            class="text-xs flex items-center gap-2 rounded-md border border-destructive/40 bg-destructive/10 px-4 py-3 text-destructive"
          >
            <LuAlertCircle class="h-4 w-4 shrink-0" />
            <span>{{ errorMsg }}</span>
          </div>

          <!-- 0a. Domain Appearance (Display Mode for all domains + Reading Schemes for Book) -->
          <DomainAppearancePanel
            v-if="activeSection === 'appearance'"
            :domain="domain"
          />

          <!-- 0b. Book Cache Settings -->
          <BookCacheSettingsPanel
            v-else-if="activeSection === 'cache' && domain === 'book'"
          />

          <!-- 1. Domain History -->
          <DomainHistoryView
            v-else-if="activeSection === 'history'"
            embedded
          />

          <!-- 2. Installed Online Plugins Management -->
          <SettingsDomainPluginsTab
            v-else-if="activeSection === 'sources'"
            :domain="domain"
            @error="errorMsg = $event"
          />

          <!-- 2b. Plugin Store & Store Repositories -->
          <SettingsDomainStoreTab
            v-else-if="activeSection === 'store' && hasStoreSupport"
            :domain="domain"
          />

          <!-- 3. Remote Protocol Repositories -->
          <SettingsDomainDataSourcesTab
            v-else-if="activeSection === 'repositories'"
            :domain="domain"
          />

          <!-- 3b. Open Protocols (Server mode; scoped to current domain) -->
          <SettingsDomainProtocolsTab
            v-else-if="activeSection === 'protocols' && !appClientStore.isStandaloneApp"
            :domain="domain"
          />

          <!-- 4. Local Media Libraries (Admin) -->
          <SettingsLibrariesTab
            v-else-if="activeSection === 'libraries' && authStore.isAdmin"
            :locked-domain="domain"
            @error="errorMsg = $event"
          />
        </div>
      </div>
    </div>
  </div>
</template>
