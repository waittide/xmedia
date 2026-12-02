<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import {
  LuAlertCircle,
  LuArrowRight,
  LuCheck,
  LuCheckCircle2,
  LuEye,
  LuEyeOff,
  LuFolderOpen,
  LuLayers,
  LuLibrary,
  LuRefreshCw,
  LuSkipForward,
  LuSparkles,
  LuUserPlus,
} from 'vue-icons-plus/lu'
import { api } from '@/api/client'
import ThemePopover from '@/components/ThemePopover.vue'
import { DOMAIN_ICONS, resolveLibraryRoute } from '@/components/settings/sections'
import {
  Alert,
  AlertDescription,
  Badge,
  Button,
  Card,
  CardContent,
  Input,
  Label,
  Progress,
} from '@/components/ui'
import { localizeApiErrorMessage } from '@/i18n/apiErrors'
import { useAuthStore } from '@/stores/auth'
import { useDomainStore } from '@/stores/domain'
import { useEventsStore } from '@/stores/events'
import type { CoreLibraryDto, MediaKind } from '@/types/api'

type OnboardingStep = 1 | 2 | 3

const { t } = useI18n()
const router = useRouter()
const authStore = useAuthStore()
const domainStore = useDomainStore()
const eventsStore = useEventsStore()

const step = ref<OnboardingStep>(1)
const errorMsg = ref('')

// Step 1: Create Admin
const username = ref('admin')
const displayName = ref('')
const password = ref('')
const confirmPassword = ref('')
const showPassword = ref(false)
const creatingAdmin = ref(false)

// Step 2: Add First Media Folder
const enabledDomains = computed<MediaKind[]>(() => authStore.enabledModules)
const folderPath = ref('')
const libraryName = ref('')
const selectedDomain = ref<MediaKind>(enabledDomains.value[0] ?? 'book')
const domainManuallyPicked = ref(false)
const inferredDomain = ref<MediaKind | null>(null)
const mountingLibrary = ref(false)

// Step 3: Trigger Scan & Jump to Library
const createdLibrary = ref<CoreLibraryDto | null>(null)
const triggeringScan = ref(false)
const scanError = ref('')
let pollTimer: ReturnType<typeof setInterval> | null = null

const stepsMeta = computed(() => [
  {
    num: 1 as const,
    icon: LuUserPlus,
    label: t('setup.stepAdmin'),
  },
  {
    num: 2 as const,
    icon: LuFolderOpen,
    label: t('setup.stepFolder'),
  },
  {
    num: 3 as const,
    icon: LuLibrary,
    label: t('setup.stepScan'),
  },
])

function inferDomainFromPath(rawPath: string): MediaKind | null {
  const lower = rawPath.trim().toLowerCase()
  if (!lower) return null

  const rules: Array<{ domain: MediaKind; pattern: RegExp }> = [
    {
      domain: 'comic',
      pattern: /(?:^|[\\/_\-\s.])(comic|comics|manga|manhua|manhwa|cbz|cbr|漫画|本子)(?:$|[\\/_\-\s.])|漫画|连环画/,
    },
    {
      domain: 'music',
      pattern: /(?:^|[\\/_\-\s.])(music|audio|songs|albums|flac|mp3|lossless|音乐|歌曲|专辑|无损)(?:$|[\\/_\-\s.])|音乐|歌单/,
    },
    {
      domain: 'video',
      pattern: /(?:^|[\\/_\-\s.])(video|videos|movie|movies|film|films|tv|shows|series|anime|drama|bangumi|视频|影视|电影|剧集|番剧|动画)(?:$|[\\/_\-\s.])|影视|电影|剧集|番剧/,
    },
    {
      domain: 'book',
      pattern: /(?:^|[\\/_\-\s.])(book|books|ebook|ebooks|novel|novels|epub|pdf|kindle|read|书籍|图书|电子书|小说)(?:$|[\\/_\-\s.])|书籍|图书|电子书|小说/,
    },
  ]

  for (const rule of rules) {
    if (authStore.hasModule(rule.domain) && rule.pattern.test(lower)) {
      return rule.domain
    }
  }
  return null
}

function inferFolderBasename(rawPath: string): string {
  const clean = rawPath.trim().replace(/[\\/]+$/, '')
  if (!clean) return ''
  const parts = clean.split(/[\\/]/).filter(Boolean)
  return parts[parts.length - 1] ?? ''
}

watch(folderPath, (nextPath) => {
  const detected = inferDomainFromPath(nextPath)
  inferredDomain.value = detected
  if (detected && !domainManuallyPicked.value) {
    selectedDomain.value = detected
  }
})

function pickDomain(kind: MediaKind): void {
  selectedDomain.value = kind
  domainManuallyPicked.value = true
}

function stopPolling(): void {
  if (pollTimer !== null) {
    clearInterval(pollTimer)
    pollTimer = null
  }
}

onBeforeUnmount(() => {
  stopPolling()
})

async function onCreateAdmin(): Promise<void> {
  errorMsg.value = ''
  const trimmedUsername = username.value.trim()
  if (trimmedUsername.length < 2) {
    errorMsg.value = t('auth.usernamePlaceholder')
    return
  }
  if (password.value.length < 6) {
    errorMsg.value = t('auth.passwordPlaceholder')
    return
  }
  if (password.value !== confirmPassword.value) {
    errorMsg.value = t('auth.passwordMismatch')
    return
  }
  creatingAdmin.value = true
  try {
    await authStore.setupAdmin({
      username: trimmedUsername,
      display_name: displayName.value.trim() || undefined,
      password: password.value,
    })
    if (!authStore.hasModule(selectedDomain.value) && enabledDomains.value[0]) {
      selectedDomain.value = enabledDomains.value[0]
    }
    step.value = 2
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    creatingAdmin.value = false
  }
}

async function onMountFirstLibrary(): Promise<void> {
  errorMsg.value = ''
  const trimmedPath = folderPath.value.trim()
  if (!trimmedPath) {
    errorMsg.value = t('admin.libraryPathPlaceholder')
    return
  }
  const resolvedName =
    libraryName.value.trim() ||
    inferFolderBasename(trimmedPath) ||
    t(`app.domains.${selectedDomain.value}`)

  mountingLibrary.value = true
  try {
    const created = await api.createLibrary({
      name: resolvedName,
      media_kind: selectedDomain.value,
      root_path: trimmedPath,
    })
    createdLibrary.value = created
    domainStore.setActiveDomain(created.media_kind)
    eventsStore.bumpDomain(created.media_kind)
    step.value = 3
    await triggerInitialScan(created.id)
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    mountingLibrary.value = false
  }
}

async function pollLibraryStatus(libraryId: string, mediaKind: MediaKind): Promise<void> {
  try {
    const libs = await api.listLibraries(mediaKind)
    const found = libs.find((l) => l.id === libraryId)
    if (!found) return
    createdLibrary.value = found
    eventsStore.bumpDomain(mediaKind)
    if (found.scan_status.state === 'completed' || found.scan_status.state === 'failed') {
      stopPolling()
    }
  } catch {
    // keep current state on transient poll error
  }
}

async function triggerInitialScan(libraryId: string): Promise<void> {
  scanError.value = ''
  triggeringScan.value = true
  stopPolling()
  try {
    const updated = await api.scanLibrary(libraryId)
    createdLibrary.value = updated
    eventsStore.bumpDomain(updated.media_kind)
    if (updated.scan_status.state === 'scanning' || updated.scan_status.state === 'idle') {
      pollTimer = setInterval(() => {
        void pollLibraryStatus(updated.id, updated.media_kind)
      }, 1200)
    }
  } catch (err) {
    scanError.value = err instanceof Error ? err.message : String(err)
  } finally {
    triggeringScan.value = false
  }
}

function skipForNow(): void {
  stopPolling()
  void router.replace('/')
}

function enterDomainLibrary(): void {
  stopPolling()
  const lib = createdLibrary.value
  const targetDomain = lib?.media_kind ?? selectedDomain.value
  domainStore.setActiveDomain(targetDomain)
  void router.replace(
    resolveLibraryRoute(router, targetDomain, lib ? { library: lib.id } : undefined),
  )
}

const scanProgressPercent = computed<number | null>(() => {
  const status = createdLibrary.value?.scan_status
  if (!status) return null
  if (status.state === 'completed') return 100
  if (status.state === 'scanning' && status.total && status.total > 0) {
    return Math.min(100, Math.round((status.scanned / status.total) * 100))
  }
  return null
})

const isScanCompleted = computed(() => createdLibrary.value?.scan_status.state === 'completed')
const isScanFailed = computed(
  () => Boolean(scanError.value) || createdLibrary.value?.scan_status.state === 'failed',
)

const scanStatusSummary = computed(() => {
  if (scanError.value) return scanError.value
  const status = createdLibrary.value?.scan_status
  if (!status || triggeringScan.value) {
    return t('setup.scanStarting')
  }
  if (status.state === 'scanning') {
    if (status.total && status.total > 0) {
      const pct = Math.min(100, Math.round((status.scanned / status.total) * 100))
      return t('admin.scanningWithTotal', { scanned: status.scanned, total: status.total, pct })
    }
    return t('admin.scanning', { scanned: status.scanned })
  }
  if (status.state === 'completed') {
    return t('admin.scanCompleted', {
      scanned: status.scanned,
      added: status.added,
      updated: status.updated,
      missing: status.missing,
    })
  }
  if (status.state === 'failed') {
    return t('admin.scanFailed', { message: localizeApiErrorMessage(status.message) })
  }
  return t('setup.scanQueued')
})
</script>

<template>
  <div class="safe-pb flex min-h-screen flex-col bg-background text-foreground">
    <header class="safe-pt safe-px border-b border-border/60">
      <div class="flex h-14 items-center justify-between px-4 sm:px-6">
        <div class="flex items-center gap-2.5">
          <div class="flex size-8 items-center justify-center rounded-md bg-primary text-primary-foreground">
            <LuLayers class="size-4" />
          </div>
          <span class="text-sm font-semibold tracking-tight">{{ t('app.name') }}</span>
        </div>
        <ThemePopover show-language />
      </div>
    </header>

    <main class="flex flex-1 items-center justify-center p-4">
      <Card class="w-full max-w-lg">
        <CardContent class="p-6">
          <!-- 3-Step Onboarding Stepper -->
          <ol class="mb-6 grid grid-cols-3 gap-2" :aria-label="t('setup.stepperLabel')">
            <li
              v-for="item in stepsMeta"
              :key="item.num"
              class="flex flex-col items-center gap-1.5 text-center"
            >
              <div
                class="flex size-7 items-center justify-center rounded-full border text-xs font-medium transition-colors"
                :class="
                  step > item.num
                    ? 'border-primary bg-primary text-primary-foreground'
                    : step === item.num
                      ? 'border-primary bg-secondary text-foreground'
                      : 'border-border bg-muted text-muted-foreground'
                "
              >
                <LuCheck v-if="step > item.num" class="size-3.5" />
                <span v-else>{{ item.num }}</span>
              </div>
              <span
                class="max-w-full truncate text-xs"
                :class="step >= item.num ? 'font-medium text-foreground' : 'text-muted-foreground'"
              >
                {{ item.label }}
              </span>
            </li>
          </ol>

          <Alert v-if="errorMsg" variant="destructive" class="mb-5">
            <LuAlertCircle class="size-4" />
            <AlertDescription>{{ errorMsg }}</AlertDescription>
          </Alert>

          <!-- STEP 1: Create Administrator -->
          <template v-if="step === 1">
            <div class="mb-5 flex items-center gap-3">
              <div class="flex size-10 shrink-0 items-center justify-center rounded-lg border border-border bg-muted text-foreground">
                <LuSparkles class="size-4" />
              </div>
              <div>
                <h1 class="text-base font-semibold text-foreground">{{ t('auth.setupTitle') }}</h1>
                <p class="mt-0.5 text-xs text-muted-foreground">{{ t('auth.setupSubtitle') }}</p>
              </div>
            </div>

            <form class="flex flex-col gap-4" @submit.prevent="onCreateAdmin">
              <div class="flex flex-col gap-1.5">
                <Label for="setup-username">{{ t('auth.username') }}</Label>
                <Input
                  id="setup-username"
                  v-model="username"
                  type="text"
                  required
                  autocomplete="username"
                  :placeholder="t('auth.usernamePlaceholder')"
                  :disabled="creatingAdmin"
                />
              </div>

              <div class="flex flex-col gap-1.5">
                <Label for="setup-display">{{ t('auth.displayName') }}</Label>
                <Input
                  id="setup-display"
                  v-model="displayName"
                  type="text"
                  :placeholder="t('auth.displayNamePlaceholder')"
                  :disabled="creatingAdmin"
                />
              </div>

              <div class="flex flex-col gap-1.5">
                <Label for="setup-password">{{ t('auth.password') }}</Label>
                <div class="relative">
                  <Input
                    id="setup-password"
                    v-model="password"
                    :type="showPassword ? 'text' : 'password'"
                    required
                    autocomplete="new-password"
                    :placeholder="t('auth.passwordPlaceholder')"
                    :disabled="creatingAdmin"
                    class="pr-9"
                  />
                  <button
                    type="button"
                    :aria-label="showPassword ? t('auth.hidePassword') : t('auth.showPassword')"
                    class="absolute top-1/2 right-2 -translate-y-1/2 rounded-sm p-1 text-muted-foreground hover:text-foreground cursor-pointer"
                    @click="showPassword = !showPassword"
                  >
                    <LuEyeOff v-if="showPassword" class="size-4" />
                    <LuEye v-else class="size-4" />
                  </button>
                </div>
              </div>

              <div class="flex flex-col gap-1.5">
                <Label for="setup-confirm">{{ t('auth.confirmPassword') }}</Label>
                <Input
                  id="setup-confirm"
                  v-model="confirmPassword"
                  :type="showPassword ? 'text' : 'password'"
                  required
                  autocomplete="new-password"
                  :placeholder="t('auth.confirmPasswordPlaceholder')"
                  :disabled="creatingAdmin"
                />
              </div>

              <Button type="submit" class="mt-1 w-full" :loading="creatingAdmin">
                {{ creatingAdmin ? t('common.loading') : t('setup.createAdminNextBtn') }}
              </Button>
            </form>
          </template>

          <!-- STEP 2: Mount First Media Library -->
          <template v-else-if="step === 2">
            <div class="mb-5 flex items-center gap-3">
              <div class="flex size-10 shrink-0 items-center justify-center rounded-lg border border-border bg-muted text-foreground">
                <LuFolderOpen class="size-4" />
              </div>
              <div>
                <h1 class="text-base font-semibold text-foreground">{{ t('setup.addFolderTitle') }}</h1>
                <p class="mt-0.5 text-xs text-muted-foreground">{{ t('setup.addFolderSubtitle') }}</p>
              </div>
            </div>

            <form class="flex flex-col gap-4" @submit.prevent="onMountFirstLibrary">
              <div class="flex flex-col gap-1.5">
                <Label for="setup-path">{{ t('admin.libraryPath') }}</Label>
                <Input
                  id="setup-path"
                  v-model="folderPath"
                  type="text"
                  required
                  :placeholder="t('admin.libraryPathPlaceholder')"
                  :disabled="mountingLibrary"
                />
                <p class="text-xs text-muted-foreground">
                  {{
                    inferredDomain
                      ? t('setup.inferredDomainHint', { domain: t(`app.domains.${inferredDomain}`) })
                      : t('admin.mountLibraryDesc')
                  }}
                </p>
              </div>

              <div class="flex flex-col gap-2">
                <Label>{{ t('admin.libraryKind') }}</Label>
                <div class="flex flex-wrap items-center gap-1.5">
                  <Button
                    v-for="kind in enabledDomains"
                    :key="kind"
                    size="sm"
                    :variant="selectedDomain === kind ? 'default' : 'outline'"
                    :disabled="mountingLibrary"
                    @click="pickDomain(kind)"
                  >
                    <component :is="DOMAIN_ICONS[kind]" class="size-3.5" />
                    <span>{{ t(`app.domains.${kind}`) }}</span>
                  </Button>
                </div>
              </div>

              <div class="flex flex-col gap-1.5">
                <Label for="setup-lib-name">{{ t('admin.libraryName') }}</Label>
                <Input
                  id="setup-lib-name"
                  v-model="libraryName"
                  type="text"
                  :placeholder="inferFolderBasename(folderPath) || t('admin.libraryNamePlaceholder')"
                  :disabled="mountingLibrary"
                />
                <p class="text-xs text-muted-foreground">{{ t('setup.libraryNameOptional') }}</p>
              </div>

              <div class="flex flex-col gap-2 pt-2">
                <Button
                  type="submit"
                  class="w-full"
                  :loading="mountingLibrary"
                  :disabled="!folderPath.trim()"
                >
                  <LuLibrary v-if="!mountingLibrary" class="size-4" />
                  <span>{{ t('setup.mountAndScanNextBtn') }}</span>
                </Button>

                <Button
                  type="button"
                  variant="ghost"
                  class="w-full"
                  :disabled="mountingLibrary"
                  @click="skipForNow"
                >
                  <LuSkipForward class="size-4" />
                  <span>{{ t('setup.skipForNowBtn') }}</span>
                </Button>
              </div>
            </form>
          </template>

          <!-- STEP 3: Scan Progress -->
          <template v-else>
            <div class="mb-5 flex items-center gap-3">
              <div
                class="flex size-10 shrink-0 items-center justify-center rounded-lg border"
                :class="
                  isScanFailed
                    ? 'border-destructive/30 bg-destructive/10 text-destructive'
                    : isScanCompleted
                      ? 'border-success/30 bg-success/10 text-success'
                      : 'border-border bg-muted text-foreground'
                "
              >
                <LuAlertCircle v-if="isScanFailed" class="size-4" />
                <LuCheckCircle2 v-else-if="isScanCompleted" class="size-4" />
                <LuRefreshCw v-else class="size-4 animate-spin" />
              </div>
              <div>
                <h1 class="text-base font-semibold text-foreground">
                  {{
                    isScanCompleted
                      ? t('setup.scanReadyTitle')
                      : isScanFailed
                        ? t('setup.scanErrorTitle')
                        : t('setup.scanningTitle')
                  }}
                </h1>
                <p class="mt-0.5 text-xs text-muted-foreground">{{ t('setup.scanStepHint') }}</p>
              </div>
            </div>

            <div
              v-if="createdLibrary"
              class="mb-5 flex flex-col gap-3 rounded-lg border border-border bg-muted/40 p-4"
            >
              <div class="flex flex-wrap items-center gap-2">
                <Badge variant="secondary">
                  <component :is="DOMAIN_ICONS[createdLibrary.media_kind]" class="size-3" />
                  <span>{{ t(`app.domains.${createdLibrary.media_kind}`) }}</span>
                </Badge>
                <span class="text-sm font-medium text-foreground">{{ createdLibrary.name }}</span>
              </div>

              <p
                v-if="createdLibrary.kind.type === 'local_mount'"
                class="truncate font-mono text-xs text-muted-foreground"
              >
                {{ createdLibrary.kind.root_path }}
              </p>

              <Progress
                :model-value="scanProgressPercent ?? 0"
                :indeterminate="!isScanCompleted && !isScanFailed && scanProgressPercent === null"
              />

              <p class="text-xs text-muted-foreground">{{ scanStatusSummary }}</p>
            </div>

            <div class="flex flex-col gap-2">
              <Button class="w-full" @click="enterDomainLibrary">
                <span>{{ t('setup.openDomainLibraryBtn') }}</span>
                <LuArrowRight class="size-4" />
              </Button>
              <Button
                v-if="isScanFailed && createdLibrary"
                variant="outline"
                class="w-full"
                :loading="triggeringScan"
                @click="triggerInitialScan(createdLibrary.id)"
              >
                <LuRefreshCw v-if="!triggeringScan" class="size-4" />
                <span>{{ t('common.retry') }}</span>
              </Button>
            </div>
          </template>
        </CardContent>
      </Card>
    </main>
  </div>
</template>
