<script setup lang="ts">
import OptionalFields from '@/components/ui/OptionalFields.vue'
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import {
  LuArrowLeft,
  LuDatabase,
  LuExternalLink,
  LuLock,
  LuRefreshCw,
  LuSave,
  LuTrash2,
} from 'vue-icons-plus/lu'
import {
  scraperApi,
  type ProviderConfigOverrideDto,
  type ProviderStatusDto,
  type PublicScraperSettingsDto,
  type ScrapeCacheEntryDto,
  type ScrapeProviderCacheDto,
  type ScrapeTargetKind,
  type UpdateScraperSettingsInput,
} from '@/api/scraper'
import {
  Badge,
  Button,
  Card,
  FormField,
  EmptyState,
  SimpleSelect,
  Switch,
} from '@/components/ui'
import { useAuthStore } from '@/stores/auth'
import { useSnackbarStore } from '@/stores/snackbar'
import { formatBytes } from '@/utils/format'

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const authStore = useAuthStore()
const snackbar = useSnackbarStore()

const providerId = computed(() => {
  const raw = route.params.providerId
  return typeof raw === 'string' ? raw.trim() : ''
})

const loading = ref(false)
const saving = ref(false)
const loadingCache = ref(false)
const clearingCache = ref(false)
const deletingKey = ref<string | null>(null)

const settingsDto = ref<PublicScraperSettingsDto | null>(null)
const provider = ref<ProviderStatusDto | null>(null)
const providerCache = ref<ScrapeProviderCacheDto | null>(null)

// Credential input (only populated on edit; blank keeps existing secret)
const formTmdbKey = ref('')
const formBangumiToken = ref('')
const formQishuiCookie = ref('')

// Per-provider overrides
const formEnabled = ref(true)
const formHttpProxy = ref('')
const formLocale = ref('')
const formTimeoutSecs = ref('')
const formUserAgent = ref('')

const safeWebsite = computed(() => {
  const raw = provider.value?.website?.trim() ?? ''
  return raw.startsWith('https://') || raw.startsWith('http://') ? raw : null
})

const localeOptions = computed(() => [
  {
    value: '',
    label: t('scraper.providerLocaleInherit', {
      locale: settingsDto.value?.default_scrape_locale || 'zh-CN',
    }),
  },
  { value: 'zh-CN', label: '简体中文 (zh-CN)' },
  { value: 'zh-TW', label: '繁體中文 (zh-TW)' },
  { value: 'en-US', label: 'English (en-US)' },
  { value: 'ja-JP', label: '日本語 (ja-JP)' },
])

const proxyPlaceholder = computed(() => {
  const globalProxy = settingsDto.value?.http_proxy?.trim()
  if (globalProxy) {
    return t('scraper.providerProxyInheritPlaceholder', { proxy: globalProxy })
  }
  return t('scraper.providerProxyEmptyPlaceholder')
})

function formatTargetLabel(target: ScrapeTargetKind | null): string {
  switch (target) {
    case 'book':
      return t('app.domains.book')
    case 'comic':
      return t('app.domains.comic')
    case 'music_track':
    case 'music_album':
    case 'lyrics':
      return t('app.domains.music')
    case 'movie':
    case 'tv_show':
      return t('app.domains.video')
    default:
      return ''
  }
}

function formatCacheTime(ms: number): string {
  if (!ms) return ''
  try {
    return new Date(ms).toLocaleString()
  } catch {
    return ''
  }
}

function hydrateForm(s: PublicScraperSettingsDto, prov: ProviderStatusDto | null): void {
  const pid = providerId.value
  const override = s.provider_configs?.[pid]
  formEnabled.value = prov?.enabled ?? override?.enabled ?? true
  formHttpProxy.value = override?.http_proxy ?? ''
  formLocale.value = override?.locale ?? ''
  formTimeoutSecs.value = override?.timeout_secs ? String(override.timeout_secs) : ''
  formUserAgent.value = override?.user_agent ?? ''
  formTmdbKey.value = ''
  formBangumiToken.value = ''
  formQishuiCookie.value = ''
}

async function loadCache(): Promise<void> {
  if (!authStore.isAdmin || !providerId.value) return
  loadingCache.value = true
  try {
    providerCache.value = await scraperApi.getProviderCache(providerId.value)
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    loadingCache.value = false
  }
}

async function loadAll(preserveDraft = false): Promise<void> {
  if (!authStore.isAdmin || !providerId.value) return
  loading.value = true
  try {
    const [s, provs, cache] = await Promise.all([
      scraperApi.getSettings(),
      scraperApi.listProviders(),
      scraperApi.getProviderCache(providerId.value),
    ])
    settingsDto.value = s
    const found = provs.find((p) => p.id === providerId.value) ?? null
    provider.value = found
    providerCache.value = cache
    if (!preserveDraft) hydrateForm(s, found)
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    loading.value = false
  }
}

function goBack(): void {
  void router.push({ path: '/settings/scraper', query: { tab: 'settings' } })
}

async function handleToggleEnabled(next: boolean): Promise<void> {
  if (!providerId.value || !settingsDto.value) return
  formEnabled.value = next
  const existing = settingsDto.value.provider_configs?.[providerId.value] ?? {}
  try {
    await scraperApi.updateSettings({
      provider_configs: {
        [providerId.value]: {
          ...existing,
          enabled: next,
        },
      },
    })
    await loadAll(true)
  } catch (err) {
    formEnabled.value = !next
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}

async function handleSave(): Promise<void> {
  if (saving.value || !providerId.value) return
  saving.value = true
  try {
    const parsedTimeout = Number.parseInt(formTimeoutSecs.value.trim(), 10)
    const override: ProviderConfigOverrideDto = {
      enabled: formEnabled.value,
      http_proxy: formHttpProxy.value.trim() || null,
      locale: formLocale.value.trim() || null,
      timeout_secs:
        Number.isFinite(parsedTimeout) && parsedTimeout > 0
          ? Math.max(5, Math.min(120, parsedTimeout))
          : null,
      user_agent: formUserAgent.value.trim() || null,
    }
    const payload: UpdateScraperSettingsInput = {
      provider_configs: {
        [providerId.value]: override,
      },
    }
    if (providerId.value === 'tmdb' && formTmdbKey.value.trim()) {
      payload.tmdb_api_key = formTmdbKey.value.trim()
    }
    if (providerId.value === 'bangumi' && formBangumiToken.value.trim()) {
      payload.bangumi_access_token = formBangumiToken.value.trim()
    }
    if (providerId.value === 'qishui' && formQishuiCookie.value.trim()) {
      payload.qishui_cookie = formQishuiCookie.value.trim()
    }
    await scraperApi.updateSettings(payload)
    snackbar.show(t('scraper.settingsSavedToast'))
    await loadAll()
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    saving.value = false
  }
}

async function clearCredentialField(
  field: 'tmdb_api_key' | 'bangumi_access_token' | 'qishui_cookie',
): Promise<void> {
  try {
    await scraperApi.updateSettings({ [field]: '' })
    snackbar.show(t('scraper.secretClearedToast'))
    await loadAll()
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}

async function handleClearProviderCache(): Promise<void> {
  if (clearingCache.value || !providerId.value) return
  clearingCache.value = true
  try {
    const res = await scraperApi.clearProviderCache(providerId.value)
    snackbar.show(t('scraper.cacheClearedToast', { count: res.cleared }))
    await loadCache()
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    clearingCache.value = false
  }
}

async function handleDeleteCacheEntry(entry: ScrapeCacheEntryDto): Promise<void> {
  if (deletingKey.value) return
  deletingKey.value = entry.key
  try {
    await scraperApi.deleteCacheEntry(entry.key)
    snackbar.show(t('scraper.cacheEntryDeletedToast'))
    await loadCache()
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    deletingKey.value = null
  }
}

watch(
  providerId,
  () => {
    void loadAll()
  },
  { immediate: true },
)
</script>

<template>
  <div class="px-4 pt-3 pb-6 sm:px-6 sm:pt-3 sm:pb-8 md:pt-4 lg:px-8">
    <div class="mx-auto flex w-full max-w-4xl flex-col gap-4">
      <Card v-if="!authStore.isAdmin" class="p-6 py-14 text-center">
        <div
          class="mx-auto mb-3 flex h-12 w-12 items-center justify-center rounded-lg bg-muted text-muted-foreground"
        >
          <LuLock class="h-5 w-5" />
        </div>
        <p class="text-base font-semibold text-foreground">{{ t('settings.librariesAdminOnly') }}</p>
      </Card>

      <template v-else>
        <Button size="sm" variant="ghost" class="hidden self-start md:inline-flex" @click="goBack">
          <LuArrowLeft />{{ t('scraper.providerSettingsBack') }}
        </Button>

        <Card v-if="!loading && !provider" class="p-6 text-center text-sm text-muted-foreground">
          {{ t('scraper.providerNotFound') }}
        </Card>

        <template v-else-if="provider">
          <!-- Provider Identity Header Card -->
          <Card class="p-4 sm:p-5">
            <div class="space-y-3">
              <div class="flex items-center justify-between gap-2">
                <div class="flex min-w-0 flex-wrap items-center gap-2">
                  <h1 class="text-lg font-semibold text-foreground">{{ provider.name }}</h1>
                  <Badge
                    :variant="
                      !provider.enabled
                        ? 'secondary'
                        : provider.credentials_ready
                          ? 'default'
                          : 'destructive'
                    "
                    class="text-[10px]"
                  >
                    {{
                      !provider.enabled
                        ? t('scraper.providerDisabled')
                        : provider.credentials_ready
                          ? t('scraper.providerReady')
                          : t('scraper.providerNeedsKey')
                    }}
                  </Badge>
                </div>
                <Switch
                  :aria-label="provider.name" :model-value="formEnabled"
                  @update:model-value="handleToggleEnabled(Boolean($event))"
                />
              </div>
              <p class="text-sm leading-relaxed text-muted-foreground">{{ provider.description }}</p>
              <a
                v-if="safeWebsite"
                :href="safeWebsite"
                target="_blank"
                rel="noopener noreferrer"
                class="inline-flex max-w-full items-center gap-1 text-xs text-muted-foreground hover:text-foreground"
              >
                <span class="min-w-0 wrap-anywhere">{{ safeWebsite }}</span>
                <LuExternalLink class="size-3.5 shrink-0" />
              </a>
            </div>
          </Card>

          <!-- Provider Credentials & Overrides Card -->
          <Card class="p-4 sm:p-5">
            <h2 class="mb-4 text-sm font-semibold text-foreground">
              {{ t('scraper.providerConfigTitle') }}
            </h2>

            <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
              <!-- TMDB-specific API key -->
              <div v-if="provider.id === 'tmdb'" class="flex items-end gap-1.5 sm:col-span-2">
                <div class="min-w-0 flex-1">
                  <FormField
                    v-model="formTmdbKey"
                    type="password"
                    :label="t('scraper.tmdbKeyLabel')"
                    :placeholder="
                      settingsDto?.tmdb_api_key_masked || t('scraper.tmdbKeyPlaceholder')
                    "
                  />
                </div>
                <Button
                  v-if="settingsDto?.has_tmdb_api_key"
                  size="sm"
                  variant="ghost"
                  class="mb-0.5 shrink-0 text-muted-foreground hover:text-destructive"
                  @click="clearCredentialField('tmdb_api_key')"
                >
                  {{ t('scraper.clearSecretBtn') }}
                </Button>
              </div>

              <!-- Bangumi-specific Access Token -->
              <div v-if="provider.id === 'bangumi'" class="flex items-end gap-1.5 sm:col-span-2">
                <div class="min-w-0 flex-1">
                  <FormField
                    v-model="formBangumiToken"
                    type="password"
                    :label="t('scraper.bangumiTokenLabel')"
                    :placeholder="
                      settingsDto?.bangumi_token_masked || t('scraper.bangumiTokenPlaceholder')
                    "
                  />
                </div>
                <Button
                  v-if="settingsDto?.has_bangumi_token"
                  size="sm"
                  variant="ghost"
                  class="mb-0.5 shrink-0 text-muted-foreground hover:text-destructive"
                  @click="clearCredentialField('bangumi_access_token')"
                >
                  {{ t('scraper.clearSecretBtn') }}
                </Button>
              </div>

              <!-- Qishui-specific Cookie -->
              <div v-if="provider.id === 'qishui'" class="flex items-end gap-1.5 sm:col-span-2">
                <div class="min-w-0 flex-1">
                  <FormField
                    v-model="formQishuiCookie"
                    type="password"
                    :label="t('scraper.qishuiCookieLabel')"
                    :placeholder="
                      settingsDto?.qishui_cookie_masked || t('scraper.qishuiCookiePlaceholder')
                    "
                  />
                </div>
                <Button
                  v-if="settingsDto?.has_qishui_cookie"
                  size="sm"
                  variant="ghost"
                  class="mb-0.5 shrink-0 text-muted-foreground hover:text-destructive"
                  @click="clearCredentialField('qishui_cookie')"
                >
                  {{ t('scraper.clearSecretBtn') }}
                </Button>
              </div>

              <div>
                <label class="mb-1.5 block text-xs font-medium text-muted-foreground">
                  {{ t('scraper.providerLocaleLabel') }}
                </label>
                <SimpleSelect
                  :model-value="formLocale"
                  :options="localeOptions"
                  @update:model-value="formLocale = String($event)"
                />
              </div>
              <OptionalFields class="sm:col-span-2" :label="t('settings.connectionOptions')">
                <FormField
                  v-model="formHttpProxy"
                  :label="t('scraper.providerProxyLabel')"
                  :placeholder="proxyPlaceholder"
                />
                <FormField
                  v-model="formTimeoutSecs"
                  type="number"
                  :label="t('scraper.providerTimeoutLabel')"
                  :placeholder="t('scraper.providerTimeoutPlaceholder')"
                />
                <FormField
                  v-model="formUserAgent"
                  :label="t('scraper.providerUserAgentLabel')"
                  :placeholder="t('scraper.providerUserAgentPlaceholder')"
                />
              </OptionalFields>
            </div>
          </Card>

          <!-- Per-Provider Cache Entries Card -->
          <OptionalFields :label="t('scraper.providerCacheTitle')" :summary="String(providerCache?.stats.total_entries ?? 0)">
            <div class="flex flex-wrap items-center justify-between gap-2 border-b pb-3"
            >
              <div class="flex flex-wrap items-center gap-2">
                <LuDatabase class="size-4 shrink-0 text-muted-foreground" />
                <span v-if="providerCache" class="text-xs text-muted-foreground">
                  {{
                    t('scraper.cacheSummary', {
                      valid: providerCache.stats.valid_entries,
                      total: providerCache.stats.total_entries,
                      size: formatBytes(providerCache.stats.total_bytes),
                    })
                  }}
                </span>
              </div>
              <div class="flex items-center gap-1.5">
                <Button
                  size="icon-sm"
                  variant="ghost"
                  :disabled="loadingCache"
                  :aria-label="t('common.refresh')"
                  @click="loadCache"
                >
                  <LuRefreshCw class="size-3.5" :class="loadingCache ? 'animate-spin' : ''" />
                </Button>
                <Button
                  size="xs"
                  variant="outline"
                  :loading="clearingCache"
                  :disabled="!providerCache || providerCache.stats.total_entries === 0"
                  @click="handleClearProviderCache"
                >
                  <LuTrash2 v-if="!clearingCache" class="size-3.5 shrink-0" />
                  <span>{{ t('scraper.clearCacheBtn') }}</span>
                </Button>
              </div>
            </div>

            <EmptyState
              v-if="!loadingCache && (providerCache?.entries.length ?? 0) === 0"
              compact
              :icon="LuDatabase"
              :title="t('scraper.providerCacheEmptyTitle')"
              :description="t('scraper.providerCacheEmptyDesc')"
            />

            <ul v-else class="divide-y divide-border">
              <li
                v-for="entry in providerCache?.entries ?? []"
                :key="entry.key"
                class="flex items-center justify-between gap-3 px-4 py-2.5 transition-colors hover:bg-muted/30"
              >
                <div class="min-w-0 flex-1">
                  <div class="flex flex-wrap items-center gap-1.5">
                    <Badge variant="outline" class="text-[10px]">
                      {{
                        entry.entry_kind === 'search'
                          ? t('scraper.cacheKindSearch')
                          : t('scraper.cacheKindDetail')
                      }}
                    </Badge>
                    <Badge v-if="entry.target" variant="secondary" class="text-[10px]">
                      {{ formatTargetLabel(entry.target) }}
                    </Badge>
                    <Badge
                      :variant="entry.expired ? 'destructive' : 'default'"
                      class="text-[10px]"
                    >
                      {{
                        entry.expired
                          ? t('scraper.cacheStatusExpired')
                          : t('scraper.cacheStatusValid')
                      }}
                    </Badge>
                    <span class="truncate text-sm font-medium text-foreground">
                      {{ entry.label }}
                    </span>
                    <span
                      v-if="entry.external_id"
                      class="font-mono text-[11px] text-muted-foreground"
                    >
                      #{{ entry.external_id }}
                    </span>
                  </div>
                  <div class="mt-0.5 flex flex-wrap items-center gap-2 text-[11px] text-muted-foreground">
                    <span v-if="entry.locale">{{ entry.locale }}</span>
                    <span v-if="entry.entry_kind === 'search'">
                      {{ t('scraper.cacheResultCount', { count: entry.result_count }) }}
                    </span>
                    <span class="tabular-nums">{{ formatBytes(entry.bytes) }}</span>
                    <span v-if="entry.created_at_ms" class="tabular-nums">
                      {{ formatCacheTime(entry.created_at_ms) }}
                    </span>
                  </div>
                </div>
                <Button
                  size="icon-sm"
                  variant="ghost"
                  class="shrink-0 text-muted-foreground hover:text-destructive"
                  :title="t('scraper.deleteCacheEntryBtn')"
                  :disabled="deletingKey === entry.key"
                  @click="handleDeleteCacheEntry(entry)"
                >
                  <LuTrash2 class="size-3.5" />
                </Button>
              </li>
            </ul>
          </OptionalFields>
          <div class="sticky bottom-0 z-10 flex justify-end border-t bg-background py-3">
            <Button class="h-11 w-full sm:w-auto" :loading="saving" @click="handleSave">
              <LuSave v-if="!saving" class="size-3.5 shrink-0" />
              <span>{{ t('scraper.saveSettingsBtn') }}</span>
            </Button>
          </div>
        </template>
      </template>
    </div>
  </div>
</template>
