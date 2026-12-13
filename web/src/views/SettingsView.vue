<script setup lang="ts">
import { computed, inject, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import { LuAlertCircle, LuChevronRight } from 'vue-icons-plus/lu'
import AppearanceSettingsPanel from '@/components/AppearanceSettingsPanel.vue'
import SettingsAccountTab from '@/components/settings/SettingsAccountTab.vue'
import SettingsGeneralTab from '@/components/settings/SettingsGeneralTab.vue'
import SettingsScraperTab from '@/components/settings/SettingsScraperTab.vue'
import SettingsSyncTab from '@/components/settings/SettingsSyncTab.vue'
import SettingsUsersTab from '@/components/settings/SettingsUsersTab.vue'
import {
  hasExplicitSectionInRoute,
  resolveSectionFromRoute,
  SETTINGS_SECTIONS,
  type SettingsSection,
  type SettingsSectionDef,
} from '@/components/settings/sections'
import { WORKSPACE_TOP_BAR_HOST_KEY } from '@/layouts/topBarHost'
import { useAppClientStore } from '@/stores/appServers'
import { useAuthStore } from '@/stores/auth'

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const appClientStore = useAppClientStore()
const authStore = useAuthStore()
const hasTopBarHost = inject(WORKSPACE_TOP_BAR_HOST_KEY, false)

const visibleSections = computed<SettingsSectionDef[]>(() =>
  SETTINGS_SECTIONS.filter((item) => {
    if (item.adminOnly && !authStore.isAdmin) return false
    if (appClientStore.isStandaloneApp && (item.id === 'account' || item.id === 'users')) return false
    if (!appClientStore.isStandaloneApp && item.id === 'sync') return false
    return true
  }),
)

const activeSection = ref<SettingsSection>(resolveSectionFromRoute(route))
const mobileShowDetail = ref<boolean>(hasExplicitSectionInRoute(route))
const errorMsg = ref('')

const activeSectionDef = computed<SettingsSectionDef>(
  () => SETTINGS_SECTIONS.find((s) => s.id === activeSection.value) ?? SETTINGS_SECTIONS[0]!,
)

function sectionLabel(item: SettingsSectionDef): string {
  return t(item.labelKey)
}

function syncRoute(section: SettingsSection): void {
  void router.push({ path: `/settings/${section}` })
}

function applyRouteState(): void {
  activeSection.value = resolveSectionFromRoute(route)
  mobileShowDetail.value = hasExplicitSectionInRoute(route)
}

onMounted(() => {
  applyRouteState()
})

watch(
  () => [route.params.section, route.params.userId, route.query.tab] as const,
  () => {
    errorMsg.value = ''
    applyRouteState()
  },
)

function selectSection(section: SettingsSection): void {
  activeSection.value = section
  mobileShowDetail.value = true
  errorMsg.value = ''
  syncRoute(section)
}
</script>

<template>
  <div class="px-4 pt-3 pb-6 sm:px-6 sm:pt-3 sm:pb-8 md:pt-4 lg:px-8">
    <div class="mx-auto w-full max-w-7xl">
      <!-- Standalone Fallback Header (when rendered outside WorkspaceLayout) -->
      <div v-if="!hasTopBarHost" class="mb-4">
        <h1 class="text-xl font-semibold tracking-tight text-foreground">
          {{ t('settings.title') }}
        </h1>
      </div>

      <!-- Single-Level List-Detail Grid -->
      <div class="grid grid-cols-1 gap-4 sm:gap-6 md:grid-cols-[224px_minmax(0,1fr)] md:gap-8">
        <!-- Left List Pane: Desktop sticky nav / Mobile SplicedColumnGroup -->
        <nav
          :aria-label="t('settings.navLabel')"
          class="md:sticky md:top-4 md:self-start"
          :class="mobileShowDetail ? 'hidden md:block' : 'block'"
        >
          <!-- Mobile Spliced Single-Line Settings Group (<840px) -->
          <div class="divide-y divide-border overflow-hidden rounded-lg bg-card border border-border md:hidden">
            <button
              v-for="item in visibleSections"
              :key="`mobile-${item.id}`"
              type="button"
              class="flex h-12 w-full cursor-pointer items-center gap-3 px-4 text-left"
              :class="
                activeSection === item.id && mobileShowDetail
                  ? 'bg-accent text-accent-foreground'
                  : 'text-foreground hover:bg-accent'
              "
              @click="selectSection(item.id)"
            >
              <component
                :is="item.icon"
                class="h-5 w-5 shrink-0 text-primary"
                aria-hidden="true"
              />
              <span class="text-sm font-medium min-w-0 flex-1 truncate text-foreground">
                {{ sectionLabel(item) }}
              </span>
              <LuChevronRight class="h-4 w-4 shrink-0 text-muted-foreground" aria-hidden="true" />
            </button>
          </div>

          <!-- Desktop Single-Level Rail (>=840px) -->
          <div class="hidden flex-col gap-1 md:flex">
            <button
              v-for="item in visibleSections"
              :key="item.id"
              :data-settings-tab="item.testId"
              type="button"
              :aria-current="activeSection === item.id ? 'page' : undefined"
              class="text-sm font-medium flex h-9 w-full cursor-pointer items-center gap-3 rounded-md px-4 text-left transition-colors"
              :class="
                activeSection === item.id
                  ? 'bg-accent font-medium text-accent-foreground'
                  : 'text-muted-foreground hover:text-foreground'
              "
              @click="selectSection(item.id)"
            >
              <component :is="item.icon" class="h-[18px] w-[18px] shrink-0" />
              <span class="truncate">{{ sectionLabel(item) }}</span>
            </button>
          </div>
        </nav>

        <!-- Right Detail Pane (Avoid `.space-y-4` to prevent E2E selector collision with source import form) -->
        <div
          class="min-w-0 flex-col gap-4 sm:gap-6"
          :class="mobileShowDetail ? 'flex' : 'hidden md:flex'"
        >
          <!-- Desktop Active Section Header (minimal single-line, no redundant subtitle) -->
          <h2 class="text-xl font-semibold tracking-tight hidden text-foreground md:block">
            {{ sectionLabel(activeSectionDef) }}
          </h2>

          <div
            v-if="errorMsg"
            role="alert"
            class="text-xs flex items-center gap-2 rounded-md border border-destructive/40 bg-destructive/10 px-4 py-3 text-destructive"
          >
            <LuAlertCircle class="h-4 w-4 shrink-0" />
            <span>{{ errorMsg }}</span>
          </div>

          <!-- 1. Appearance -->
          <div v-if="activeSection === 'appearance'" class="flex flex-col gap-4 sm:gap-5">
            <AppearanceSettingsPanel />
          </div>

          <!-- 2. Account & Security (Web mode only; omitted in Standalone App) -->
          <div
            v-else-if="activeSection === 'account' && !appClientStore.isStandaloneApp"
            class="flex flex-col gap-4 sm:gap-5"
          >
            <SettingsAccountTab @error="errorMsg = $event" />
          </div>
          <SettingsUsersTab
            :key="String(route.params.userId ?? '')"
            v-else-if="activeSection === 'users' && authStore.isAdmin && !appClientStore.isStandaloneApp"
            @error="errorMsg = $event"
          />

          <!-- 2.5 Metadata Scraper Center (Admin only) -->
          <SettingsScraperTab
            v-else-if="activeSection === 'scraper'"
          />

          <!-- 3. Server Sync (Standalone App mode only) -->
          <SettingsSyncTab
            v-else-if="activeSection === 'sync' && appClientStore.isStandaloneApp"
          />

          <!-- 4. About & System Info -->
          <SettingsGeneralTab v-else-if="activeSection === 'about'" />
        </div>
      </div>
    </div>
  </div>
</template>
