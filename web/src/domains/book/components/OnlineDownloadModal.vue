<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import {
  LuBan,
  LuBookOpen,
  LuCheckCircle2,
  LuDownload,
} from 'vue-icons-plus/lu'
import {
  Button,
  Checkbox,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FormField,
  Progress,
  Spinner,
} from '@/components/ui'
import { useBookI18n as useI18n } from '@/domains/book/i18n'
import { itemRoute } from '@/sources'
import { useAuthStore } from '@/stores/auth'
import { useClientTransfersStore } from '@/stores/clientTransfers'
import { useSnackbarStore } from '@/stores/snackbar'
import {
  formatDownloadSpeed,
  isOnlineDownloadJobActive,
  useOnlineDownloadsStore,
} from '@/domains/book/onlineDownloads'
import {
  buildOnlineDownloadFileUrl,
  onlineBookApi,
  type OnlineDownloadFormat,
  type OnlineDownloadJobDto,
} from '../onlineApi'

export interface OnlineDownloadTarget {
  bookId?: string
  sourceId: string
  sourceName: string
  bookName: string
  author: string
  bookUrl: string
  tocUrl: string
  coverUrl?: string | null
  intro?: string | null
  totalChapters?: number
}

const props = defineProps<{
  open: boolean
  target: OnlineDownloadTarget | null
  externalJob?: OnlineDownloadJobDto | null
}>()

const emit = defineEmits<{
  close: []
  jobUpdated: [job: OnlineDownloadJobDto]
}>()

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
const authStore = useAuthStore()
const onlineDownloadsStore = useOnlineDownloadsStore()
const router = useRouter()

const format = ref<OnlineDownloadFormat>('epub')
const formatGroupRef = ref<HTMLElement | null>(null)
const formatOptions = computed<
  Array<{ value: OnlineDownloadFormat; title: string; desc: string }>
>(() => [
  {
    value: 'epub',
    title: t('online.formatEpubTitle'),
    desc: t('online.formatEpubDesc'),
  },
  {
    value: 'txt',
    title: t('online.formatTxtTitle'),
    desc: t('online.formatTxtDesc'),
  },
])

function handleFormatKeydown(event: KeyboardEvent, currentIdx: number): void {
  const keys = ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End']
  if (!keys.includes(event.key)) return
  event.preventDefault()
  const opts = formatOptions.value
  let nextIdx = currentIdx
  if (event.key === 'Home') {
    nextIdx = 0
  } else if (event.key === 'End') {
    nextIdx = opts.length - 1
  } else {
    const delta = event.key === 'ArrowRight' || event.key === 'ArrowDown' ? 1 : -1
    nextIdx = (currentIdx + delta + opts.length) % opts.length
  }
  const nextOpt = opts[nextIdx]
  if (!nextOpt) return
  format.value = nextOpt.value
  const radios = formatGroupRef.value?.querySelectorAll<HTMLButtonElement>('[role="radio"]')
  radios?.[nextIdx]?.focus()
}
const useRange = ref(false)
const startChapter = ref('1')
const endChapter = ref('100')
const importToLibrary = ref(false)
const starting = ref(false)
const cancelling = ref(false)
const errorMsg = ref<string | null>(null)
const localJob = ref<OnlineDownloadJobDto | null>(null)

const activeJob = computed<OnlineDownloadJobDto | null>(() => {
  if (localJob.value) {
    if (props.externalJob && props.externalJob.id === localJob.value.id) {
      return props.externalJob
    }
    return (
      onlineDownloadsStore.jobs.find((job) => job.id === localJob.value?.id) ??
      localJob.value
    )
  }
  if (props.externalJob) {
    return (
      onlineDownloadsStore.jobs.find((job) => job.id === props.externalJob?.id) ??
      props.externalJob
    )
  }
  const target = props.target
  if (!target) return null
  return (
    onlineDownloadsStore.jobs.find(
      (job) =>
        isOnlineDownloadJobActive(job.status) &&
        job.source_id === target.sourceId &&
        job.book_name === target.bookName &&
        job.author === target.author,
    ) ?? null
  )
})

function isJobActive(status: OnlineDownloadJobDto['status']): boolean {
  return isOnlineDownloadJobActive(status)
}

watch(
  () => [
    props.open,
    props.target?.bookId ?? '',
    props.target?.sourceId ?? '',
    props.target?.bookUrl ?? '',
    props.target?.tocUrl ?? '',
  ] as const,
  ([isOpen, bookId, sourceId, bookUrl, tocUrl], prev) => {
    if (!isOpen || !props.target) return
    const wasOpen = prev?.[0] ?? false
    const sameTarget =
      wasOpen &&
      prev?.[1] === bookId &&
      prev?.[2] === sourceId &&
      prev?.[3] === bookUrl &&
      prev?.[4] === tocUrl
    if (sameTarget) return

    errorMsg.value = null
    localJob.value = null
    cancelling.value = false
    format.value = 'epub'
    useRange.value = false
    startChapter.value = '1'
    endChapter.value = String(Math.max(1, props.target.totalChapters || 100))
    importToLibrary.value = authStore.isAdmin && !props.target.bookId
  },
  { immediate: true },
)

function parsePositiveInt(val: string): number | null {
  const trimmed = val.trim()
  if (!trimmed) return null
  const num = Number(trimmed)
  if (!Number.isFinite(num) || !Number.isInteger(num) || num < 1) return null
  return num
}

const progressPct = computed(() => {
  const j = activeJob.value
  if (!j || j.total_chapters <= 0) return 0
  return Math.min(100, Math.round((j.processed_chapters / j.total_chapters) * 100))
})

const speedLabel = computed(() => formatDownloadSpeed(activeJob.value?.chapters_per_sec))

const statusLabel = computed(() => {
  const st = activeJob.value?.status
  if (st === 'completed') return t('online.statusCompleted')
  if (st === 'cancelled') return t('online.statusCancelled')
  if (st === 'failed') return t('online.statusFailed')
  return t('online.statusRunning')
})

async function handleStart(): Promise<void> {
  if (!props.target || starting.value) return
  errorMsg.value = null

  let startIdx: number | undefined
  let endIdx: number | undefined
  if (useRange.value) {
    const parsedStart = parsePositiveInt(startChapter.value)
    const parsedEnd = parsePositiveInt(endChapter.value)
    if (parsedStart === null || parsedEnd === null) {
      errorMsg.value = t('online.rangeInvalidErr')
      return
    }
    if (parsedStart > parsedEnd) {
      errorMsg.value = t('online.rangeOrderErr')
      return
    }
    startIdx = parsedStart - 1
    endIdx = parsedEnd - 1
  }

  starting.value = true
  try {
    const job = await onlineBookApi.startDownload({
      book_id: authStore.isAdmin ? props.target.bookId : undefined,
      source_id: props.target.sourceId,
      book_name: props.target.bookName,
      author: props.target.author,
      book_url: props.target.bookUrl,
      toc_url: props.target.tocUrl,
      cover_url: props.target.coverUrl ?? null,
      intro: props.target.intro ?? null,
      format: format.value,
      start_chapter: startIdx,
      end_chapter: endIdx,
      import_to_library: authStore.isAdmin && importToLibrary.value,
    })
    localJob.value = job
    onlineDownloadsStore.trackJob(job)
    emit('jobUpdated', job)
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    starting.value = false
  }
}

async function handleCancelJob(): Promise<void> {
  const j = activeJob.value
  if (!j || !isJobActive(j.status) || cancelling.value) return
  cancelling.value = true
  errorMsg.value = null
  try {
    const updated = await onlineBookApi.cancelDownload(j.id)
    localJob.value = updated
    onlineDownloadsStore.trackJob(updated)
    emit('jobUpdated', updated)
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    cancelling.value = false
  }
}

function handleCloseModal(): void {
  if (activeJob.value && isJobActive(activeJob.value.status)) {
    useSnackbarStore().show(globalT('transfers.movedToBackgroundToast'))
  }
  emit('close')
}

async function handleDownloadPackedFile(): Promise<void> {
  const job = activeJob.value
  if (!job || job.status !== 'completed') return
  const clientTransfers = useClientTransfersStore()
  const snackbar = useSnackbarStore()
  try {
    await clientTransfers.downloadFile({
      domain: 'book',
      title: job.book_name,
      url: buildOnlineDownloadFileUrl(job.id),
      filename: job.output_file_name || `${job.book_name}.${job.format}`,
      targetRoute: job.imported_book_id ? `/book/item/${job.imported_book_id}` : undefined,
    })
    snackbar.show(globalT('transfers.downloadCompletedToast', { title: job.book_name }))
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}

function openImportedBook(): void {
  const id = activeJob.value?.imported_book_id
  if (!id) return
  emit('close')
  void router.push(itemRoute({ scope: 'local', domain: 'book', id }))
}
</script>

<template><Dialog :open="open && target !== null" @update:open="(v: boolean) => { if (!v) { handleCloseModal() } }"><DialogContent class="flex flex-col sm:max-w-sm"><DialogHeader class="flex-row items-start justify-between gap-3 pr-8"><div class="flex min-w-0 flex-col gap-1"><DialogTitle class="flex items-center gap-2"><LuDownload class="h-5 w-5" aria-hidden="true" /><span>{{ target ? t('online.downloadTitle', { title: target.bookName }) : '' }}</span></DialogTitle><DialogDescription>{{ 
      target
        ? t('online.downloadSubtitle', {
            author: target.author || t('catalog.unknownAuthor'),
            source: target.sourceName,
          })
        : ''
     }}</DialogDescription></div></DialogHeader><div v-if="target" class="space-y-4 py-1">
      <div
        v-if="errorMsg"
        role="alert"
        class="text-xs rounded-md bg-destructive/15 px-3.5 py-2.5 text-destructive"
      >
        {{ errorMsg }}
      </div><template v-if="!activeJob">
        <div class="space-y-2">
          <div class="text-xs font-medium text-muted-foreground">
            {{ t('online.exportFormat') }}
          </div><div
            ref="formatGroupRef"
            role="radiogroup"
            :aria-label="t('online.exportFormat')"
            class="grid grid-cols-1 gap-2 sm:grid-cols-2"
          >
            <div
              v-for="(opt, idx) in formatOptions"
              :key="opt.value"
              class="flex cursor-pointer items-start gap-2.5 rounded-md px-3.5 py-3 transition-colors duration-150"
              :class="format === opt.value ? 'bg-primary/50 text-foreground' : 'bg-muted text-foreground hover:bg-muted'"
              @click="format = opt.value"
            >
              <button type="button" role="radio" :aria-checked="format === opt.value" @click="format = opt.value" :aria-label="opt.title" :tabindex="format === opt.value ? 0 : -1" @keydown="handleFormatKeydown($event, idx)" class="inline-flex cursor-pointer items-center gap-2 text-sm text-foreground mt-0.5"><span class="flex size-4 shrink-0 items-center justify-center rounded-full border border-input" :class="(format === opt.value) ? 'border-primary' : ''"><span v-if="format === opt.value" class="size-2 rounded-full bg-primary" /></span></button><div class="min-w-0 flex-1">
                <div class="text-xs font-medium text-foreground">{{ opt.title }}</div><p class="text-xs mt-1 text-muted-foreground">
                  {{ opt.desc }}
                </p>
              </div>
            </div>
          </div>
        </div><div class="space-y-3 rounded-md bg-muted p-3.5">
          <label class="inline-flex cursor-pointer items-start gap-2.5 text-sm"><Checkbox v-model="useRange" /><span class="min-w-0 leading-snug"><span class="block font-medium text-foreground">{{ t('online.rangeToggle') }}</span></span></label><div v-if="useRange" class="grid grid-cols-2 gap-3 pt-1">
            <FormField size="sm" v-model="startChapter" type="number" min="1" :label="t('online.startChapter')" /><FormField size="sm" v-model="endChapter" type="number" min="1" :label="t('online.endChapter')" />
          </div>
        </div><div
          v-if="authStore.isAdmin && !target.bookId"
          class="rounded-md bg-muted p-3.5"
        >
          <label class="inline-flex cursor-pointer items-start gap-2.5 text-sm"><Checkbox v-model="importToLibrary" /><span class="min-w-0 leading-snug"><span class="block font-medium text-foreground">{{ t('online.autoImportToggle') }}</span></span></label>
        </div>
      </template><!-- Live Job Progress --><div v-else class="space-y-3 rounded-md bg-muted p-4">
        <div class="flex items-center justify-between gap-2">
          <span class="text-sm font-medium flex items-center gap-2 text-foreground">
            <Spinner v-if="activeJob.status === 'pending' || activeJob.status === 'running'" /><LuCheckCircle2
              v-else-if="activeJob.status === 'completed'"
              class="h-4 w-4 text-success"
              aria-hidden="true"
            /><LuBan
              v-else-if="activeJob.status === 'cancelled'"
              class="h-4 w-4 text-muted-foreground"
              aria-hidden="true"
            /><span>{{ statusLabel }}</span>
          </span><span class="text-[11px] font-medium font-mono tabular-nums text-muted-foreground">
            {{
              t('online.chaptersProgress', {
                processed: activeJob.processed_chapters,
                total: activeJob.total_chapters || '?',
              })
            }}
            <template v-if="isJobActive(activeJob.status) && speedLabel">
              · {{ speedLabel }}
            </template>
          </span>
        </div><Progress :model-value="
            activeJob.status === 'completed'
              ? 100
              : activeJob.total_chapters > 0
                ? progressPct
                : null
          " :indeterminate="isJobActive(activeJob.status) && activeJob.total_chapters <= 0" :aria-label="target.bookName" /><p
          v-if="activeJob.current_chapter_title"
          class="text-xs truncate text-muted-foreground"
        >
          {{ activeJob.current_chapter_title }}
        </p><p v-if="activeJob.failed_chapters > 0" class="text-xs text-warning">
          {{ t('online.failedChaptersHint', { count: activeJob.failed_chapters }) }}
        </p><p v-if="activeJob.error" class="text-xs text-destructive">
          {{ activeJob.error }}
        </p>
      </div>
    </div><DialogFooter><div class="flex w-full flex-wrap items-center justify-end gap-2">
        <Button variant="outline" v-if="activeJob && isJobActive(activeJob.status)" :loading="cancelling" @click="handleCancelJob" class="text-destructive hover:text-destructive hover:bg-destructive/10 mr-auto"><component :is="LuBan" v-if="!(cancelling)" class="size-4 shrink-0" aria-hidden="true" />{{ cancelling ? t('online.cancellingJobBtn') : t('online.cancelJobBtn') }}</Button><Button variant="ghost" @click="handleCloseModal">{{
            activeJob && isJobActive(activeJob.status)
              ? t('online.closeBackgroundBtn')
              : activeJob
                ? t('online.closeBtn')
                : t('detail.cancel')
          }}</Button><template v-if="activeJob?.status === 'completed'">
          <Button variant="secondary" v-if="activeJob.imported_book_id && activeJob.imported_book_id !== target?.bookId" @click="openImportedBook"><component :is="LuBookOpen" class="size-4 shrink-0" aria-hidden="true" />{{ t('online.openImportedBtn') }}</Button><Button @click="handleDownloadPackedFile"><component :is="LuDownload" class="size-4 shrink-0" aria-hidden="true" />{{ t('online.downloadFileBtn', { name: activeJob.output_file_name || '' }) }}</Button>
        </template><Button v-else-if="!activeJob" :loading="starting" @click="handleStart"><component :is="LuDownload" v-if="!(starting)" class="size-4 shrink-0" aria-hidden="true" />{{ t('online.startDownloadBtn') }}</Button>
      </div></DialogFooter></DialogContent></Dialog></template>
