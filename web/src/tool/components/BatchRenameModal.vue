<script setup lang="ts">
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
  SegmentedControl,
} from '@/components/ui'
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuAlertTriangle,
  LuArrowRight,
  LuCheck,
  LuFileSignature,
  LuRefreshCw,
  LuUndo2,
} from 'vue-icons-plus/lu'
import { useActionFeedback } from '@/composables/useActionFeedback'
import type { MediaKind } from '@/types/api'
import { toolApi } from '../api'
import { useToolTaskStore } from '../tasks'
import { DOMAIN_RENAME_TEMPLATE_SPECS } from '../templates'
import type {
  MediaFileEntry,
  RenameConflictPolicy,
  RenamePlanItem,
  RenameTemplatesDto,
} from '../types'

const props = defineProps<{
  open: boolean
  rootId: string
  entries: MediaFileEntry[]
  skippedOrganizedCount?: number
  templates: RenameTemplatesDto
}>()

const emit = defineEmits<{
  close: []
  renamed: [movedCount: number, movedMap: Record<string, string>]
  openHistory: []
}>()

const { t } = useI18n()

const templateInput = ref('')
const episodeTemplateInput = ref('')
const conflictPolicy = ref<RenameConflictPolicy>('skip')
const focusedVideoInput = ref<'movie' | 'episode'>('movie')
const movieFieldRef = ref<InstanceType<typeof FormField> | null>(null)
const episodeFieldRef = ref<InstanceType<typeof FormField> | null>(null)
const genericFieldRef = ref<InstanceType<typeof FormField> | null>(null)
const plans = ref<RenamePlanItem[]>([])
const excludedPaths = ref<Set<string>>(new Set())
const showUnchanged = ref(false)
const taskStore = useToolTaskStore()
const loadingPreview = ref(false)
const previewFeedback = useActionFeedback()
const previewSpinning = computed(() => loadingPreview.value || previewFeedback.running.value)
const executing = ref(false)
const inlineProgressPct = ref<number | null>(null)
const errorMsg = ref<string | null>(null)

const dominantKind = computed<MediaKind>(() => props.entries[0]?.media_kind ?? 'music')

const tokenChips = computed<string[]>(() => DOMAIN_RENAME_TEMPLATE_SPECS[dominantKind.value].quickChips)

function seedTemplatesForEntries(): void {
  const k = dominantKind.value
  if (k === 'music') {
    templateInput.value = props.templates.music
    episodeTemplateInput.value = ''
  } else if (k === 'comic') {
    templateInput.value = props.templates.comic
    episodeTemplateInput.value = ''
  } else if (k === 'book') {
    templateInput.value = props.templates.book
    episodeTemplateInput.value = ''
  } else {
    templateInput.value = props.templates.video_movie
    episodeTemplateInput.value = props.templates.video_episode
    const looksLikeEpisode = props.entries.some((e) => /s\d{1,2}e\d{1,3}/i.test(e.file_name))
    focusedVideoInput.value = looksLikeEpisode ? 'episode' : 'movie'
  }
}

let debounceTimer: ReturnType<typeof setTimeout> | null = null
let requestSeq = 0
let suppressPreviewWatch = false

function clearDebounceTimer(): void {
  if (debounceTimer) {
    clearTimeout(debounceTimer)
    debounceTimer = null
  }
}

async function runPreview(): Promise<void> {
  if (!props.open || props.entries.length === 0) return
  const seq = ++requestSeq
  loadingPreview.value = true
  inlineProgressPct.value = 0
  errorMsg.value = null
  const taskId = 'rename:preview'
  taskStore.startTask({
    id: taskId,
    kind: 'rename',
    title: t('tool.modals.batchRename.title', { count: props.entries.length }),
    total: props.entries.length,
    ephemeral: true,
  })
  try {
    const nextPlans = await toolApi.previewRename(
      props.rootId,
      props.entries.map((e) => e.rel_path),
      templateInput.value.trim() || null,
      dominantKind.value,
      dominantKind.value === 'video' ? episodeTemplateInput.value.trim() || null : undefined,
      (prog) => {
        if (seq !== requestSeq) return
        taskStore.updateTask(taskId, prog)
        if (prog.total && prog.total > 0) {
          inlineProgressPct.value = Math.min(100, Math.round((prog.processed / prog.total) * 100))
        }
      },
      conflictPolicy.value,
    )
    if (seq !== requestSeq || !props.open) return
    plans.value = nextPlans
    taskStore.completeTask(taskId, `${nextPlans.length}`)
  } catch (err) {
    if (seq !== requestSeq) return
    plans.value = []
    const msg = err instanceof Error ? err.message : String(err)
    errorMsg.value = msg
    taskStore.failTask(taskId, msg)
  } finally {
    if (seq === requestSeq) {
      loadingPreview.value = false
      inlineProgressPct.value = null
    }
  }
}

watch(
  () => props.open,
  (isOpen) => {
    clearDebounceTimer()
    if (isOpen) {
      suppressPreviewWatch = true
      excludedPaths.value = new Set()
      showUnchanged.value = false
      conflictPolicy.value = 'skip'
      seedTemplatesForEntries()
      void nextTick(() => {
        suppressPreviewWatch = false
      })
      void runPreview()
    } else {
      requestSeq += 1
    }
  },
  { immediate: true },
)

watch([templateInput, episodeTemplateInput], () => {
  if (!props.open || suppressPreviewWatch) return
  clearDebounceTimer()
  debounceTimer = setTimeout(() => {
    debounceTimer = null
    void runPreview()
  }, 260)
})

watch(conflictPolicy, () => {
  if (!props.open || suppressPreviewWatch) return
  clearDebounceTimer()
  void runPreview()
})

onBeforeUnmount(() => {
  clearDebounceTimer()
  requestSeq += 1
})

function resolveInputEl(field: InstanceType<typeof FormField> | null): HTMLInputElement | null {
  const raw = field?.inputRef
  return raw instanceof HTMLInputElement ? raw : null
}

async function insertTokenAtCursor(
  model: { value: string },
  inputEl: HTMLInputElement | null,
  tok: string,
): Promise<void> {
  if (!inputEl) {
    model.value = `${model.value}${tok}`
    return
  }
  const start = inputEl.selectionStart ?? model.value.length
  const end = inputEl.selectionEnd ?? start
  const nextVal = `${model.value.slice(0, start)}${tok}${model.value.slice(end)}`
  model.value = nextVal
  await nextTick()
  inputEl.focus()
  const caret = start + tok.length
  inputEl.setSelectionRange(caret, caret)
}

function appendChip(tok: string): void {
  if (dominantKind.value === 'video' && focusedVideoInput.value === 'episode') {
    void insertTokenAtCursor(episodeTemplateInput, resolveInputEl(episodeFieldRef.value), tok)
  } else if (dominantKind.value === 'video') {
    void insertTokenAtCursor(templateInput, resolveInputEl(movieFieldRef.value), tok)
  } else {
    void insertTokenAtCursor(templateInput, resolveInputEl(genericFieldRef.value), tok)
  }
}

function toggleRowExcluded(fromRelPath: string): void {
  const next = new Set(excludedPaths.value)
  if (next.has(fromRelPath)) {
    next.delete(fromRelPath)
  } else {
    next.add(fromRelPath)
  }
  excludedPaths.value = next
}

const activePlans = computed(() =>
  plans.value.filter((p) => !excludedPaths.value.has(p.from_rel_path)),
)

const unchangedCount = computed(() => plans.value.filter((p) => p.unchanged).length)
const visiblePlans = computed(() =>
  showUnchanged.value ? plans.value : plans.value.filter((p) => !p.unchanged),
)

const actionableCount = computed(
  () => activePlans.value.filter((p) => !p.unchanged && !p.conflict).length,
)

const conflictCount = computed(() => activePlans.value.filter((p) => Boolean(p.conflict)).length)
const overwriteCount = computed(
  () => activePlans.value.filter((p) => !p.unchanged && !p.conflict && p.will_overwrite).length,
)

const skippedSummaryText = computed(() => {
  const org = props.skippedOrganizedCount ?? 0
  const unch = unchangedCount.value
  if (org > 0 && unch > 0) {
    return t('tool.modals.batchRename.skippedBoth', { organized: org, unchanged: unch })
  }
  if (org > 0) {
    return t('tool.modals.batchRename.skippedOrganized', { count: org })
  }
  if (unch > 0) {
    return t('tool.modals.batchRename.skippedUnchanged', { count: unch })
  }
  return ''
})

async function handleExecute(): Promise<void> {
  if (actionableCount.value === 0 || executing.value) return
  executing.value = true
  inlineProgressPct.value = 0
  errorMsg.value = null
  const totalToMove = actionableCount.value
  const taskId = `rename:execute:${Date.now()}`
  taskStore.startTask({
    id: taskId,
    kind: 'rename',
    title: `${t('tool.actions.batchRename')} (${totalToMove})`,
    total: totalToMove,
    ephemeral: false,
  })
  try {
    const selected = activePlans.value.filter((p) => !p.unchanged && !p.conflict)
    if (selected.length === 0) return
    const movedMap: Record<string, string> = {}
    for (const p of selected) {
      movedMap[p.from_rel_path] = p.to_rel_path
    }
    const res = await toolApi.executeRename(props.rootId, selected, (prog) => {
      taskStore.updateTask(taskId, prog)
      if (prog.total && prog.total > 0) {
        inlineProgressPct.value = Math.min(100, Math.round((prog.processed / prog.total) * 100))
      }
    })
    taskStore.completeTask(taskId, `${res.moved_count}`)
    emit('renamed', res.moved_count, movedMap)
    emit('close')
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err)
    errorMsg.value = msg
    taskStore.failTask(taskId, msg)
  } finally {
    executing.value = false
    inlineProgressPct.value = null
  }
}
</script>

<template><Dialog :open="open" :disable-close="!(!executing)" @update:open="(v: boolean) => { if (!v) { !executing && emit('close') } }"><DialogContent :disable-close="!(!executing)" class="flex flex-col sm:max-w-4xl"><DialogHeader class="flex-row items-start justify-between gap-3 pr-8"><div class="flex min-w-0 flex-col gap-1"><DialogTitle class="flex items-center gap-2"><LuFileSignature class="h-5 w-5" aria-hidden="true" /><span>{{ t('tool.modals.batchRename.title', { count: entries.length }) }}</span></DialogTitle><DialogDescription>{{ t('tool.modals.batchRename.subtitle') }}</DialogDescription></div></DialogHeader><div class="space-y-4 py-1">
      <Progress :model-value="inlineProgressPct" v-if="(loadingPreview || executing) && inlineProgressPct !== null" :aria-label="t('tool.modals.batchRename.progressAria')" /><!-- Template Editor --><div class="space-y-3 rounded-lg bg-background p-4">
        <template v-if="dominantKind === 'video'">
          <div class="grid grid-cols-1 gap-2.5 sm:grid-cols-12">
            <div class="sm:col-span-5">
              <FormField size="sm" ref="movieFieldRef" v-model="templateInput" :label="t('tool.modals.batchRename.movieTemplate')" placeholder="{title} ({year})/{title} ({year})" @focus="focusedVideoInput = 'movie'" />
            </div><div class="sm:col-span-5">
              <FormField size="sm" ref="episodeFieldRef" v-model="episodeTemplateInput" :label="t('tool.modals.batchRename.episodeTemplate')" placeholder="{show} ({year})/Season {season:2}/{show} - S{season:2}E{episode:2}" @focus="focusedVideoInput = 'episode'" />
            </div><div class="flex items-end sm:col-span-2">
              <Button variant="outline" :loading="previewSpinning" @click="previewFeedback.run(runPreview)" class="w-full"><component :is="previewFeedback.done.value && !previewSpinning ? LuCheck : LuRefreshCw" v-if="!(previewSpinning)" class="size-4 shrink-0" aria-hidden="true" />{{
                  previewFeedback.done.value && !previewSpinning
                    ? t('tool.common.refreshed')
                    : t('tool.common.refresh')
                }}</Button>
            </div>
          </div>
        </template><div v-else class="flex items-end gap-2">
          <div class="min-w-0 flex-1">
            <FormField size="sm" ref="genericFieldRef" v-model="templateInput" :label="t('tool.modals.batchRename.genericLabel')" :placeholder="t('tool.modals.batchRename.genericPlaceholder')" />
          </div><Button variant="outline" :loading="previewSpinning" @click="previewFeedback.run(runPreview)"><component :is="previewFeedback.done.value && !previewSpinning ? LuCheck : LuRefreshCw" v-if="!(previewSpinning)" class="size-4 shrink-0" aria-hidden="true" />{{
              previewFeedback.done.value && !previewSpinning
                ? t('tool.common.refreshed')
                : t('tool.common.refresh')
            }}</Button>
        </div><div class="flex flex-wrap items-center gap-1.5">
          <span class="text-xs font-medium text-muted-foreground">
            {{ t('tool.modals.batchRename.tokensLabel') }}
          </span><Button size="xs" variant="outline" v-for="chip in tokenChips" :key="chip" @click="appendChip(chip)" class="h-7 rounded-md text-xs"><span>{{ chip }}</span></Button>
        </div><div class="flex flex-wrap items-center gap-2 pt-2">
          <span class="text-xs font-medium text-muted-foreground">
            {{ t('tool.modals.batchRename.conflictLabel') }}
          </span><SegmentedControl size="sm" v-model="conflictPolicy" :options="[
              {
                value: 'skip',
                label: t('tool.modals.batchRename.policySkip'),
                title: t('tool.modals.batchRename.policySkipHint'),
              },
              {
                value: 'auto_suffix',
                label: t('tool.modals.batchRename.policySuffix'),
                title: t('tool.modals.batchRename.policySuffixHint'),
              },
              {
                value: 'overwrite',
                label: t('tool.modals.batchRename.policyOverwrite'),
                title: t('tool.modals.batchRename.policyOverwriteHint'),
              },
            ]" /><span
            v-if="conflictCount > 0 && conflictPolicy === 'skip'"
            class="text-xs text-warning"
          >
            {{ t('tool.modals.batchRename.conflictNotice', { count: conflictCount }) }}
          </span><span v-else-if="overwriteCount > 0" class="text-xs text-warning">
            {{ t('tool.modals.batchRename.overwriteNotice', { count: overwriteCount }) }}
          </span>
        </div>
      </div><!-- Preview Diff List --><div class="space-y-2">
        <div
          v-if="errorMsg"
          role="alert"
          class="text-xs rounded-lg bg-destructive/15 px-3.5 py-2.5 text-destructive"
        >
          {{ errorMsg }}
        </div><div
          v-if="skippedSummaryText"
          class="text-xs flex flex-wrap items-center justify-between gap-2 rounded-lg bg-background px-3.5 py-2 text-muted-foreground"
        >
          <span>{{ skippedSummaryText }}</span><Button variant="ghost" v-if="unchangedCount > 0" @click="showUnchanged = !showUnchanged">{{
              showUnchanged
                ? t('tool.modals.batchRename.hideUnchanged')
                : t('tool.modals.batchRename.showUnchanged', { count: unchangedCount })
            }}</Button>
        </div><div
          v-if="!loadingPreview && visiblePlans.length === 0 && plans.length > 0"
          class="text-xs rounded-lg bg-background py-8 text-center text-muted-foreground"
        >
          {{ t('tool.modals.batchRename.allMatchedEmpty') }}
        </div><div
          v-for="item in visiblePlans"
          :key="item.from_rel_path"
          class="rounded-lg bg-background p-3 transition"
          :class="item.unchanged || excludedPaths.has(item.from_rel_path) ? 'opacity-50' : ''"
        >
          <div class="text-xs flex flex-wrap items-center gap-2">
            <Checkbox :disabled="item.unchanged" :aria-label="item.from_rel_path" :model-value="!item.unchanged && !excludedPaths.has(item.from_rel_path)" @change="toggleRowExcluded(item.from_rel_path)" /><span class="font-mono text-muted-foreground">{{ item.from_rel_path }}</span><LuArrowRight class="h-3.5 w-3.5 shrink-0 text-muted-foreground" aria-hidden="true" /><span
              class="font-mono font-medium"
              :class="item.unchanged ? 'text-muted-foreground' : 'text-primary'"
            >
              {{ item.to_rel_path }}
            </span><span
              v-if="item.unchanged"
              class="text-[11px] font-medium ml-auto rounded-full bg-muted px-2 py-0.5 text-muted-foreground"
            >
              {{ t('tool.modals.batchRename.unchangedBadge') }}
            </span><span
              v-else-if="item.conflict"
              class="text-[11px] font-medium ml-auto inline-flex items-center gap-1 rounded-full bg-destructive/15 px-2.5 py-0.5 text-destructive"
            >
              <LuAlertTriangle class="h-3 w-3" aria-hidden="true" />
              {{ item.conflict }}
            </span><span
              v-else-if="item.will_overwrite"
              class="text-[11px] font-medium ml-auto inline-flex items-center gap-1 rounded-full bg-warning/15 px-2.5 py-0.5 text-warning"
            >
              <LuAlertTriangle class="h-3 w-3" aria-hidden="true" />
              {{ t('tool.modals.batchRename.willOverwriteBadge') }}
            </span><span
              v-else
              class="text-[11px] font-medium ml-auto inline-flex items-center gap-1 rounded-full bg-success/15 px-2.5 py-0.5 text-success"
            >
              <LuCheck class="h-3 w-3" aria-hidden="true" />
              {{ t('tool.modals.batchRename.safeArchiveBadge') }}
            </span>
          </div><div
            v-if="item.companion_moves.length > 0"
            class="text-xs mt-1.5 flex flex-wrap items-center gap-1.5 text-muted-foreground"
          >
            <span>{{ t('tool.modals.batchRename.companionsLabel') }}</span><span
              v-for="[cFrom, cTo] in item.companion_moves"
              :key="cFrom"
              class="text-[11px] font-medium rounded-sm bg-card px-2 py-0.5 font-mono"
            >
              {{ cFrom }} → {{ cTo }}
            </span>
          </div>
        </div>
      </div>
    </div><DialogFooter><div class="flex flex-wrap items-center gap-2">
        <span class="text-xs text-muted-foreground">
          {{ t('tool.modals.batchRename.footerSummary', { count: actionableCount }) }}
        </span><Button variant="ghost" @click="emit('openHistory')"><component :is="LuUndo2" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.modals.batchRename.undoHistory') }}</Button>
      </div><div class="flex items-center gap-2">
        <Button variant="ghost" @click="emit('close')">{{ t('tool.common.cancel') }}</Button><Button :loading="executing" :disabled="actionableCount === 0" @click="handleExecute"><component :is="LuCheck" v-if="!(executing)" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.modals.batchRename.executeCount', { count: actionableCount }) }}</Button>
      </div></DialogFooter></DialogContent></Dialog></template>
