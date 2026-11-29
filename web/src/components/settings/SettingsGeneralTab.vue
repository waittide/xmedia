<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuAlertCircle,
  LuCheckCircle2,
  LuDatabase,
  LuDownload,
  LuRotateCcw,
  LuTrash2,
} from 'vue-icons-plus/lu'
import { api } from '@/api/client'
import { MdButton, MdIconButton } from '@/components/ui'
import { useAppClientStore } from '@/stores/appServers'
import { useAuthStore } from '@/stores/auth'
import { useSnackbarStore } from '@/stores/snackbar'
import { useThemeStore } from '@/stores/theme'
import type { BackupStatusDto } from '@/types/api'
import SettingsDomainProtocolsTab from './SettingsDomainProtocolsTab.vue'
import { DOMAIN_ICONS } from './sections'

const { t } = useI18n()
const authStore = useAuthStore()
const appClientStore = useAppClientStore()
const themeStore = useThemeStore()
const snackbarStore = useSnackbarStore()

const displayVersion = computed(
  () => authStore.capabilities?.version || appClientStore.appVersion || '0.1.8',
)

const backupStatus = ref<BackupStatusDto | null>(null)
const backupsLoading = ref(false)
const creatingBackup = ref(false)
const actionFilename = ref<string | null>(null)

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 1024) return `${Math.max(0, Math.round(bytes))} B`
  const kib = bytes / 1024
  if (kib < 1024) return `${kib.toFixed(1)} KiB`
  const mib = kib / 1024
  if (mib < 1024) return `${mib.toFixed(2)} MiB`
  return `${(mib / 1024).toFixed(2)} GiB`
}

function formatIsoTime(iso: string): string {
  const date = new Date(iso)
  return Number.isNaN(date.getTime()) ? iso : date.toLocaleString()
}

async function loadBackups(): Promise<void> {
  if (!authStore.isAdmin) return
  backupsLoading.value = true
  try {
    backupStatus.value = await api.listSystemBackups()
  } catch {
    // non-blocking if remote server has not upgraded yet
  } finally {
    backupsLoading.value = false
  }
}

async function handleCreateBackup(): Promise<void> {
  if (creatingBackup.value) return
  creatingBackup.value = true
  try {
    await api.createSystemBackup()
    backupStatus.value = await api.listSystemBackups()
    snackbarStore.show(t('settings.backupCreatedToast'))
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    creatingBackup.value = false
  }
}

async function handleStageRestore(filename: string): Promise<void> {
  if (actionFilename.value) return
  if (!window.confirm(t('settings.backupRestoreConfirm', { name: filename }))) return
  actionFilename.value = filename
  try {
    backupStatus.value = await api.stageSystemBackupRestore(filename)
    snackbarStore.show(t('settings.backupRestoreStagedToast', { name: filename }))
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    actionFilename.value = null
  }
}

async function handleCancelRestore(): Promise<void> {
  if (actionFilename.value) return
  actionFilename.value = '__cancel__'
  try {
    backupStatus.value = await api.cancelSystemBackupRestore()
    snackbarStore.show(t('settings.backupRestoreCancelledToast'))
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    actionFilename.value = null
  }
}

async function handleDeleteBackup(filename: string): Promise<void> {
  if (actionFilename.value) return
  if (!window.confirm(t('settings.backupDeleteConfirm', { name: filename }))) return
  actionFilename.value = filename
  try {
    backupStatus.value = await api.deleteSystemBackup(filename)
    snackbarStore.show(t('settings.backupDeletedToast'))
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    actionFilename.value = null
  }
}

onMounted(() => {
  void loadBackups()
})
</script>

<template>
  <div class="flex flex-col gap-5">
    <!-- Application Version, Enabled Domains & FFmpeg Engine (Compact Single-Line Rows) -->
    <section class="divide-y divide-outline-variant/25 overflow-hidden rounded-corner-xl bg-surface-container-low">
      <div class="flex h-12 items-center justify-between gap-3 px-4 sm:px-5">
        <div class="flex min-w-0 items-center gap-2.5">
          <img
            :src="themeStore.appIconSrc"
            alt=""
            aria-hidden="true"
            class="h-6 w-6 shrink-0 select-none"
          />
          <span class="text-body-medium truncate font-medium text-on-surface">
            {{
              appClientStore.isStandaloneApp
                ? t('settings.standaloneModeTitle')
                : t('app.name')
            }}
          </span>
          <span class="text-label-small shrink-0 font-mono text-on-surface-variant">
            v{{ displayVersion }}
          </span>
        </div>

        <span
          v-if="appClientStore.isStandaloneApp"
          class="text-label-small shrink-0 rounded-corner-full bg-primary-container px-2.5 py-0.5 text-on-primary-container"
        >
          {{ t('settings.standaloneModeBadge') }}
        </span>
        <span
          v-else
          class="text-label-small shrink-0 rounded-corner-full bg-secondary-container px-2.5 py-0.5 text-on-secondary-container"
        >
          {{ t('settings.serverModeBadge') }}
        </span>
      </div>

      <div class="flex h-12 items-center justify-between gap-3 px-4 sm:px-5">
        <span class="text-body-medium shrink-0 text-on-surface">
          {{ t('settings.enabledDomainsLabel') }}
        </span>
        <div class="no-scrollbar flex min-w-0 items-center gap-1.5 overflow-x-auto">
          <span
            v-for="kind in authStore.enabledModules"
            :key="kind"
            class="text-label-small inline-flex shrink-0 items-center gap-1 rounded-corner-full bg-surface-container px-2 py-0.5 text-on-surface-variant"
          >
            <component :is="DOMAIN_ICONS[kind]" class="h-3 w-3" />
            <span>{{ t(`app.domains.${kind}`) }}</span>
          </span>
        </div>
      </div>

      <div class="flex h-12 items-center justify-between gap-3 px-4 sm:px-5">
        <span
          class="text-body-medium truncate text-on-surface"
          :title="authStore.capabilities?.ffmpeg.ffmpeg_version || undefined"
        >
          {{ t('settings.ffmpegStatusTitle') }}
        </span>

        <span
          v-if="authStore.capabilities?.ffmpeg.ffmpeg_available"
          class="text-label-small inline-flex shrink-0 items-center gap-1 rounded-corner-full bg-success-container px-2.5 py-0.5 text-on-success-container"
        >
          <LuCheckCircle2 class="h-3.5 w-3.5" />
          <span>{{ t('settings.ffmpegAvailable') }}</span>
        </span>
        <span
          v-else
          class="text-label-small inline-flex shrink-0 items-center gap-1 rounded-corner-full bg-warning-container px-2.5 py-0.5 text-on-warning-container"
        >
          <LuAlertCircle class="h-3.5 w-3.5" />
          <span>{{ t('settings.ffmpegMissing') }}</span>
        </span>
      </div>
    </section>

    <!-- Open Protocols (Server mode only; standalone app acts strictly as client) -->
    <SettingsDomainProtocolsTab v-if="!appClientStore.isStandaloneApp" />

    <!-- Admin Online SQLite Hot Backup & Safe Restore -->
    <section
      v-if="authStore.isAdmin && backupStatus?.supported"
      class="space-y-2"
    >
      <div class="flex items-center justify-between gap-2 px-1">
        <div class="flex min-w-0 items-center gap-1.5">
          <LuDatabase class="h-4 w-4 shrink-0 text-primary" aria-hidden="true" />
          <h2 class="text-label-large truncate text-primary">
            {{ t('settings.backupTitle') }}
          </h2>
        </div>

        <MdButton
          size="sm"
          variant="tonal"
          :loading="creatingBackup"
          :disabled="backupsLoading"
          @click="handleCreateBackup"
        >
          {{ t('settings.backupCreateBtn') }}
        </MdButton>
      </div>

      <div
        v-if="backupStatus.pending_restore_from"
        class="flex items-center justify-between gap-2 rounded-corner-lg bg-secondary-container px-3.5 py-2 text-on-secondary-container"
      >
        <p class="text-body-small min-w-0 truncate">
          {{ t('settings.backupPendingBanner', { name: backupStatus.pending_restore_from }) }}
        </p>
        <MdButton
          variant="tonal"
          size="sm"
          class="shrink-0"
          :disabled="actionFilename !== null"
          @click="handleCancelRestore"
        >
          {{ t('settings.backupCancelRestoreBtn') }}
        </MdButton>
      </div>

      <p
        v-if="backupStatus.backups.length === 0"
        class="text-body-small rounded-corner-xl bg-surface-container-low px-4 py-3 text-on-surface-variant"
      >
        {{ t('settings.backupEmpty') }}
      </p>

      <div v-else class="divide-y divide-outline-variant/25 overflow-hidden rounded-corner-xl bg-surface-container-low">
        <div
          v-for="item in backupStatus.backups"
          :key="item.filename"
          class="flex h-12 items-center justify-between gap-2.5 px-4 sm:px-5"
        >
          <div class="flex min-w-0 flex-1 items-center gap-2">
            <span
              class="text-body-medium min-w-0 truncate font-mono text-on-surface"
              :title="`${item.filename} · ${formatIsoTime(item.created_at)}`"
            >
              {{ item.filename }}
            </span>
            <span class="text-label-small shrink-0 tabular-nums text-on-surface-variant">
              {{ formatBytes(item.size_bytes) }}
            </span>
          </div>

          <div class="flex shrink-0 items-center gap-0.5">
            <a
              :href="api.systemBackupDownloadUrl(item.filename)"
              :download="item.filename"
              class="md-state inline-flex h-8 w-8 items-center justify-center rounded-corner-full text-on-surface-variant hover:text-on-surface"
              :title="t('settings.backupDownloadBtn')"
              :aria-label="t('settings.backupDownloadBtn')"
            >
              <LuDownload class="h-4 w-4" aria-hidden="true" />
            </a>
            <MdIconButton
              size="sm"
              variant="standard"
              :icon="LuRotateCcw"
              :disabled="actionFilename !== null"
              :aria-label="t('settings.backupRestoreBtn')"
              :tooltip="t('settings.backupRestoreBtn')"
              @click="handleStageRestore(item.filename)"
            />
            <MdIconButton
              size="sm"
              variant="standard"
              :icon="LuTrash2"
              :disabled="actionFilename !== null"
              :aria-label="t('common.delete')"
              :tooltip="t('common.delete')"
              @click="handleDeleteBackup(item.filename)"
            />
          </div>
        </div>
      </div>
    </section>
  </div>
</template>
