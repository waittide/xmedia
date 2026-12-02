<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import {
  LuAlertCircle,
  LuArrowUpRight,
  LuBan,
  LuBookOpen,
  LuCheckCircle2,
  LuChevronDown,
  LuChevronRight,
  LuDownload,
  LuInbox,
  LuLoader2,
  LuRefreshCw,
  LuRotateCw,
  LuTrash2,
  LuUpload,
  LuX,
} from 'vue-icons-plus/lu'
import {
  Badge,
  Button,
  Card,
  MdEmptyState,
  Progress,
  Sheet,
  SheetContent,
  SheetFooter,
  SheetHeader,
  SheetTitle,
} from '@/components/ui'
import { localizeApiErrorMessage } from '@/i18n/apiErrors'
import { useAuthStore } from '@/stores/auth'
import { useBackgroundDownloadTasks } from '@/stores/backgroundTasks'
import { useEventsStore } from '@/stores/events'
import { useSnackbarStore } from '@/stores/snackbar'
import { useUploadStore } from '@/stores/uploads'
import type { MediaKind } from '@/types/api'
import { formatBytes } from '@/utils/format'

const props = defineProps<{
  open: boolean
}>()

const emit = defineEmits<{
  close: []
}>()

type UnifiedTaskKind = 'scan' | 'upload' | 'download'
type UnifiedTaskStatus = 'queued' | 'running' | 'completed' | 'failed' | 'cancelled'

interface UnifiedTaskItem {
  id: string
  kind: UnifiedTaskKind
  status: UnifiedTaskStatus
  isActive: boolean
  sortTime: number
  title: string
  badge?: string
  metaText: string
  secondaryText?: string
  warningText?: string
  errorText?: string
  progress: number | null
  targetRoute?: string
  uploadTaskId?: string
  downloadDomain?: MediaKind
  downloadJobId?: string
  downloadFileUrl?: string
  downloadFileName?: string
  canCancel: boolean
  canRetry: boolean
  canDelete: boolean
  busy: boolean
}

const { t } = useI18n()
const router = useRouter()
const authStore = useAuthStore()
const eventsStore = useEventsStore()
const uploadStore = useUploadStore()
const backgroundDownloads = useBackgroundDownloadTasks()

const showCompleted = ref(false)
const clearing = ref(false)
const refreshing = ref(false)

const uploadTimestamps = new Map<string, number>()

watch(
  () => uploadStore.tasks.map((task) => `${task.id}:${task.status}`),
  () => {
    const now = Date.now()
    const currentIds = new Set<string>()
    uploadStore.tasks.forEach((task, idx) => {
      currentIds.add(task.id)
      if (!uploadTimestamps.has(task.id)) {
        uploadTimestamps.set(task.id, now - idx * 10)
      }
    })
    for (const id of Array.from(uploadTimestamps.keys())) {
      if (!currentIds.has(id)) {
        uploadTimestamps.delete(id)
      }
    }
  },
  { immediate: true },
)

watch(
  () => props.open,
  (isOpen) => {
    if (isOpen) {
      if (priorityTasks.value.length === 0 && finishedTasks.value.length > 0) {
        showCompleted.value = true
      }
      if (authStore.isAuthenticated) {
        void backgroundDownloads.refreshAll()
      }
    }
  },
)

const allTasks = computed<UnifiedTaskItem[]>(() => {
  const items: UnifiedTaskItem[] = []

  for (const sc of eventsStore.scanTaskList) {
    const isActive = sc.status === 'running'
    let progress: number | null = null
    if (sc.status === 'completed') {
      progress = 100
    } else if (sc.total !== null && sc.total > 0) {
      progress = Math.min(100, Math.round((sc.scanned / sc.total) * 100))
    }

    let metaText = ''
    let errorText: string | undefined
    if (sc.status === 'running') {
      if (sc.total !== null && sc.total > 0) {
        metaText = t('transfers.scanProgressDetail', {
          scanned: sc.scanned.toLocaleString(),
          total: sc.total.toLocaleString(),
        })
      } else if (sc.scanned > 0) {
        metaText = t('admin.scanning', { scanned: sc.scanned.toLocaleString() })
      } else {
        metaText = t('transfers.scanCounting')
      }
    } else if (sc.status === 'completed') {
      metaText = t('admin.scanCompleted', {
        scanned: sc.scanned.toLocaleString(),
        added: sc.added ?? 0,
        updated: sc.updated ?? 0,
        missing: sc.missing ?? 0,
      })
    } else {
      metaText = t('transfers.statusFailed')
      errorText = sc.error ? localizeApiErrorMessage(sc.error) : undefined
    }

    items.push({
      id: `scan:${sc.library_id}`,
      kind: 'scan',
      status: sc.status,
      isActive,
      sortTime: sc.updated_at,
      title: sc.library_name,
      badge: t(`app.domains.${sc.media_kind}`),
      metaText,
      errorText,
      progress,
      targetRoute: `/${sc.media_kind}/settings/libraries`,
      canCancel: false,
      canRetry: false,
      canDelete: false,
      busy: false,
    })
  }

  uploadStore.tasks.forEach((task, idx) => {
    const status: UnifiedTaskStatus = task.status === 'uploading' ? 'running' : task.status
    const isActive = status === 'queued' || status === 'running'
    let metaText = ''
    let errorText: string | undefined

    if (task.status === 'uploading') {
      metaText = `${formatBytes(task.uploadedBytes)} / ${formatBytes(task.totalBytes)}`
    } else if (task.status === 'queued') {
      metaText = `${t('transfers.statusQueued')} · ${formatBytes(task.totalBytes)}`
    } else if (task.status === 'completed') {
      metaText = `${t('transfers.statusCompleted')} · ${formatBytes(task.totalBytes)}`
    } else if (task.status === 'cancelled') {
      metaText = `${t('transfers.statusCancelled')} · ${formatBytes(task.totalBytes)}`
    } else {
      metaText = t('transfers.statusFailed')
      errorText = task.error || undefined
    }

    items.push({
      id: `upload:${task.id}`,
      kind: 'upload',
      status,
      isActive,
      sortTime: uploadTimestamps.get(task.id) ?? Date.now() - idx * 10,
      title: task.label,
      badge: t(`app.domains.${task.mediaKind}`),
      metaText,
      errorText,
      progress:
        task.status === 'completed'
          ? 100
          : isActive
            ? Math.max(0, Math.min(100, task.progress))
            : null,
      targetRoute: task.status === 'completed' ? task.targetRoute : undefined,
      uploadTaskId: task.id,
      canCancel: isActive,
      canRetry: (task.status === 'failed' || task.status === 'cancelled') && task.canRetry,
      canDelete: false,
      busy: false,
    })
  })

  for (const job of backgroundDownloads.getTasks((key, named) => (named ? t(key, named) : t(key)))) {
    items.push({
      id: `download:${job.domain}:${job.id}`,
      kind: 'download',
      status: job.status,
      isActive: job.isActive,
      sortTime: job.sortTime,
      title: job.title,
      badge: job.badge,
      metaText: job.metaText,
      secondaryText: job.secondaryText,
      warningText: job.warningText,
      errorText: job.errorText,
      progress: job.progress,
      targetRoute: job.targetRoute,
      downloadDomain: job.domain,
      downloadJobId: job.id,
      downloadFileUrl: job.downloadFileUrl,
      downloadFileName: job.downloadFileName,
      canCancel: job.canCancel,
      canRetry: false,
      canDelete: job.canDelete,
      busy: job.busy,
    })
  }

  return items.sort((a, b) => {
    if (a.isActive !== b.isActive) return a.isActive ? -1 : 1
    return b.sortTime - a.sortTime
  })
})

const priorityTasks = computed(() =>
  allTasks.value.filter((item) => item.isActive || item.status === 'failed'),
)

const finishedTasks = computed(() =>
  allTasks.value.filter((item) => !item.isActive && item.status !== 'failed'),
)

const canClearFinished = computed(() => {
  const hasFinishedScan = eventsStore.scanTaskList.some((sc) => sc.status !== 'running')
  const hasClearableUpload =
    uploadStore.activeCount === 0
      ? uploadStore.tasks.length > 0
      : uploadStore.completedCount > 0
  return hasFinishedScan || hasClearableUpload || backgroundDownloads.finishedCount.value > 0
})

function kindLabel(kind: UnifiedTaskKind): string {
  if (kind === 'scan') return t('transfers.typeScan')
  if (kind === 'upload') return t('transfers.typeUpload')
  return t('transfers.typeDownload')
}

function handleNavigate(route?: string): void {
  if (!route) return
  emit('close')
  void router.push(route)
}

function handleCancel(item: UnifiedTaskItem): void {
  if (item.uploadTaskId) {
    uploadStore.cancelTask(item.uploadTaskId)
  } else if (item.downloadDomain && item.downloadJobId) {
    void backgroundDownloads.cancelTask(item.downloadDomain, item.downloadJobId)
  }
}

function handleRetry(item: UnifiedTaskItem): void {
  if (item.uploadTaskId) {
    uploadTimestamps.set(item.uploadTaskId, Date.now())
    uploadStore.retryTask(item.uploadTaskId)
  }
}

function handleDelete(item: UnifiedTaskItem): void {
  if (item.downloadDomain && item.downloadJobId) {
    void backgroundDownloads.deleteTask(item.downloadDomain, item.downloadJobId)
  }
}

async function handleRefresh(): Promise<void> {
  if (refreshing.value) return
  refreshing.value = true
  try {
    await backgroundDownloads.refreshAll()
  } finally {
    refreshing.value = false
  }
}

async function handleClearFinished(): Promise<void> {
  if (clearing.value || !canClearFinished.value) return
  clearing.value = true
  try {
    eventsStore.dismissFinishedScans()
    if (uploadStore.activeCount === 0) {
      uploadStore.dismissAll()
    } else {
      uploadStore.clearCompleted()
    }
    if (backgroundDownloads.finishedCount.value > 0) {
      await backgroundDownloads.clearFinished()
    }
  } catch (err) {
    useSnackbarStore().show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    clearing.value = false
  }
}
</script>

<template>
  <Sheet :open="open" @update:open="(v) => { if (!v) emit('close') }">
    <SheetContent side="responsive" class="sm:max-w-md p-0">
      <SheetHeader class="flex-row items-center justify-between pr-10">
        <SheetTitle>{{ t('transfers.drawerTitle') }}</SheetTitle>
        <Button
          v-if="backgroundDownloads.hasProviders.value"
          variant="ghost"
          size="icon-sm"
          :loading="refreshing"
          :title="t('common.refresh')"
          :aria-label="t('common.refresh')"
          @click="handleRefresh"
        >
          <LuRefreshCw v-if="!refreshing" class="size-3.5" />
        </Button>
      </SheetHeader>

      <div class="flex-1 overflow-y-auto p-4">
        <MdEmptyState
          v-if="allTasks.length === 0"
          :icon="LuInbox"
          :title="t('transfers.emptyAll')"
          compact
        />

        <div v-else class="flex flex-col gap-4">
          <section v-if="priorityTasks.length > 0" class="flex flex-col gap-2.5">
            <Card
              v-for="item in priorityTasks"
              :key="item.id"
              class="flex flex-col gap-2.5 p-3.5"
            >
              <div class="flex items-start justify-between gap-2.5">
                <div class="flex min-w-0 items-start gap-2.5">
                  <div
                    class="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-md border"
                    :class="
                      item.status === 'failed'
                        ? 'border-destructive/30 bg-destructive/10 text-destructive'
                        : 'border-border bg-muted text-foreground'
                    "
                  >
                    <LuAlertCircle v-if="item.status === 'failed'" class="size-4" aria-hidden="true" />
                    <LuLoader2 v-else-if="item.kind === 'scan'" class="size-4 animate-spin" aria-hidden="true" />
                    <LuUpload v-else-if="item.kind === 'upload'" class="size-4" aria-hidden="true" />
                    <LuDownload v-else class="size-4" aria-hidden="true" />
                  </div>

                  <div class="min-w-0">
                    <div class="flex flex-wrap items-center gap-1.5">
                      <p class="truncate text-sm font-medium text-foreground">{{ item.title }}</p>
                      <Badge variant="secondary" class="px-1.5 py-0 text-[10px]">
                        {{ kindLabel(item.kind) }}
                      </Badge>
                      <Badge v-if="item.badge" variant="outline" class="px-1.5 py-0 text-[10px]">
                        {{ item.badge }}
                      </Badge>
                    </div>
                    <p class="mt-0.5 text-xs text-muted-foreground tabular-nums">
                      {{ item.metaText }}
                    </p>
                    <p v-if="item.secondaryText" class="truncate text-xs text-muted-foreground">
                      {{ item.secondaryText }}
                    </p>
                    <p v-if="item.warningText" class="text-xs text-warning">
                      {{ item.warningText }}
                    </p>
                    <p v-if="item.errorText" class="text-xs text-destructive break-words">
                      {{ item.errorText }}
                    </p>
                  </div>
                </div>

                <div class="flex shrink-0 items-center gap-0.5">
                  <Button
                    v-if="item.canRetry"
                    variant="ghost"
                    size="icon-xs"
                    :disabled="item.busy"
                    :title="t('transfers.retry')"
                    :aria-label="t('transfers.retry')"
                    @click="handleRetry(item)"
                  >
                    <LuRotateCw class="size-3.5" />
                  </Button>
                  <Button
                    v-if="item.canCancel"
                    variant="ghost"
                    size="icon-xs"
                    :disabled="item.busy"
                    :title="t('common.cancel')"
                    :aria-label="t('common.cancel')"
                    @click="handleCancel(item)"
                  >
                    <LuX class="size-3.5" />
                  </Button>
                  <Button
                    v-if="item.canDelete"
                    variant="ghost"
                    size="icon-xs"
                    :disabled="item.busy"
                    :title="t('common.delete')"
                    :aria-label="t('common.delete')"
                    class="text-muted-foreground hover:text-destructive"
                    @click="handleDelete(item)"
                  >
                    <LuTrash2 class="size-3.5" />
                  </Button>
                </div>
              </div>

              <Progress
                v-if="item.isActive"
                :model-value="item.progress ?? 0"
                :indeterminate="item.progress === null"
              />
            </Card>
          </section>

          <MdEmptyState
            v-else-if="finishedTasks.length === 0"
            :icon="LuCheckCircle2"
            :title="t('transfers.emptyFiltered')"
            compact
          />

          <section v-if="finishedTasks.length > 0" class="rounded-lg border border-border bg-muted/30 p-2">
            <button
              type="button"
              class="flex h-8 w-full cursor-pointer items-center justify-between rounded-md px-2 text-xs font-medium text-muted-foreground hover:bg-accent hover:text-foreground"
              :aria-expanded="showCompleted"
              @click="showCompleted = !showCompleted"
            >
              <span class="flex items-center gap-1.5">
                <LuChevronDown v-if="showCompleted" class="size-3.5" aria-hidden="true" />
                <LuChevronRight v-else class="size-3.5" aria-hidden="true" />
                <span>{{ t('transfers.filterCompleted') }}</span>
              </span>
              <Badge variant="secondary" class="px-1.5 py-0 text-[10px] tabular-nums">
                {{ finishedTasks.length }}
              </Badge>
            </button>

            <div v-if="showCompleted" class="mt-2 flex flex-col gap-2">
              <Card
                v-for="item in finishedTasks"
                :key="item.id"
                class="p-3"
              >
                <div class="flex items-start justify-between gap-2">
                  <div class="flex min-w-0 items-start gap-2">
                    <div
                      class="mt-0.5 flex size-6 shrink-0 items-center justify-center rounded-md"
                      :class="
                        item.status === 'cancelled'
                          ? 'bg-muted text-muted-foreground'
                          : 'bg-success/15 text-success'
                      "
                    >
                      <LuBan v-if="item.status === 'cancelled'" class="size-3.5" aria-hidden="true" />
                      <LuCheckCircle2 v-else class="size-3.5" aria-hidden="true" />
                    </div>
                    <div class="min-w-0">
                      <p class="truncate text-sm font-medium text-foreground">{{ item.title }}</p>
                      <p class="text-xs text-muted-foreground tabular-nums">
                        {{ item.metaText }}
                      </p>
                    </div>
                  </div>

                  <div class="flex shrink-0 items-center gap-1">
                    <Button
                      v-if="item.downloadFileUrl"
                      as="a"
                      variant="ghost"
                      size="xs"
                      :href="item.downloadFileUrl"
                      :download="item.downloadFileName"
                    >
                      <LuDownload class="size-3.5" />
                      <span>{{ t('transfers.downloadFile') }}</span>
                    </Button>
                    <Button
                      v-if="item.targetRoute"
                      variant="ghost"
                      size="xs"
                      @click="handleNavigate(item.targetRoute)"
                    >
                      <component :is="item.kind === 'download' ? LuBookOpen : LuArrowUpRight" class="size-3.5" />
                      <span>{{ item.kind === 'download' ? t('transfers.openImportedBook') : t('transfers.openTarget') }}</span>
                    </Button>
                    <Button
                      v-if="item.canRetry"
                      variant="ghost"
                      size="icon-xs"
                      :disabled="item.busy"
                      :title="t('transfers.retry')"
                      :aria-label="t('transfers.retry')"
                      @click="handleRetry(item)"
                    >
                      <LuRotateCw class="size-3.5" />
                    </Button>
                    <Button
                      v-if="item.canDelete"
                      variant="ghost"
                      size="icon-xs"
                      :disabled="item.busy"
                      :title="t('common.delete')"
                      :aria-label="t('common.delete')"
                      class="text-muted-foreground hover:text-destructive"
                      @click="handleDelete(item)"
                    >
                      <LuTrash2 class="size-3.5" />
                    </Button>
                  </div>
                </div>
              </Card>
            </div>
          </section>
        </div>
      </div>

      <SheetFooter v-if="canClearFinished">
        <Button
          variant="ghost"
          size="sm"
          :loading="clearing"
          @click="handleClearFinished"
        >
          <LuTrash2 v-if="!clearing" class="size-3.5" />
          <span>{{ t('transfers.clearCompleted') }}</span>
        </Button>
      </SheetFooter>
    </SheetContent>
  </Sheet>
</template>
