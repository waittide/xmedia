<script setup lang="ts">
import {
  Button,
  Progress,
  SegmentedControl,
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
} from '@/components/ui'
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuAlertCircle,
  LuBan,
  LuBookOpen,
  LuCheckCircle2,
  LuChevronDown,
  LuChevronUp,
  LuClock,
  LuColumns3,
  LuFileSignature,
  LuFolderSearch,
  LuLoader2,
  LuPencil,
  LuRotateCcw,
  LuSlidersHorizontal,
  LuSparkles,
  LuTrash2,
} from 'vue-icons-plus/lu'
import type { MediaKind } from '@/types/api'
import { useToolTaskStore, type ScrapeSubItem, type ToolTaskEntry } from '../tasks'

type TaskStatusFilter = 'all' | 'active' | 'completed' | 'failed'
type SubItemFilter = 'all' | 'running' | 'matched' | 'unmatched' | 'failed'

export interface ReviewItemRef {
  rootId: string
  relPath: string
}

export interface ReviewItemsPayload {
  domain: MediaKind
  items: ReviewItemRef[]
  openCandidates?: boolean
}

export interface InspectTaskItemPayload {
  domain: MediaKind
  rootId: string
  relPath: string
  openCandidates?: boolean
}

const props = defineProps<{
  open: boolean
}>()

const emit = defineEmits<{
  close: []
  reviewItems: [payload: ReviewItemsPayload]
  inspectItem: [payload: InspectTaskItemPayload]
  openBookEditor: [payload: InspectTaskItemPayload]
}>()

const { t } = useI18n()
const taskStore = useToolTaskStore()
const statusFilter = ref<TaskStatusFilter>('all')
const expandedTaskIds = ref<Set<string>>(new Set())
const manuallyCollapsedIds = ref<Set<string>>(new Set())
const subItemFilters = ref<Record<string, SubItemFilter>>({})
const nowMs = ref(Date.now())

let tickTimer: ReturnType<typeof setInterval> | null = null

function stopTickTimer(): void {
  if (tickTimer) {
    clearInterval(tickTimer)
    tickTimer = null
  }
}

watch(
  () => props.open && taskStore.activeCount > 0,
  (shouldTick) => {
    if (shouldTick) {
      nowMs.value = Date.now()
      if (!tickTimer) {
        tickTimer = setInterval(() => {
          nowMs.value = Date.now()
        }, 1000)
      }
    } else {
      stopTickTimer()
    }
  },
  { immediate: true },
)

onBeforeUnmount(stopTickTimer)

watch(
  () => taskStore.persistentTasks.map((tk) => `${tk.id}:${tk.status}`),
  () => {
    const next = new Set(expandedTaskIds.value)
    let changed = false
    for (const task of taskStore.persistentTasks) {
      if (
        task.subItems &&
        task.subItems.length > 0 &&
        (task.status === 'running' || task.status === 'queued') &&
        !manuallyCollapsedIds.value.has(task.id) &&
        !next.has(task.id)
      ) {
        next.add(task.id)
        changed = true
      }
    }
    if (changed) expandedTaskIds.value = next
  },
  { immediate: true },
)

const filteredTasks = computed<ToolTaskEntry[]>(() => {
  const list = taskStore.persistentTasks
  if (statusFilter.value === 'active') {
    return list.filter((tk) => tk.status === 'running' || tk.status === 'queued')
  }
  if (statusFilter.value === 'completed') {
    return list.filter((tk) => tk.status === 'completed')
  }
  if (statusFilter.value === 'failed') {
    return list.filter(
      (tk) =>
        tk.status === 'failed' ||
        (tk.failedCount ?? 0) > 0 ||
        (tk.unmatchedCount ?? 0) > 0,
    )
  }
  return list
})

const hasCompleted = computed(() =>
  taskStore.persistentTasks.some((tk) => tk.status === 'completed'),
)

function toggleExpand(id: string): void {
  const next = new Set(expandedTaskIds.value)
  const manual = new Set(manuallyCollapsedIds.value)
  if (next.has(id)) {
    next.delete(id)
    manual.add(id)
  } else {
    next.add(id)
    manual.delete(id)
  }
  expandedTaskIds.value = next
  manuallyCollapsedIds.value = manual
}

function getSubFilter(taskId: string): SubItemFilter {
  return subItemFilters.value[taskId] ?? 'all'
}

function setSubFilter(taskId: string, filter: SubItemFilter): void {
  subItemFilters.value = {
    ...subItemFilters.value,
    [taskId]: filter,
  }
}

interface TaskSubCounts {
  total: number
  running: number
  queued: number
  matched: number
  unmatched: number
  failed: number
}

interface TaskSubView {
  counts: TaskSubCounts
  runningItems: ScrapeSubItem[]
  filteredItems: ScrapeSubItem[]
  filterPills: Array<{ id: SubItemFilter; label: string }>
}

const EMPTY_SUB_VIEW: TaskSubView = {
  counts: { total: 0, running: 0, queued: 0, matched: 0, unmatched: 0, failed: 0 },
  runningItems: [],
  filteredItems: [],
  filterPills: [],
}

const taskSubViewMap = computed<Map<string, TaskSubView>>(() => {
  const map = new Map<string, TaskSubView>()
  for (const task of filteredTasks.value) {
    const list = task.subItems
    if (!list || list.length === 0) continue
    let running = 0
    let queued = 0
    let matched = 0
    let unmatched = 0
    let failed = 0
    const runningItems: ScrapeSubItem[] = []
    for (const it of list) {
      if (it.status === 'running') {
        running += 1
        runningItems.push(it)
      } else if (it.status === 'queued') {
        queued += 1
      } else if (it.status === 'matched') {
        matched += 1
      } else if (it.status === 'unmatched') {
        unmatched += 1
      } else if (it.status === 'failed' || it.status === 'cancelled') {
        failed += 1
      }
    }
    const counts: TaskSubCounts = {
      total: list.length,
      running,
      queued,
      matched,
      unmatched,
      failed,
    }
    const f = subItemFilters.value[task.id] ?? 'all'
    let filteredItems: ScrapeSubItem[]
    if (f === 'all') {
      filteredItems = list
    } else if (f === 'running') {
      filteredItems = list.filter((it) => it.status === 'running' || it.status === 'queued')
    } else if (f === 'matched') {
      filteredItems = list.filter((it) => it.status === 'matched')
    } else if (f === 'unmatched') {
      filteredItems = list.filter((it) => it.status === 'unmatched')
    } else {
      filteredItems = list.filter((it) => it.status === 'failed' || it.status === 'cancelled')
    }
    const filterPills: Array<{ id: SubItemFilter; label: string }> = [
      { id: 'all', label: `${t('tool.tasks.filterAll')} (${counts.total})` },
    ]
    if (running + queued > 0) {
      filterPills.push({ id: 'running', label: `${t('tool.tasks.filterActive')} (${running + queued})` })
    }
    filterPills.push({ id: 'matched', label: `${t('tool.tasks.statusMatched')} (${matched})` })
    filterPills.push({ id: 'unmatched', label: `${t('tool.tasks.statusUnmatched')} (${unmatched})` })
    if (failed > 0) {
      filterPills.push({ id: 'failed', label: `${t('tool.tasks.statusFailed')} (${failed})` })
    }
    map.set(task.id, { counts, runningItems, filteredItems, filterPills })
  }
  return map
})

function getTaskSubView(taskId: string): TaskSubView {
  return taskSubViewMap.value.get(taskId) ?? EMPTY_SUB_VIEW
}

function progressPct(task: ToolTaskEntry): number | null {
  if (task.status === 'completed') return 100
  if (task.total !== null && task.total > 0) {
    return Math.min(100, Math.round((task.processed / task.total) * 100))
  }
  return null
}

function hasRetryableSubItems(task: ToolTaskEntry): boolean {
  if (task.status === 'running' || task.status === 'queued') return false
  return Boolean(
    task.subItems?.some(
      (it) =>
        it.status === 'failed' || it.status === 'unmatched' || it.status === 'cancelled',
    ),
  )
}

function reviewTaskUnmatched(task: ToolTaskEntry): void {
  const targets = (task.subItems ?? []).filter(
    (it) => it.status === 'unmatched' || it.status === 'failed' || it.status === 'cancelled',
  )
  if (targets.length === 0) return
  const first: ScrapeSubItem = targets[0]!
  emit('close')
  emit('reviewItems', {
    domain: task.domain ?? first.mediaKind,
    items: targets.map((item) => ({ rootId: item.rootId, relPath: item.relPath })),
    openCandidates: true,
  })
}

function reviewTaskAllResults(task: ToolTaskEntry): void {
  const targets = (task.subItems ?? []).filter((it) => it.status !== 'queued')
  if (targets.length === 0) return
  const first: ScrapeSubItem = targets[0]!
  emit('close')
  emit('reviewItems', {
    domain: task.domain ?? first.mediaKind,
    items: targets.map((item) => ({ rootId: item.rootId, relPath: item.relPath })),
    openCandidates: false,
  })
}

function inspectSubItem(sub: ScrapeSubItem): void {
  emit('close')
  emit('inspectItem', {
    domain: sub.mediaKind,
    rootId: sub.rootId,
    relPath: sub.relPath,
    openCandidates: sub.status === 'unmatched' || sub.status === 'failed',
  })
}

function openSubItemBookEditor(sub: ScrapeSubItem): void {
  emit('close')
  emit('openBookEditor', {
    domain: sub.mediaKind,
    rootId: sub.rootId,
    relPath: sub.relPath,
  })
}

function formatTime(ms: number): string {
  return new Date(ms).toLocaleTimeString([], {
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  })
}

function formatElapsed(task: ToolTaskEntry): string {
  const end = task.finishedAt ?? nowMs.value
  const secs = Math.max(0, Math.floor((end - task.startedAt) / 1000))
  if (secs < 60) return `${secs}s`
  const m = Math.floor(secs / 60)
  const s = secs % 60
  return `${m}m ${s}s`
}
</script>

<template><Sheet :open="open" @update:open="(v: boolean) => { if (!v) { emit('close') } }"><SheetContent side="responsive" class="p-0 sm:max-w-xl"><SheetHeader class="flex-row items-center justify-between gap-2 pr-10"><div class="min-w-0"><SheetTitle class="truncate">{{ t('tool.tasks.title') }}</SheetTitle><SheetDescription class="truncate">{{ t('tool.tasks.subtitle') }}</SheetDescription></div></SheetHeader><div class="border-b border-border px-5 py-2.5 shrink-0"><div class="flex flex-wrap items-center justify-between gap-2">
        <div class="no-scrollbar -m-1 max-w-full overflow-x-auto overflow-y-hidden p-1">
          <SegmentedControl size="sm" v-model="statusFilter" :options="[
              { value: 'all', label: `${t('tool.tasks.filterAll')} (${taskStore.persistentTasks.length})` },
              { value: 'active', label: `${t('tool.tasks.filterActive')} (${taskStore.activeCount})` },
              { value: 'completed', label: t('tool.tasks.filterCompleted') },
              { value: 'failed', label: t('tool.tasks.filterFailed') },
            ]" />
        </div><Button variant="outline" v-if="hasCompleted" @click="taskStore.clearCompleted()"><component :is="LuTrash2" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.tasks.clearCompleted') }}</Button>
      </div></div><div class="flex-1 overflow-y-auto p-5"><div class="space-y-3.5">
      <!-- Empty State --><MdEmptyState
        v-if="filteredTasks.length === 0"
        :icon="LuClock"
        :title="t('tool.tasks.emptyTitle')"
        :description="t('tool.tasks.emptyDesc')"
        class="rounded-lg bg-muted"
      /><!-- MD3 Tonal Task Cards --><div v-else class="space-y-3.5">
        <div
          v-for="task in filteredTasks"
          :key="task.id"
          class="rounded-lg border border-border bg-card overflow-hidden"
        >
          <div class="space-y-3.5 p-4 sm:p-5">
            <!-- Top Row: Icon + Title + Badges + Actions --><div class="flex flex-wrap items-start justify-between gap-3">
              <div class="flex min-w-0 items-start gap-3">
                <div
                  class="mt-0.5 flex h-10 w-10 shrink-0 items-center justify-center rounded-lg"
                  :class="task.status === 'running' || task.status === 'queued' ? 'bg-primary text-primary-foreground' : task.status === 'failed' ? 'bg-destructive/15 text-destructive' : 'bg-success/15 text-success'"
                >
                  <LuLoader2 v-if="task.status === 'running'" class="h-4 w-4 animate-spin" aria-hidden="true" /><LuClock v-else-if="task.status === 'queued'" class="h-4 w-4" aria-hidden="true" /><LuSparkles v-else-if="task.kind === 'scrape'" class="h-4 w-4" aria-hidden="true" /><LuFileSignature v-else-if="task.kind === 'rename'" class="h-4 w-4" aria-hidden="true" /><LuFolderSearch v-else class="h-4 w-4" aria-hidden="true" />
                </div><div class="min-w-0">
                  <div class="flex flex-wrap items-center gap-2">
                    <h3 class="text-sm font-medium text-foreground">
                      {{ task.title }}
                    </h3><span
                      class="text-[11px] font-medium rounded-full px-2.5 py-0.5"
                      :class="task.status === 'running' ? 'bg-primary text-primary-foreground' : task.status === 'queued' ? 'bg-muted text-muted-foreground' : task.status === 'failed' ? 'bg-destructive/15 text-destructive' : 'bg-success/15 text-success'"
                    >
                      {{
                        task.status === 'running'
                          ? t('tool.tasks.statusRunning')
                          : task.status === 'queued'
                            ? t('tool.tasks.statusQueued')
                            : task.status === 'failed'
                              ? t('tool.tasks.statusFailed')
                              : t('tool.tasks.filterCompleted')
                      }}
                    </span><span
                      v-if="task.strategyLabel"
                      class="text-[11px] font-medium rounded-full bg-muted px-2 py-0.5 text-muted-foreground"
                    >
                      {{ task.strategyLabel }}
                    </span><span
                      v-if="task.concurrency && task.concurrency > 1"
                      class="text-[11px] font-medium rounded-full bg-muted px-2 py-0.5 font-mono text-muted-foreground"
                    >
                      {{ t('tool.tasks.concurrency', { n: task.concurrency }) }}
                    </span><span class="text-[11px] font-medium font-mono text-muted-foreground">
                      {{ formatTime(task.startedAt) }} · {{ t('tool.tasks.elapsed') }} {{ formatElapsed(task) }}
                    </span>
                  </div><!-- Structured Live Progress & Quota Counters --><div
                    v-if="task.subItems && task.subItems.length > 0"
                    class="text-[11px] font-medium mt-2 flex flex-wrap items-center gap-1.5"
                  >
                    <span
                      class="rounded-full bg-muted px-2.5 py-0.5 font-mono text-foreground"
                    >
                      {{ task.processed }} / {{ task.total ?? task.subItems.length }}
                      <template v-if="progressPct(task) !== null">({{ progressPct(task) }}%)</template>
                    </span><span
                      v-if="getTaskSubView(task.id).counts.matched > 0"
                      class="inline-flex items-center gap-1 rounded-full bg-success/15 px-2.5 py-0.5 text-success"
                    >
                      <LuCheckCircle2 class="h-3 w-3" aria-hidden="true" /><span>{{ t('tool.tasks.statusMatched') }} {{ getTaskSubView(task.id).counts.matched }}</span>
                    </span><span
                      v-if="getTaskSubView(task.id).counts.running > 0"
                      class="inline-flex items-center gap-1 rounded-full bg-primary px-2.5 py-0.5 text-primary-foreground"
                    >
                      <LuLoader2 class="h-3 w-3 animate-spin" aria-hidden="true" /><span>{{ t('tool.tasks.filterActive') }} {{ getTaskSubView(task.id).counts.running }}</span>
                    </span><span
                      v-if="getTaskSubView(task.id).counts.queued > 0"
                      class="rounded-full bg-muted px-2.5 py-0.5 text-muted-foreground"
                    >
                      {{ t('tool.tasks.statusQueued') }} {{ getTaskSubView(task.id).counts.queued }}
                    </span><span
                      v-if="getTaskSubView(task.id).counts.unmatched > 0"
                      class="inline-flex items-center gap-1 rounded-full bg-warning/15 px-2.5 py-0.5 text-warning"
                    >
                      <LuAlertCircle class="h-3 w-3" aria-hidden="true" /><span>{{ t('tool.tasks.statusUnmatched') }} {{ getTaskSubView(task.id).counts.unmatched }}</span>
                    </span><span
                      v-if="getTaskSubView(task.id).counts.failed > 0"
                      class="inline-flex items-center gap-1 rounded-full bg-destructive/15 px-2.5 py-0.5 text-destructive"
                    >
                      <LuAlertCircle class="h-3 w-3" aria-hidden="true" /><span>{{ t('tool.tasks.statusFailed') }} {{ getTaskSubView(task.id).counts.failed }}</span>
                    </span>
                  </div><p v-else class="text-xs mt-1 text-muted-foreground">
                    <template v-if="task.status === 'running' && task.total">
                      {{ task.processed.toLocaleString() }} / {{ task.total.toLocaleString() }} ·
                      {{ task.detail }}
                    </template><template v-else>
                      {{ task.detail }}
                    </template>
                  </p><!-- Currently Processing Active Lanes Banner --><div
                    v-if="task.status === 'running' && getTaskSubView(task.id).runningItems.length > 0"
                    class="text-[11px] font-medium mt-2 flex flex-wrap items-center gap-1.5 text-primary"
                  >
                    <span>{{ t('tool.tasks.runningNow') }}:</span><span
                      v-for="rItem in getTaskSubView(task.id).runningItems"
                      :key="rItem.relPath"
                      class="inline-flex max-w-[18rem] items-center gap-1 rounded-full bg-primary/70 px-2.5 py-0.5 text-primary-foreground"
                    >
                      <LuLoader2 class="h-3 w-3 shrink-0 animate-spin" aria-hidden="true" /><span class="truncate">{{ rItem.fileName }}</span>
                    </span>
                  </div>
                </div>
              </div><!-- Task-Level Actions --><div class="flex shrink-0 flex-wrap items-center gap-2">
                <Button variant="destructive" v-if="task.cancellable && (task.status === 'running' || task.status === 'queued')" @click="taskStore.cancelTask(task.id)"><component :is="LuBan" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.tasks.cancel') }}</Button><Button variant="secondary" v-if="task.subItems && task.processed > 0" @click="reviewTaskAllResults(task)"><component :is="LuSlidersHorizontal" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.tasks.reviewAllResults', { count: task.processed }) }}</Button><Button v-if="hasRetryableSubItems(task)" @click="reviewTaskUnmatched(task)"><component :is="LuColumns3" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.tasks.reviewUnmatched') }}</Button><Button variant="outline" v-if="hasRetryableSubItems(task)" @click="taskStore.retryTaskFailedOrUnmatched(task.id)"><component :is="LuRotateCcw" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.tasks.retryUnfinished') }}</Button><Button variant="outline" v-if="task.subItems && task.subItems.length > 0" @click="toggleExpand(task.id)"><span>{{ t('tool.tasks.details') }} ({{ task.subItems.length }})</span><LuChevronUp v-if="expandedTaskIds.has(task.id)" class="h-4 w-4" aria-hidden="true" /><LuChevronDown v-else class="h-4 w-4" aria-hidden="true" /></Button><Button variant="ghost" size="icon" :title="t('tool.tasks.removeRecord')" v-if="task.status !== 'running' && task.status !== 'queued'" :aria-label="t('tool.tasks.removeRecord')" @click="taskStore.removeTask(task.id)"><component :is="LuTrash2" class="size-4" aria-hidden="true" /></Button>
              </div>
            </div><!-- Progress Bar --><Progress :model-value="progressPct(task)" :indeterminate="(task.status === 'running' || task.status === 'queued') && progressPct(task) === null" :aria-label="task.title" />
          </div><!-- Expandable Sub-Items Panel --><div
            v-if="task.subItems && expandedTaskIds.has(task.id)"
            class="bg-card"
          >
            <!-- Sub-item Filter Strip --><div
              class="flex flex-wrap items-center gap-1.5 bg-muted/60 px-4 py-2.5 sm:px-5"
            >
              <Button size="xs" :variant="(getSubFilter(task.id) === pill.id) ? 'default' : 'outline'" v-for="pill in getTaskSubView(task.id).filterPills" :key="pill.id" @click="setSubFilter(task.id, pill.id)" class="h-7 rounded-md text-xs"><span>{{ pill.label }}</span></Button>
            </div><div
              v-if="getTaskSubView(task.id).filteredItems.length === 0"
              class="text-xs py-6 text-center text-muted-foreground"
            >
              {{ t('tool.tasks.noSubItemsInFilter') }}
            </div><div
              v-else
              class="max-h-96 divide-y divide-border/30 overflow-y-auto"
            >
              <div
                v-for="sub in getTaskSubView(task.id).filteredItems"
                :key="`${sub.rootId}:${sub.relPath}`"
                class="text-xs flex flex-wrap items-center justify-between gap-3 px-4 py-2.5 transition hover:bg-muted sm:px-5"
              >
                <div class="min-w-0 flex-1">
                  <div class="flex flex-wrap items-center gap-2">
                    <p class="text-sm font-medium truncate text-foreground">
                      {{ sub.matchedTitle || sub.fileName }}
                    </p><span
                      v-if="sub.matchedSubtitle"
                      class="text-xs truncate text-muted-foreground"
                    >
                      · {{ sub.matchedSubtitle }}
                    </span>
                  </div><p class="text-[11px] font-medium mt-0.5 truncate font-mono text-muted-foreground">
                    {{ sub.relPath }}
                  </p><!-- Missing-Only Anomaly Badges --><div
                    v-if="
                      (sub.status === 'matched' || sub.status === 'unmatched') &&
                      (sub.hasCover === false || sub.hasSummary === false || sub.hasTags === false)
                    "
                    class="text-[11px] font-medium mt-1 flex flex-wrap items-center gap-1"
                  >
                    <span
                      v-if="sub.hasCover === false"
                      class="rounded-full bg-warning/15 px-2 py-0.5 text-warning"
                    >
                      {{ t('tool.tasks.badgeNoCover') }}
                    </span><span
                      v-if="sub.hasSummary === false"
                      class="rounded-full bg-muted px-2 py-0.5 text-muted-foreground"
                    >
                      {{ t('tool.tasks.badgeNoSummary') }}
                    </span><span
                      v-if="sub.hasTags === false"
                      class="rounded-full bg-muted px-2 py-0.5 text-muted-foreground"
                    >
                      {{ t('tool.tasks.badgeNoTags') }}
                    </span>
                  </div>
                </div><div class="flex shrink-0 flex-wrap items-center gap-2">
                  <span
                    v-if="typeof sub.confidence === 'number'"
                    class="text-[11px] font-medium rounded-full bg-muted px-2 py-0.5 font-mono text-muted-foreground"
                    :title="t('tool.tasks.confidenceTooltip')"
                  >
                    {{ sub.confidence }}%
                  </span><span
                    v-if="sub.status === 'matched'"
                    class="text-xs font-medium inline-flex items-center gap-1 text-success"
                  >
                    <LuCheckCircle2 class="h-3.5 w-3.5" aria-hidden="true" /><span>{{ t('tool.tasks.statusMatched') }}</span>
                  </span><span
                    v-else-if="sub.status === 'unmatched'"
                    class="text-xs font-medium inline-flex items-center gap-1 text-warning"
                  >
                    <LuAlertCircle class="h-3.5 w-3.5" aria-hidden="true" /><span>{{ t('tool.tasks.statusUnmatched') }}</span>
                  </span><span
                    v-else-if="sub.status === 'running'"
                    class="text-xs font-medium inline-flex items-center gap-1 text-primary"
                  >
                    <LuLoader2 class="h-3.5 w-3.5 animate-spin" aria-hidden="true" /><span>{{ t('tool.tasks.statusRunning') }}</span>
                  </span><span
                    v-else-if="sub.status === 'failed'"
                    class="text-xs font-medium inline-flex max-w-[14rem] items-center gap-1 truncate text-destructive"
                    :title="sub.error"
                  >
                    <LuAlertCircle class="h-3.5 w-3.5 shrink-0" aria-hidden="true" /><span class="truncate">{{ sub.error || t('tool.tasks.statusFailed') }}</span>
                  </span><span
                    v-else-if="sub.status === 'cancelled'"
                    class="text-xs font-medium text-muted-foreground"
                  >
                    {{ t('tool.tasks.statusCancelled') }}
                  </span><span v-else class="text-xs font-medium text-muted-foreground">
                    {{ t('tool.tasks.statusQueued') }}
                  </span><div
                    v-if="sub.status !== 'running' && sub.status !== 'queued'"
                    class="ml-1 flex items-center gap-1"
                  >
                    <Button variant="secondary" @click="inspectSubItem(sub)"><component :is="LuPencil" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.tasks.editMetadata') }}</Button><Button variant="outline" v-if="sub.mediaKind === 'book'" @click="openSubItemBookEditor(sub)"><component :is="LuBookOpen" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.tasks.editBookContent') }}</Button>
                  </div>
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div></div></SheetContent></Sheet></template>
