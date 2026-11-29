<script setup lang="ts">
import { computed, defineAsyncComponent, inject, ref, watch, type Component } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import {
  LuAlertCircle,
  LuChevronRight,
  LuCloud,
  LuGlobe,
  LuHistory,
  LuInfo,
  LuKeyRound,
  LuLibrary,
  LuPalette,
} from 'vue-icons-plus/lu'
import AppearanceSettingsPanel from '@/components/AppearanceSettingsPanel.vue'
import SettingsAccountTab from '@/components/settings/SettingsAccountTab.vue'
import SettingsDomainDataSourcesTab from '@/components/settings/SettingsDomainDataSourcesTab.vue'
import SettingsGeneralTab from '@/components/settings/SettingsGeneralTab.vue'
import SettingsLibrariesTab from '@/components/settings/SettingsLibrariesTab.vue'
import SettingsUsersTab from '@/components/settings/SettingsUsersTab.vue'
import { readSingleQuery } from '@/components/settings/sections'
import { WORKSPACE_TOP_BAR_HOST_KEY } from '@/layouts/topBarHost'
import { getDomainPlugin, isMediaKind } from '@/sources'
import { useAppClientStore } from '@/stores/appServers'
import { useAuthStore } from '@/stores/auth'
import { useDomainStore } from '@/stores/domain'
import type { MediaKind } from '@/types/api'

defineOptions({ name: 'DomainSettingsView' })

const DomainHistoryView = defineAsyncComponent(() => import('@/views/DomainHistoryView.vue'))

export type UnifiedSettingsSection =
  | 'history'
  | 'sources'
  | 'remote'
  | 'libraries'
  | 'appearance'
  | 'account'
  | 'about'

interface SettingsListItem {
  id: UnifiedSettingsSection
  label: string
  summary: string
  icon: Component
}

const VALID_SECTIONS = new Set<UnifiedSettingsSection>([
  'history',
  'sources',
  'remote',
  'libraries',
  'appearance',
  'account',
  'about',
])

function isValidSection(raw: string): raw is UnifiedSettingsSection {
  return VALID_SECTIONS.has(raw as UnifiedSettingsSection)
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

const hasRemoteProtocol = computed(
  () =>
    appClientStore.isStandaloneApp &&
    Boolean(getDomainPlugin(domain.value).onlineSources.remoteProtocol),
)

const domainItems = computed<SettingsListItem[]>(() => {
  const items: SettingsListItem[] = [
    {
      id: 'history',
      label: t(`history.domainTitle.${domain.value}`),
      summary: t('settings.summaryHistory'),
      icon: LuHistory,
    },
    {
      id: 'sources',
      label: t('settings.navDomainDataSources'),
      summary: t('settings.summaryOnlineSources'),
      icon: LuGlobe,
    },
  ]
  if (hasRemoteProtocol.value) {
    items.push({
      id: 'remote',
      label: t('settings.remoteServersTitle'),
      summary: t('settings.summaryRemote'),
      icon: LuCloud,
    })
  }
  if (authStore.isAdmin) {
    items.push({
      id: 'libraries',
      label: t('settings.navDomainLibraries'),
      summary: t('settings.summaryLibraries'),
      icon: LuLibrary,
    })
  }
  return items
})

const generalItems = computed<SettingsListItem[]>(() => [
  {
    id: 'appearance',
    label: t('settings.navAppearance'),
    summary: t('settings.summaryAppearance'),
    icon: LuPalette,
  },
  {
    id: 'account',
    label: t('settings.navAccountSecurity'),
    summary: t('settings.summaryAccount'),
    icon: LuKeyRound,
  },
  {
    id: 'about',
    label: t('settings.navAbout'),
    summary: t('settings.summaryAbout'),
    icon: LuInfo,
  },
])

const allVisibleItems = computed<SettingsListItem[]>(() => [
  ...domainItems.value,
  ...generalItems.value,
])

function resolveExplicitSectionFromRoute(): UnifiedSettingsSection | null {
  const paramRaw = typeof route.params.section === 'string' ? route.params.section.trim() : ''
  if (paramRaw && isValidSection(paramRaw)) {
    if (paramRaw === 'libraries' && !authStore.isAdmin) return null
    if (paramRaw === 'remote' && !hasRemoteProtocol.value) return 'sources'
    return paramRaw
  }

  const rawKind = readSingleQuery(route.query, 'kind').toLowerCase()
  if (rawKind === 'remote') {
    return hasRemoteProtocol.value ? 'remote' : 'sources'
  }

  const rawTab = readSingleQuery(route.query, 'tab').toLowerCase()
  if ((rawTab === 'libraries' || rawTab === 'domain-libraries') && authStore.isAdmin) {
    return 'libraries'
  }
  if (rawTab === 'sources') return 'sources'
  if (rawTab === 'history') return 'history'
  if (rawTab === 'appearance') return 'appearance'
  if (rawTab === 'account' || rawTab === 'profile' || rawTab === 'users') return 'account'
  if (rawTab === 'about' || rawTab === 'general' || rawTab === 'protocols') return 'about'

  return null
}

const explicitSection = computed<UnifiedSettingsSection | null>(() =>
  resolveExplicitSectionFromRoute(),
)

const mobileShowDetail = computed<boolean>(() => explicitSection.value !== null)

const activeSection = computed<UnifiedSettingsSection>(
  () => explicitSection.value ?? 'sources',
)

const activeItem = computed<SettingsListItem>(
  () =>
    allVisibleItems.value.find((item) => item.id === activeSection.value) ??
    domainItems.value[0]!,
)

const errorMsg = ref('')

function openSection(section: UnifiedSettingsSection): void {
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
  <div class="px-4 pt-1 pb-6 sm:px-6 sm:pt-3 sm:pb-8 lg:px-8">
    <div class="mx-auto w-full max-w-6xl">
      <!-- Standalone Fallback Title (only when rendered outside WorkspaceLayout) -->
      <h1 v-if="!hasTopBarHost" class="text-title-large mb-4 truncate text-on-surface">
        {{ mobileShowDetail ? activeItem.label : t(`settings.domainSettingsTitle.${domain}`) }}
      </h1>

      <div class="grid grid-cols-1 gap-4 sm:gap-6 md:grid-cols-[248px_minmax(0,1fr)] md:gap-8">
        <!-- Left / Mobile Master List (Grouped SplicedColumnGroups on <840px, Sticky Rail on >=840px) -->
        <nav
          :aria-label="t('settings.navLabel')"
          class="md:sticky md:top-4 md:self-start"
          :class="mobileShowDetail ? 'hidden md:block' : 'block'"
        >
          <!-- Mobile / Compact Tablet Grouped List (<840px) -->
          <div class="space-y-5 md:hidden">
            <!-- Group 1: Active Domain (History, Online Plugins, Remote, Libraries) -->
            <section class="space-y-2">
              <h2 class="text-label-medium px-2 font-medium text-primary">
                {{ t('settings.groupDomain', { domain: t(`app.domains.${domain}`) }) }}
              </h2>
              <div class="divide-y divide-outline-variant/25 overflow-hidden rounded-corner-xl bg-surface-container-low">
                <button
                  v-for="item in domainItems"
                  :key="`m-dom-${item.id}`"
                  type="button"
                  :data-domain-settings-tab="item.id"
                  class="md-state flex min-h-[64px] w-full cursor-pointer items-center gap-3.5 px-4 py-3 text-left transition-colors duration-150 hover:bg-surface-container"
                  @click="openSection(item.id)"
                >
                  <span class="inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-corner-md bg-secondary-container/70 text-on-secondary-container">
                    <component :is="item.icon" class="h-5 w-5" aria-hidden="true" />
                  </span>
                  <div class="min-w-0 flex-1">
                    <p class="text-body-large truncate font-medium text-on-surface">
                      {{ item.label }}
                    </p>
                    <p class="text-body-small mt-0.5 truncate text-on-surface-variant">
                      {{ item.summary }}
                    </p>
                  </div>
                  <LuChevronRight
                    class="h-4 w-4 shrink-0 text-on-surface-variant"
                    aria-hidden="true"
                  />
                </button>
              </div>
            </section>

            <!-- Group 2: General & System (Appearance, Account, About) -->
            <section class="space-y-2">
              <h2 class="text-label-medium px-2 font-medium text-primary">
                {{ t('settings.groupGeneral') }}
              </h2>
              <div class="divide-y divide-outline-variant/25 overflow-hidden rounded-corner-xl bg-surface-container-low">
                <button
                  v-for="item in generalItems"
                  :key="`m-gen-${item.id}`"
                  type="button"
                  :data-settings-tab="item.id"
                  class="md-state flex min-h-[64px] w-full cursor-pointer items-center gap-3.5 px-4 py-3 text-left transition-colors duration-150 hover:bg-surface-container"
                  @click="openSection(item.id)"
                >
                  <span class="inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-corner-md bg-surface-container-high text-on-surface-variant">
                    <component :is="item.icon" class="h-5 w-5" aria-hidden="true" />
                  </span>
                  <div class="min-w-0 flex-1">
                    <p class="text-body-large truncate font-medium text-on-surface">
                      {{ item.label }}
                    </p>
                    <p class="text-body-small mt-0.5 truncate text-on-surface-variant">
                      {{ item.summary }}
                    </p>
                  </div>
                  <LuChevronRight
                    class="h-4 w-4 shrink-0 text-on-surface-variant"
                    aria-hidden="true"
                  />
                </button>
              </div>
            </section>
          </div>

          <!-- Desktop (>=840px) Grouped Navigation Rail -->
          <div class="hidden flex-col gap-5 md:flex">
            <div class="flex flex-col gap-1">
              <p class="text-label-medium mb-1 px-3 font-medium text-primary">
                {{ t('settings.groupDomain', { domain: t(`app.domains.${domain}`) }) }}
              </p>
              <button
                v-for="item in domainItems"
                :key="`d-dom-${item.id}`"
                type="button"
                :data-domain-settings-tab="item.id"
                :aria-current="activeSection === item.id ? 'page' : undefined"
                class="md-state text-label-large flex h-11 w-full cursor-pointer items-center gap-3 rounded-corner-full px-4 text-left transition-colors"
                :class="
                  activeSection === item.id
                    ? 'bg-secondary-container font-medium text-on-secondary-container'
                    : 'text-on-surface-variant hover:text-on-surface'
                "
                @click="openSection(item.id)"
              >
                <component :is="item.icon" class="h-[18px] w-[18px] shrink-0" aria-hidden="true" />
                <span class="truncate">{{ item.label }}</span>
              </button>
            </div>

            <div class="flex flex-col gap-1">
              <p class="text-label-medium mb-1 px-3 font-medium text-primary">
                {{ t('settings.groupGeneral') }}
              </p>
              <button
                v-for="item in generalItems"
                :key="`d-gen-${item.id}`"
                type="button"
                :data-settings-tab="item.id"
                :aria-current="activeSection === item.id ? 'page' : undefined"
                class="md-state text-label-large flex h-11 w-full cursor-pointer items-center gap-3 rounded-corner-full px-4 text-left transition-colors"
                :class="
                  activeSection === item.id
                    ? 'bg-secondary-container font-medium text-on-secondary-container'
                    : 'text-on-surface-variant hover:text-on-surface'
                "
                @click="openSection(item.id)"
              >
                <component :is="item.icon" class="h-[18px] w-[18px] shrink-0" aria-hidden="true" />
                <span class="truncate">{{ item.label }}</span>
              </button>
            </div>
          </div>
        </nav>

        <!-- Right / Mobile Single-Item Detail Pane (Avoid `.space-y-4` to preserve E2E selectors) -->
        <div
          class="min-w-0 flex-col gap-4 sm:gap-5"
          :class="mobileShowDetail ? 'flex' : 'hidden md:flex'"
        >
          <!-- Desktop Section Heading (omitted for History which has its own rich summary card) -->
          <div v-if="activeSection !== 'history'" class="hidden md:block">
            <h2 class="text-title-large text-on-surface">
              {{ activeItem.label }}
            </h2>
            <p class="text-body-small mt-0.5 text-on-surface-variant">
              {{ activeItem.summary }}
            </p>
          </div>

          <div
            v-if="errorMsg"
            role="alert"
            class="text-body-small flex items-center gap-2 rounded-corner-md bg-error-container px-4 py-3 text-on-error-container"
          >
            <LuAlertCircle class="h-4 w-4 shrink-0" />
            <span>{{ errorMsg }}</span>
          </div>

          <!-- 1. Domain History -->
          <DomainHistoryView
            v-if="activeSection === 'history'"
            embedded
          />

          <!-- 2. Online Plugins -->
          <SettingsDomainDataSourcesTab
            v-else-if="activeSection === 'sources'"
            :domain="domain"
            mode="online"
            hide-domain-selector
            @error="errorMsg = $event"
          />

          <!-- 3. Remote Protocol Servers -->
          <SettingsDomainDataSourcesTab
            v-else-if="activeSection === 'remote'"
            :domain="domain"
            mode="remote"
            hide-domain-selector
            @error="errorMsg = $event"
          />

          <!-- 4. Local Media Libraries (Admin) -->
          <SettingsLibrariesTab
            v-else-if="activeSection === 'libraries' && authStore.isAdmin"
            :locked-domain="domain"
            @error="errorMsg = $event"
          />

          <!-- 5. Appearance & Theme -->
          <div v-else-if="activeSection === 'appearance'" class="flex flex-col gap-4 sm:gap-5">
            <AppearanceSettingsPanel />
          </div>

          <!-- 6. Account & Users -->
          <div v-else-if="activeSection === 'account'" class="flex flex-col gap-4 sm:gap-5">
            <SettingsAccountTab @error="errorMsg = $event" />
            <SettingsUsersTab v-if="authStore.isAdmin" @error="errorMsg = $event" />
          </div>

          <!-- 7. About & System -->
          <SettingsGeneralTab v-else-if="activeSection === 'about'" />
        </div>
      </div>
    </div>
  </div>
</template>
