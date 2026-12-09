<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import {
  LuAlertCircle,
  LuArrowRight,
  LuCheck,
  LuCheckCircle2,
  LuFolderOpen,
  LuMonitor,
  LuMoon,
  LuPalette,
  LuRefreshCw,
  LuShieldAlert,
  LuShieldCheck,
  LuSun,
} from 'vue-icons-plus/lu'
import {
  appHostApi,
  type AppPermissionsStatusDto,
  type AppStorageConfigResponse,
} from '@/api/appHost'
import ThemePopover from '@/components/ThemePopover.vue'
import {
  Alert,
  AlertDescription,
  Badge,
  Button,
  Card,
  CardContent,
  Input,
  Label,
} from '@/components/ui'
import { useAppDirectoryPicker } from '@/composables/useAppDirectoryPicker'
import { useAppClientStore } from '@/stores/appServers'
import { useSnackbarStore } from '@/stores/snackbar'
import { useThemeStore } from '@/stores/theme'
import { APP_ICON_PRESETS, type AppIconId } from '@/theme/appIcons'
import { SHADCN_ACCENT_PRESETS, type ThemeMode } from '@/theme/shadcn'

type WizardStep = 1 | 2 | 3
type StorageChoiceMode = 'visible' | 'internal'

const { t } = useI18n()
const router = useRouter()
const appClientStore = useAppClientStore()
const themeStore = useThemeStore()
const snackbarStore = useSnackbarStore()
const { picking, pickDirectory } = useAppDirectoryPicker()

const step = ref<WizardStep>(1)
const errorMsg = ref('')
const saving = ref(false)

const permissions = ref<AppPermissionsStatusDto | null>(null)
const loadingPermissions = ref(false)
const requestingPermission = ref<'storage' | 'notifications' | null>(null)

const storageConfig = ref<AppStorageConfigResponse | null>(null)
const storageMode = ref<StorageChoiceMode>('visible')
const storagePath = ref('')

const isAndroid = computed(
  () => permissions.value?.platform === 'android' || appClientStore.isAndroid,
)

const recommendedDir = computed(
  () =>
    storageConfig.value?.default_storage_dir ||
    permissions.value?.default_storage_dir ||
    appClientStore.defaultStorageDir ||
    '',
)

const themeModes = computed<Array<{ value: ThemeMode; label: string; icon: typeof LuMonitor }>>(() => [
  { value: 'system', label: t('appOnboarding.themeModeSystem'), icon: LuMonitor },
  { value: 'light', label: t('appOnboarding.themeModeLight'), icon: LuSun },
  { value: 'dark', label: t('appOnboarding.themeModeDark'), icon: LuMoon },
])

const previewSubfolders = computed(() => {
  const base = (
    storageMode.value === 'visible'
      ? storagePath.value.trim() || recommendedDir.value
      : storageConfig.value?.fallback_data_dir || ''
  ).replace(/\/+$/, '')
  if (!base) return []
  if (storageMode.value === 'visible') {
    return [
      { key: 'book', path: `${base}/Books` },
      { key: 'comic', path: `${base}/Comics` },
      { key: 'music', path: `${base}/Music` },
      { key: 'video', path: `${base}/Videos` },
    ]
  }
  return [
    { key: 'book', path: `${base}/book/uploads` },
    { key: 'comic', path: `${base}/comic/uploads` },
    { key: 'music', path: `${base}/music/uploads` },
    { key: 'video', path: `${base}/video/uploads` },
  ]
})

function isAccentActive(hex: string): boolean {
  return themeStore.effectiveSeedColor.toLowerCase() === hex.toLowerCase()
}

function selectAccent(hex: string): void {
  if (hex.toLowerCase() === SHADCN_ACCENT_PRESETS[0]!.hex.toLowerCase()) {
    themeStore.resetSeedColor()
  } else {
    themeStore.setSeedColor(hex)
  }
}

function selectAppIcon(id: AppIconId): void {
  themeStore.setAppIcon(id)
}

async function refreshPermissions(): Promise<void> {
  loadingPermissions.value = true
  try {
    permissions.value = await appHostApi.getPermissions()
    if (!storagePath.value && permissions.value.default_storage_dir) {
      storagePath.value = permissions.value.default_storage_dir
    }
  } catch {
    // Non-fatal; fallback values remain usable.
  } finally {
    loadingPermissions.value = false
  }
}

async function loadStorageConfig(): Promise<void> {
  try {
    const cfg = await appHostApi.getStorageConfig()
    storageConfig.value = cfg
    if (cfg.storage_dir) {
      storageMode.value = 'visible'
      storagePath.value = cfg.storage_dir
    } else if (!storagePath.value && cfg.default_storage_dir) {
      storagePath.value = cfg.default_storage_dir
    }
  } catch {
    // Non-fatal; fallback default path remains editable.
  }
}

async function handleRequestPermission(kind: 'storage' | 'notifications'): Promise<void> {
  if (requestingPermission.value) return
  errorMsg.value = ''
  requestingPermission.value = kind
  try {
    const res = await appHostApi.requestPermission(kind)
    permissions.value = res.status
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    requestingPermission.value = null
  }
}

async function handlePickFolder(): Promise<void> {
  errorMsg.value = ''
  const res = await pickDirectory()
  if (res.status === 'selected' && res.path) {
    storageMode.value = 'visible'
    storagePath.value = res.path
  } else if (res.status === 'error' && res.error) {
    errorMsg.value = t('appOnboarding.pickerError', { error: res.error })
  } else if (res.status === 'unsupported') {
    snackbarStore.show(t('appOnboarding.pickerUnsupported'))
  }
}

function applyRecommendedPath(): void {
  if (recommendedDir.value) {
    storageMode.value = 'visible'
    storagePath.value = recommendedDir.value
  }
}

function goStep(next: WizardStep): void {
  errorMsg.value = ''
  step.value = next
  if (next === 2) {
    void refreshPermissions()
  } else if (next === 3) {
    void refreshPermissions()
    void loadStorageConfig()
  }
}

async function handleComplete(): Promise<void> {
  if (saving.value) return
  errorMsg.value = ''
  saving.value = true
  try {
    const nextDir =
      storageMode.value === 'visible' ? (storagePath.value.trim() || recommendedDir.value) : ''
    await appClientStore.completeOnboarding(nextDir)
    snackbarStore.show(t('appOnboarding.completedToast'))
    await router.replace('/')
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    saving.value = false
  }
}

let prevPermCallback: (() => void) | undefined

const onHostPermissionsChanged = (): void => {
  if (prevPermCallback) {
    try {
      prevPermCallback()
    } catch {
      // ignore chained listener
    }
  }
  void refreshPermissions()
}

const onWindowFocus = (): void => {
  if (step.value >= 2) {
    void refreshPermissions()
  }
}

const onVisibilityChange = (): void => {
  if (!document.hidden && step.value >= 2) {
    void refreshPermissions()
  }
}

onMounted(() => {
  prevPermCallback = window.__xmediaPermissionsChanged
  window.__xmediaPermissionsChanged = onHostPermissionsChanged
  window.addEventListener('focus', onWindowFocus)
  document.addEventListener('visibilitychange', onVisibilityChange)
  void refreshPermissions()
  void loadStorageConfig()
})

onBeforeUnmount(() => {
  if (window.__xmediaPermissionsChanged === onHostPermissionsChanged) {
    window.__xmediaPermissionsChanged = prevPermCallback
  }
  window.removeEventListener('focus', onWindowFocus)
  document.removeEventListener('visibilitychange', onVisibilityChange)
})
</script>

<template>
  <div class="safe-pb flex min-h-screen flex-col bg-background text-foreground">
    <header class="safe-pt safe-px border-b border-border/60">
      <div class="flex h-14 items-center justify-between px-4 sm:px-6">
        <div class="flex items-center gap-2.5">
          <img
            :src="themeStore.appIconSrc"
            :alt="t('app.name')"
            class="size-8 rounded-lg object-contain"
          />
          <span class="text-sm font-semibold tracking-tight">{{ t('app.name') }}</span>
        </div>
        <ThemePopover show-language />
      </div>
    </header>

    <main class="flex flex-1 items-center justify-center p-4 sm:p-6">
      <Card class="w-full max-w-lg">
        <CardContent class="p-5 sm:p-6">
          <!-- 3-Step Stepper -->
          <ol
            class="mb-6 grid grid-cols-3 gap-2"
            :aria-label="t('appOnboarding.stepperLabel')"
          >
            <li
              v-for="item in [
                { num: 1 as WizardStep, label: t('appOnboarding.stepTheme') },
                { num: 2 as WizardStep, label: t('appOnboarding.stepPermissions') },
                { num: 3 as WizardStep, label: t('appOnboarding.stepStorage') },
              ]"
              :key="item.num"
              class="flex flex-col gap-1.5"
            >
              <div
                class="h-1.5 rounded-full transition-colors"
                :class="step >= item.num ? 'bg-primary' : 'bg-muted'"
              />
              <button
                type="button"
                class="flex items-center gap-1.5 text-left text-xs font-medium transition-colors"
                :class="
                  step === item.num
                    ? 'text-foreground'
                    : step > item.num
                      ? 'text-primary'
                      : 'text-muted-foreground'
                "
                @click="goStep(item.num)"
              >
                <span
                  class="flex size-4 shrink-0 items-center justify-center rounded-full text-[10px] font-semibold"
                  :class="
                    step >= item.num
                      ? 'bg-primary text-primary-foreground'
                      : 'bg-muted text-muted-foreground'
                  "
                >
                  <LuCheck v-if="step > item.num" class="size-2.5" />
                  <template v-else>{{ item.num }}</template>
                </span>
                <span class="truncate">{{ item.label }}</span>
              </button>
            </li>
          </ol>

          <Alert v-if="errorMsg" variant="destructive" class="mb-5">
            <LuAlertCircle class="size-4" />
            <AlertDescription>{{ errorMsg }}</AlertDescription>
          </Alert>

          <!-- STEP 1: Theme -->
          <template v-if="step === 1">
            <div class="mb-5 flex items-center gap-3">
              <div
                class="flex size-10 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary"
              >
                <LuPalette class="size-5" />
              </div>
              <div class="min-w-0">
                <h1 class="text-base font-semibold tracking-tight">
                  {{ t('appOnboarding.themeTitle') }}
                </h1>
                <p class="text-xs text-muted-foreground">
                  {{ t('appOnboarding.themeSubtitle') }}
                </p>
              </div>
            </div>

            <div class="flex flex-col gap-5">
              <!-- Theme Mode -->
              <div class="space-y-2">
                <Label class="text-xs font-medium text-muted-foreground">
                  {{ t('appOnboarding.themeModeLabel') }}
                </Label>
                <div class="grid grid-cols-3 gap-2.5">
                  <button
                    v-for="mode in themeModes"
                    :key="mode.value"
                    type="button"
                    class="flex flex-col items-center gap-2 rounded-lg border px-3 py-3 text-xs font-medium transition-colors"
                    :class="
                      themeStore.themeMode === mode.value
                        ? 'border-primary bg-primary/8 text-primary'
                        : 'border-border bg-card text-foreground hover:bg-accent/50'
                    "
                    @click="themeStore.setThemeMode(mode.value)"
                  >
                    <component :is="mode.icon" class="size-5" />
                    <span>{{ mode.label }}</span>
                  </button>
                </div>
              </div>

              <!-- Accent Color -->
              <div class="space-y-2">
                <Label class="text-xs font-medium text-muted-foreground">
                  {{ t('appOnboarding.accentColorLabel') }}
                </Label>
                <div class="flex flex-wrap items-center gap-2.5">
                  <button
                    v-for="preset in SHADCN_ACCENT_PRESETS"
                    :key="preset.id"
                    type="button"
                    class="relative flex size-9 items-center justify-center rounded-full border-2 transition-transform hover:scale-105"
                    :class="
                      isAccentActive(preset.hex)
                        ? 'border-foreground ring-2 ring-primary/30'
                        : 'border-transparent'
                    "
                    :style="{ backgroundColor: preset.hex }"
                    :aria-label="preset.id"
                    @click="selectAccent(preset.hex)"
                  >
                    <LuCheck
                      v-if="isAccentActive(preset.hex)"
                      class="size-4 text-white drop-shadow-xs"
                    />
                  </button>
                </div>
              </div>

              <!-- App Icon -->
              <div class="space-y-2">
                <Label class="text-xs font-medium text-muted-foreground">
                  {{ t('appOnboarding.appIconLabel') }}
                </Label>
                <div class="grid grid-cols-4 gap-2">
                  <button
                    v-for="iconPreset in APP_ICON_PRESETS"
                    :key="iconPreset.id"
                    type="button"
                    class="flex flex-col items-center gap-1.5 rounded-lg border p-2.5 transition-colors"
                    :class="
                      themeStore.effectiveAppIcon === iconPreset.id
                        ? 'border-primary bg-primary/8'
                        : 'border-border bg-card hover:bg-accent/50'
                    "
                    @click="selectAppIcon(iconPreset.id)"
                  >
                    <img
                      :src="iconPreset.src"
                      :alt="iconPreset.id"
                      class="size-9 rounded-lg object-contain"
                    />
                  </button>
                </div>
              </div>

              <div class="flex justify-end pt-2">
                <Button class="gap-1.5" @click="goStep(2)">
                  <span>{{ t('appOnboarding.nextBtn') }}</span>
                  <LuArrowRight class="size-4" />
                </Button>
              </div>
            </div>
          </template>

          <!-- STEP 2: Permissions -->
          <template v-else-if="step === 2">
            <div class="mb-5 flex items-center gap-3">
              <div
                class="flex size-10 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary"
              >
                <LuShieldCheck class="size-5" />
              </div>
              <div class="min-w-0">
                <h1 class="text-base font-semibold tracking-tight">
                  {{ t('appOnboarding.permissionsTitle') }}
                </h1>
                <p class="text-xs text-muted-foreground">
                  {{ t('appOnboarding.permissionsSubtitle') }}
                </p>
              </div>
            </div>

            <div class="flex flex-col gap-3.5">
              <!-- Storage Permission Card -->
              <div class="rounded-lg border border-border bg-card p-4">
                <div class="flex items-start justify-between gap-3">
                  <div class="min-w-0 flex-1 space-y-1">
                    <div class="flex flex-wrap items-center gap-2">
                      <span class="text-sm font-medium text-foreground">
                        {{ t('appOnboarding.storagePermTitle') }}
                      </span>
                      <Badge
                        :variant="permissions?.storage_granted ? 'secondary' : 'outline'"
                        class="gap-1 text-[11px]"
                        :class="
                          permissions?.storage_granted
                            ? 'text-emerald-600 dark:text-emerald-400'
                            : 'text-amber-600 dark:text-amber-400'
                        "
                      >
                        <LuCheckCircle2 v-if="permissions?.storage_granted" class="size-3" />
                        <LuShieldAlert v-else class="size-3" />
                        <span>
                          {{
                            permissions?.storage_granted
                              ? isAndroid
                                ? t('appOnboarding.permGranted')
                                : t('appOnboarding.permNotRequired')
                              : t('appOnboarding.permNotGranted')
                          }}
                        </span>
                      </Badge>
                    </div>
                    <p class="text-xs leading-relaxed text-muted-foreground">
                      {{ t('appOnboarding.storagePermDesc') }}
                    </p>
                  </div>
                </div>
                <div v-if="isAndroid && !permissions?.storage_granted" class="mt-3">
                  <Button
                    size="sm"
                    :loading="requestingPermission === 'storage'"
                    @click="handleRequestPermission('storage')"
                  >
                    {{ t('appOnboarding.grantStorageBtn') }}
                  </Button>
                </div>
              </div>

              <!-- Notifications Permission Card -->
              <div class="rounded-lg border border-border bg-card p-4">
                <div class="flex items-start justify-between gap-3">
                  <div class="min-w-0 flex-1 space-y-1">
                    <div class="flex flex-wrap items-center gap-2">
                      <span class="text-sm font-medium text-foreground">
                        {{ t('appOnboarding.notifPermTitle') }}
                      </span>
                      <Badge
                        :variant="
                          permissions?.notifications_granted || !permissions?.notifications_required
                            ? 'secondary'
                            : 'outline'
                        "
                        class="gap-1 text-[11px]"
                        :class="
                          permissions?.notifications_granted || !permissions?.notifications_required
                            ? 'text-emerald-600 dark:text-emerald-400'
                            : 'text-amber-600 dark:text-amber-400'
                        "
                      >
                        <LuCheckCircle2
                          v-if="
                            permissions?.notifications_granted ||
                            !permissions?.notifications_required
                          "
                          class="size-3"
                        />
                        <LuShieldAlert v-else class="size-3" />
                        <span>
                          {{
                            permissions?.notifications_granted
                              ? isAndroid
                                ? t('appOnboarding.permGranted')
                                : t('appOnboarding.permNotRequired')
                              : !permissions?.notifications_required
                                ? t('appOnboarding.permNotRequired')
                                : t('appOnboarding.permNotGranted')
                          }}
                        </span>
                      </Badge>
                    </div>
                    <p class="text-xs leading-relaxed text-muted-foreground">
                      {{ t('appOnboarding.notifPermDesc') }}
                    </p>
                  </div>
                </div>
                <div
                  v-if="
                    isAndroid &&
                    permissions?.notifications_required &&
                    !permissions?.notifications_granted
                  "
                  class="mt-3"
                >
                  <Button
                    size="sm"
                    variant="secondary"
                    :loading="requestingPermission === 'notifications'"
                    @click="handleRequestPermission('notifications')"
                  >
                    {{ t('appOnboarding.grantNotifBtn') }}
                  </Button>
                </div>
              </div>

              <div v-if="isAndroid" class="flex justify-end">
                <Button
                  size="sm"
                  variant="ghost"
                  class="gap-1.5 text-xs text-muted-foreground"
                  :loading="loadingPermissions"
                  @click="refreshPermissions"
                >
                  <LuRefreshCw class="size-3.5" />
                  <span>{{ t('appOnboarding.refreshPermBtn') }}</span>
                </Button>
              </div>

              <div class="flex items-center justify-between gap-2 pt-2">
                <Button variant="ghost" @click="goStep(1)">
                  {{ t('appOnboarding.prevBtn') }}
                </Button>
                <div class="flex items-center gap-2">
                  <Button
                    v-if="isAndroid && !permissions?.storage_granted"
                    variant="outline"
                    @click="goStep(3)"
                  >
                    {{ t('appOnboarding.skipPermissionsBtn') }}
                  </Button>
                  <Button class="gap-1.5" @click="goStep(3)">
                    <span>{{ t('appOnboarding.nextBtn') }}</span>
                    <LuArrowRight class="size-4" />
                  </Button>
                </div>
              </div>
            </div>
          </template>

          <!-- STEP 3: Storage Directory -->
          <template v-else>
            <div class="mb-5 flex items-center gap-3">
              <div
                class="flex size-10 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary"
              >
                <LuFolderOpen class="size-5" />
              </div>
              <div class="min-w-0">
                <h1 class="text-base font-semibold tracking-tight">
                  {{ t('appOnboarding.storageTitle') }}
                </h1>
                <p class="text-xs text-muted-foreground">
                  {{ t('appOnboarding.storageSubtitle') }}
                </p>
              </div>
            </div>

            <div class="flex flex-col gap-4">
              <!-- Visible Storage Mode Option -->
              <div
                class="rounded-lg border p-4 transition-colors"
                :class="
                  storageMode === 'visible'
                    ? 'border-primary bg-primary/5'
                    : 'border-border bg-card'
                "
              >
                <button
                  type="button"
                  class="flex w-full items-start gap-3 text-left"
                  @click="storageMode = 'visible'"
                >
                  <span
                    class="mt-0.5 flex size-4 shrink-0 items-center justify-center rounded-full border"
                    :class="
                      storageMode === 'visible'
                        ? 'border-primary bg-primary text-primary-foreground'
                        : 'border-muted-foreground/50'
                    "
                  >
                    <LuCheck v-if="storageMode === 'visible'" class="size-2.5" />
                  </span>
                  <div class="min-w-0 flex-1">
                    <div class="text-sm font-medium text-foreground">
                      {{ t('appOnboarding.storageModeVisibleTitle') }}
                    </div>
                    <p class="mt-0.5 text-xs text-muted-foreground">
                      {{ t('appOnboarding.storageModeVisibleDesc') }}
                    </p>
                  </div>
                </button>

                <div v-if="storageMode === 'visible'" class="mt-4 space-y-3 pl-7">
                  <div
                    v-if="isAndroid && !permissions?.storage_granted"
                    class="flex flex-col gap-2 rounded-md border border-amber-500/40 bg-amber-500/10 p-3 text-xs text-amber-800 dark:text-amber-200"
                  >
                    <p>{{ t('appOnboarding.storagePermWarning') }}</p>
                    <div>
                      <Button
                        size="sm"
                        variant="secondary"
                        :loading="requestingPermission === 'storage'"
                        @click="handleRequestPermission('storage')"
                      >
                        {{ t('appOnboarding.grantStorageBtn') }}
                      </Button>
                    </div>
                  </div>

                  <div class="space-y-1.5">
                    <Label for="onboarding-storage-path" class="text-xs">
                      {{ t('appOnboarding.storagePathLabel') }}
                    </Label>
                    <div class="flex flex-col gap-2 sm:flex-row">
                      <Input
                        id="onboarding-storage-path"
                        v-model="storagePath"
                        class="font-mono text-xs"
                        :placeholder="
                          recommendedDir || t('appOnboarding.storagePathPlaceholder')
                        "
                      />
                      <Button
                        v-if="isAndroid"
                        type="button"
                        variant="secondary"
                        class="shrink-0 gap-1.5"
                        :loading="picking"
                        @click="handlePickFolder"
                      >
                        <LuFolderOpen class="size-4" />
                        <span>
                          {{
                            picking
                              ? t('appOnboarding.pickingFolderBtn')
                              : t('appOnboarding.pickFolderBtn')
                          }}
                        </span>
                      </Button>
                    </div>
                    <div
                      v-if="recommendedDir && storagePath.trim() !== recommendedDir"
                      class="flex justify-end"
                    >
                      <button
                        type="button"
                        class="text-xs text-primary hover:underline"
                        @click="applyRecommendedPath"
                      >
                        {{ t('appOnboarding.useRecommendedBtn') }}: {{ recommendedDir }}
                      </button>
                    </div>
                  </div>

                  <div
                    v-if="previewSubfolders.length"
                    class="rounded-md bg-muted/50 px-3 py-2.5 text-[11px]"
                  >
                    <div class="mb-1.5 font-medium text-muted-foreground">
                      {{ t('appOnboarding.subfoldersPreviewTitle') }}
                    </div>
                    <ul class="space-y-1 font-mono text-foreground/85">
                      <li
                        v-for="sub in previewSubfolders"
                        :key="sub.key"
                        class="break-all"
                      >
                        {{ sub.path }}
                      </li>
                    </ul>
                  </div>
                </div>
              </div>

              <!-- Internal Storage Mode Option -->
              <div
                class="rounded-lg border p-4 transition-colors"
                :class="
                  storageMode === 'internal'
                    ? 'border-primary bg-primary/5'
                    : 'border-border bg-card'
                "
              >
                <button
                  type="button"
                  class="flex w-full items-start gap-3 text-left"
                  @click="storageMode = 'internal'"
                >
                  <span
                    class="mt-0.5 flex size-4 shrink-0 items-center justify-center rounded-full border"
                    :class="
                      storageMode === 'internal'
                        ? 'border-primary bg-primary text-primary-foreground'
                        : 'border-muted-foreground/50'
                    "
                  >
                    <LuCheck v-if="storageMode === 'internal'" class="size-2.5" />
                  </span>
                  <div class="min-w-0 flex-1">
                    <div class="text-sm font-medium text-foreground">
                      {{ t('appOnboarding.storageModeInternalTitle') }}
                    </div>
                    <p class="mt-0.5 text-xs text-muted-foreground">
                      {{ t('appOnboarding.storageModeInternalDesc') }}
                    </p>
                  </div>
                </button>
              </div>

              <div class="flex items-center justify-between gap-2 pt-2">
                <Button variant="ghost" :disabled="saving" @click="goStep(2)">
                  {{ t('appOnboarding.prevBtn') }}
                </Button>
                <Button :loading="saving" @click="handleComplete">
                  {{
                    saving
                      ? t('appOnboarding.savingBtn')
                      : t('appOnboarding.finishBtn')
                  }}
                </Button>
              </div>
            </div>
          </template>
        </CardContent>
      </Card>
    </main>
  </div>
</template>
