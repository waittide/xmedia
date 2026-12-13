<script setup lang="ts">
import OptionalFields from '@/components/ui/OptionalFields.vue'
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuAlertCircle,
  LuCheckCircle2,
  LuCloud,
  LuCloudOff,
  LuKeyRound,
  LuLink2Off,
  LuRefreshCw,
  LuServer,
  LuShieldAlert,
} from 'vue-icons-plus/lu'
import {
  appHostApi,
  type AppSyncStatusDto,
  type TestAppSyncResultDto,
} from '@/api/appHost'
import { api } from '@/api/client'
import {
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
  FormField,
  SegmentedControl,
  SimpleSelect,
  Switch,
} from '@/components/ui'
import { useAppClientStore } from '@/stores/appServers'
import { useAuthStore } from '@/stores/auth'
import { useDialogStore } from '@/stores/dialog'
import { useSnackbarStore } from '@/stores/snackbar'
import { useThemeStore } from '@/stores/theme'

const { t } = useI18n()
const appClientStore = useAppClientStore()
const authStore = useAuthStore()
const themeStore = useThemeStore()
const dialogStore = useDialogStore()
const snackbarStore = useSnackbarStore()

const status = ref<AppSyncStatusDto | null>(null)
const loading = ref(false)
const saving = ref(false)
const testing = ref(false)
const syncingNow = ref(false)
const disconnecting = ref(false)

const authMode = ref<'password' | 'api_key'>('password')
const serverUrl = ref('')
const username = ref('')
const password = ref('')
const apiKey = ref('')
const allowInsecureTls = ref(false)
const intervalSecs = ref<string>('300')
const testResult = ref<TestAppSyncResultDto | null>(null)

const authModeOptions = computed(() => [
  { value: 'password' as const, label: t('settings.sync.authModePassword') },
  { value: 'api_key' as const, label: t('settings.sync.authModeApiKey') },
])

const intervalOptions = computed(() => [
  { value: '30', label: t('settings.sync.interval30s') },
  { value: '60', label: t('settings.sync.interval1m') },
  { value: '300', label: t('settings.sync.interval5m') },
  { value: '900', label: t('settings.sync.interval15m') },
  { value: '1800', label: t('settings.sync.interval30m') },
  { value: '3600', label: t('settings.sync.interval1h') },
])

const lastSyncText = computed(() => {
  const ts = status.value?.last_sync_at
  if (!ts) return t('settings.sync.neverSynced')
  const d = new Date(ts * 1000)
  return Number.isNaN(d.getTime()) ? t('settings.sync.neverSynced') : d.toLocaleString()
})

function hydrateFormFromStatus(next: AppSyncStatusDto): void {
  status.value = next
  appClientStore.setSyncStatus(next)
  if (next.server_url) serverUrl.value = next.server_url
  if (next.username) username.value = next.username
  allowInsecureTls.value = next.allow_insecure_tls
  intervalSecs.value = String(next.interval_secs || 300)
}

async function refreshLocalUserPrefs(): Promise<void> {
  try {
    const me = await api.me()
    authStore.setUser(me)
    themeStore.hydrateFromUser(me.preferences)
  } catch {
    // non-blocking
  }
}

async function loadStatus(): Promise<void> {
  loading.value = true
  try {
    const res = await appHostApi.getSyncStatus()
    hydrateFormFromStatus(res)
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    loading.value = false
  }
}

function applySavedHost(url: string): void {
  serverUrl.value = url
  testResult.value = null
}

async function handleTest(): Promise<void> {
  if (testing.value) return
  testing.value = true
  testResult.value = null
  try {
    const res = await appHostApi.testSyncConfig({
      server_url: serverUrl.value.trim() || undefined,
      username: authMode.value === 'password' ? username.value.trim() || undefined : undefined,
      password: authMode.value === 'password' ? password.value || undefined : undefined,
      api_key: authMode.value === 'api_key' ? apiKey.value.trim() || undefined : undefined,
      allow_insecure_tls: allowInsecureTls.value,
    })
    testResult.value = res
    if (res.ok) {
      snackbarStore.show(t('settings.sync.testSuccessToast', { user: res.username || '-' }))
    }
  } catch (err) {
    testResult.value = {
      ok: false,
      error: err instanceof Error ? err.message : String(err),
    }
  } finally {
    testing.value = false
  }
}

async function handleSave(): Promise<void> {
  if (saving.value) return
  saving.value = true
  testResult.value = null
  try {
    const next = await appHostApi.updateSyncConfig({
      server_url: serverUrl.value.trim() || undefined,
      username: authMode.value === 'password' ? username.value.trim() || undefined : undefined,
      password: authMode.value === 'password' ? password.value || undefined : undefined,
      api_key: authMode.value === 'api_key' ? apiKey.value.trim() || undefined : undefined,
      allow_insecure_tls: allowInsecureTls.value,
      interval_secs: Number(intervalSecs.value) || 300,
      enabled: true,
    })
    hydrateFormFromStatus(next)
    password.value = ''
    apiKey.value = ''
    snackbarStore.show(t('settings.sync.savedToast'))
    await handleSyncNow(true)
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    saving.value = false
  }
}

async function handleToggleEnabled(nextEnabled: boolean): Promise<void> {
  if (!status.value?.configured) return
  try {
    const next = await appHostApi.updateSyncConfig({ enabled: nextEnabled })
    hydrateFormFromStatus(next)
    snackbarStore.show(
      nextEnabled ? t('settings.sync.enabledToast') : t('settings.sync.pausedToast'),
    )
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}

async function handleIntervalChange(nextVal: string): Promise<void> {
  intervalSecs.value = nextVal
  if (!status.value?.configured) return
  try {
    const next = await appHostApi.updateSyncConfig({
      interval_secs: Number(nextVal) || 300,
    })
    hydrateFormFromStatus(next)
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}

async function handleSyncNow(silentSuccess = false): Promise<void> {
  if (syncingNow.value) return
  syncingNow.value = true
  try {
    const res = await appHostApi.triggerSyncNow()
    hydrateFormFromStatus(res.status)
    await refreshLocalUserPrefs()
    if (!silentSuccess) {
      snackbarStore.show(
        t('settings.sync.syncCompleteToast', {
          pushed: res.pushed,
          pulled: res.pulled,
        }),
      )
    }
  } catch (err) {
    await loadStatus()
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    syncingNow.value = false
  }
}

async function handleDisconnect(): Promise<void> {
  if (disconnecting.value) return
  const confirmed = await dialogStore.confirm({
    title: t('settings.sync.disconnectTitle'),
    message: t('settings.sync.disconnectConfirm'),
    confirmText: t('settings.sync.disconnectBtn'),
    danger: true,
  })
  if (!confirmed) return
  disconnecting.value = true
  try {
    const next = await appHostApi.clearSyncConfig()
    hydrateFormFromStatus(next)
    serverUrl.value = ''
    username.value = ''
    password.value = ''
    apiKey.value = ''
    testResult.value = null
    snackbarStore.show(t('settings.sync.disconnectedToast'))
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    disconnecting.value = false
  }
}

onMounted(() => {
  void loadStatus()
})
</script>

<template>
  <div class="flex flex-col gap-4 sm:gap-5">
    <!-- Status & Quick Controls Card -->
    <Card>
      <CardHeader class="flex-row flex-wrap items-start justify-between gap-3">
        <div class="min-w-0 flex-1 space-y-1">
          <div class="flex flex-wrap items-center gap-2">
            <CardTitle class="flex items-center gap-2 text-base">
              <LuCloud v-if="status?.enabled" class="size-4 text-primary" />
              <LuCloudOff v-else class="size-4 text-muted-foreground" />
              <span>{{ t('settings.sync.statusTitle') }}</span>
            </CardTitle>
            <Badge v-if="status?.configured && status.enabled" variant="default">
              {{ t('settings.sync.badgeActive') }}
            </Badge>
            <Badge v-else-if="status?.configured" variant="secondary">
              {{ t('settings.sync.badgePaused') }}
            </Badge>
            <Badge v-else variant="outline">
              {{ t('settings.sync.badgeUnconfigured') }}
            </Badge>
          </div>
          <details class="mt-2 text-xs text-muted-foreground">
            <summary class="cursor-pointer py-1">{{ t('common.details') }}</summary>
            <p class="leading-relaxed">{{ t('settings.sync.scopeDescription') }}</p>
          </details>
        </div>

        <div v-if="status?.configured" class="flex items-center gap-2">
          <Button
            size="sm"
            :loading="syncingNow || status.syncing"
            @click="handleSyncNow(false)"
          >
            <LuRefreshCw class="size-3.5" />
            <span>{{ t('settings.sync.syncNowBtn') }}</span>
          </Button>
        </div>
      </CardHeader>

      <CardContent class="space-y-4">
        <div
          v-if="status?.last_error"
          role="alert"
          class="flex items-start gap-2 rounded-md border border-destructive/40 bg-destructive/10 px-3 py-2.5 text-xs text-destructive"
        >
          <LuAlertCircle class="mt-0.5 size-4 shrink-0" />
          <div class="min-w-0 flex-1 break-words">
            <div class="font-medium">{{ t('settings.sync.lastErrorLabel') }}</div>
            <div class="mt-0.5 opacity-90">{{ status.last_error }}</div>
          </div>
        </div>

        <div
          v-if="status?.configured"
          class="grid grid-cols-1 gap-3 rounded-lg border border-border bg-muted/30 p-3.5 text-xs sm:grid-cols-2"
        >
          <div>
            <div class="text-muted-foreground">{{ t('settings.sync.serverLabel') }}</div>
            <div class="mt-0.5 truncate font-medium text-foreground">{{ status.server_url }}</div>
          </div>
          <div>
            <div class="text-muted-foreground">{{ t('settings.sync.accountLabel') }}</div>
            <div class="mt-0.5 flex flex-wrap items-center gap-1.5 font-medium text-foreground">
              <span class="truncate">{{ status.username }}</span>
              <Badge :variant="status.can_upload_media ? 'secondary' : 'outline'" class="text-[10px]">
                {{
                  status.can_upload_media
                    ? t('settings.sync.mediaPushEnabled')
                    : t('settings.sync.mediaPushAdminOnly')
                }}
              </Badge>
            </div>
          </div>
          <div>
            <div class="text-muted-foreground">{{ t('settings.sync.lastSyncLabel') }}</div>
            <div class="mt-0.5 font-medium text-foreground">{{ lastSyncText }}</div>
          </div>
          <div>
            <div class="text-muted-foreground">{{ t('settings.sync.lastStatsLabel') }}</div>
            <div class="mt-0.5 font-medium tabular-nums text-foreground">
              {{
                t('settings.sync.lastStatsValue', {
                  pushed: status.last_pushed,
                  pulled: status.last_pulled,
                  deferred: status.last_deferred,
                })
              }}
            </div>
          </div>
        </div>

        <div
          v-if="status?.configured"
          class="divide-y divide-border rounded-lg border border-border"
        >
          <div class="flex items-center justify-between gap-4 px-3.5 py-3">
            <div class="min-w-0">
              <div class="text-sm font-medium text-foreground">
                {{ t('settings.sync.autoSyncLabel') }}
              </div>
              <div class="text-xs text-muted-foreground">
                {{ t('settings.sync.autoSyncHint') }}
              </div>
            </div>
            <Switch
              :model-value="status.enabled"
              :aria-label="t('settings.sync.autoSyncLabel')"
              @update:model-value="handleToggleEnabled"
            />
          </div>

          <div class="flex flex-wrap items-center justify-between gap-3 px-3.5 py-3">
            <div class="min-w-0">
              <div class="text-sm font-medium text-foreground">
                {{ t('settings.sync.intervalLabel') }}
              </div>
              <div class="text-xs text-muted-foreground">
                {{ t('settings.sync.intervalHint') }}
              </div>
            </div>
            <div class="w-40 shrink-0">
              <SimpleSelect
                :model-value="intervalSecs"
                :options="intervalOptions"
                :aria-label="t('settings.sync.intervalLabel')"
                @update:model-value="handleIntervalChange"
              />
            </div>
          </div>
        </div>
      </CardContent>
    </Card>

    <!-- Server Connection & Credentials Card -->
    <Card>
      <CardHeader>
        <CardTitle class="flex items-center gap-2 text-base">
          <LuServer class="size-4 text-primary" />
          <span>
            {{
              status?.configured
                ? t('settings.sync.updateServerTitle')
                : t('settings.sync.connectServerTitle')
            }}
          </span>
        </CardTitle>
        <CardDescription>
          {{ t('settings.sync.connectServerHint') }}
        </CardDescription>
      </CardHeader>

      <CardContent class="space-y-4">
        <div v-if="appClientStore.savedHosts.length > 0" class="space-y-1.5">
          <div class="text-xs font-medium text-muted-foreground">
            {{ t('settings.sync.savedHostsLabel') }}
          </div>
          <div class="flex flex-wrap gap-1.5">
            <Button
              v-for="host in appClientStore.savedHosts"
              :key="host.hostId"
              variant="outline"
              size="xs"
              class="h-auto min-h-9 max-w-full whitespace-normal wrap-anywhere"
              @click="applySavedHost(host.preferredUrl)"
            >
              <span>{{ host.label ? host.label + ' · ' : '' }}{{ host.preferredUrl }}</span>
            </Button>
          </div>
        </div>

        <FormField
          v-model="serverUrl"
          type="url"
          :label="t('settings.sync.serverUrlLabel')"
          :placeholder="t('settings.sync.serverUrlPlaceholder')"
        />

        <div class="space-y-2">
          <div class="text-xs font-medium text-muted-foreground">
            {{ t('settings.sync.authModeLabel') }}
          </div>
          <SegmentedControl
            v-model="authMode"
            :options="authModeOptions"
            :aria-label="t('settings.sync.authModeLabel')"
          />
        </div>

        <div v-if="authMode === 'password'" class="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <FormField
            v-model="username"
            autocomplete="username"
            :label="t('auth.username')"
            :placeholder="t('auth.usernamePlaceholder')"
          />
          <FormField
            v-model="password"
            type="password"
            autocomplete="current-password"
            :label="t('auth.password')"
            :placeholder="
              status?.configured
                ? t('settings.sync.passwordKeepPlaceholder')
                : t('auth.passwordPlaceholder')
            "
          />
        </div>

        <FormField
          v-else
          v-model="apiKey"
          type="password"
          :label="t('settings.sync.apiKeyLabel')"
          :placeholder="t('settings.sync.apiKeyPlaceholder')"
        />

        <OptionalFields :label="t('settings.connectionOptions')" :summary="allowInsecureTls ? t('repository.insecureBadge') : undefined">
          <div class="flex items-center justify-between gap-4 rounded-lg border border-border px-3.5 py-2.5">
            <div class="flex min-w-0 items-center gap-2">
              <LuShieldAlert class="size-4 shrink-0 text-muted-foreground" />
              <div class="min-w-0">
                <div class="text-sm font-medium text-foreground">
                  {{ t('settings.sync.allowInsecureTlsLabel') }}
                </div>
                <div class="text-xs text-muted-foreground">
                  {{ t('settings.sync.allowInsecureTlsHint') }}
                </div>
              </div>
            </div>
            <Switch
              v-model="allowInsecureTls"
              :aria-label="t('settings.sync.allowInsecureTlsLabel')"
            />
          </div>
        </OptionalFields>

        <div
          v-if="testResult"
          role="status"
          class="flex items-center gap-2 rounded-md border px-3 py-2 text-xs"
          :class="
            testResult.ok
              ? 'border-primary/30 bg-primary/10 text-foreground'
              : 'border-destructive/40 bg-destructive/10 text-destructive'
          "
        >
          <LuCheckCircle2 v-if="testResult.ok" class="size-4 shrink-0 text-primary" />
          <LuAlertCircle v-else class="size-4 shrink-0" />
          <span class="min-w-0 flex-1 break-words">
            {{
              testResult.ok
                ? t('settings.sync.testSuccessToast', { user: testResult.username || '-' })
                : testResult.error || t('common.error')
            }}
          </span>
        </div>

        <div class="flex flex-wrap items-center justify-between gap-2 pt-1">
          <div class="flex flex-wrap items-center gap-2">
            <Button
              variant="outline"
              size="sm"
              :loading="testing"
              :disabled="loading || saving || !serverUrl.trim()"
              @click="handleTest"
            >
              <LuKeyRound class="size-3.5" />
              <span>{{ t('settings.sync.testBtn') }}</span>
            </Button>
            <Button
              size="sm"
              :loading="saving"
              :disabled="loading || !serverUrl.trim()"
              @click="handleSave"
            >
              <LuCloud class="size-3.5" />
              <span>{{ t('settings.sync.saveAndSyncBtn') }}</span>
            </Button>
          </div>

          <Button
            v-if="status?.configured"
            variant="ghost"
            size="sm"
            class="text-destructive hover:bg-destructive/10 hover:text-destructive"
            :loading="disconnecting"
            @click="handleDisconnect"
          >
            <LuLink2Off class="size-3.5" />
            <span>{{ t('settings.sync.disconnectBtn') }}</span>
          </Button>
        </div>
      </CardContent>
    </Card>
  </div>
</template>
