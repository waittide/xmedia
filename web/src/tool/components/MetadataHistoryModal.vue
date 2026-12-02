<script setup lang="ts">
import {
  Badge,
  Button,
  Checkbox,
  SegmentedControl,
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
} from '@/components/ui'
import { ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuAlertCircle,
  LuChevronDown,
  LuChevronUp,
  LuClock,
  LuFileSignature,
  LuLoader2,
  LuPencil,
  LuRotateCcw,
} from 'vue-icons-plus/lu'
import { useSnackbarStore } from '@/stores/snackbar'
import { toolApi } from '../api'
import type { MetadataHistoryBatchDto, RenameHistoryBatchDto } from '../types'

const props = withDefaults(
  defineProps<{
    open: boolean
    rootId?: string | null
    initialTab?: 'metadata' | 'rename'
  }>(),
  {
    rootId: null,
    initialTab: 'metadata',
  },
)

const emit = defineEmits<{
  close: []
  restored: []
}>()

const { t } = useI18n()
const snackbar = useSnackbarStore()

const activeTab = ref<'metadata' | 'rename'>('metadata')
const scopeAllRoots = ref(false)
const loading = ref(false)
const undoingId = ref<string | null>(null)
const errorMsg = ref<string | null>(null)

const metadataBatches = ref<MetadataHistoryBatchDto[]>([])
const renameBatches = ref<RenameHistoryBatchDto[]>([])
const expandedIds = ref<Set<string>>(new Set())

let historyLoadSeq = 0

async function loadHistory(): Promise<void> {
  const seq = ++historyLoadSeq
  loading.value = true
  errorMsg.value = null
  const rid = scopeAllRoots.value ? undefined : props.rootId || undefined
  try {
    const [metaRes, renameRes] = await Promise.all([
      toolApi.listMetadataHistory(rid),
      toolApi.listRenameHistory(rid),
    ])
    if (seq !== historyLoadSeq || !props.open) return
    metadataBatches.value = metaRes
    renameBatches.value = renameRes
  } catch (err) {
    if (seq !== historyLoadSeq) return
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    if (seq === historyLoadSeq) {
      loading.value = false
    }
  }
}

watch(
  () => props.open,
  (isOpen) => {
    if (isOpen) {
      activeTab.value = props.initialTab
      errorMsg.value = null
      void loadHistory()
    }
  },
  { immediate: true },
)

watch(scopeAllRoots, () => {
  if (props.open) void loadHistory()
})

function toggleExpand(id: string): void {
  const next = new Set(expandedIds.value)
  if (next.has(id)) next.delete(id)
  else next.add(id)
  expandedIds.value = next
}

function formatUnix(secs: number): string {
  return new Date(secs * 1000).toLocaleString([], {
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  })
}

function domainBadge(kind: string): string {
  if (kind === 'book' || kind === 'comic' || kind === 'music' || kind === 'video') {
    return t(`tool.domains.${kind}`)
  }
  return kind
}

async function handleUndoMetadata(batch: MetadataHistoryBatchDto): Promise<void> {
  if (undoingId.value) return
  undoingId.value = batch.batch_id
  errorMsg.value = null
  try {
    const report = await toolApi.undoMetadataBatch(batch.batch_id)
    await loadHistory()
    emit('restored')
    snackbar.show(
      t('tool.modals.history.undoneMeta', {
        label: batch.label,
        count: report.restored_count,
      }),
    )
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    undoingId.value = null
  }
}

async function handleUndoRename(batch: RenameHistoryBatchDto): Promise<void> {
  if (undoingId.value) return
  undoingId.value = batch.batch_id
  errorMsg.value = null
  try {
    const report = await toolApi.undoRenameBatch(batch.batch_id)
    await loadHistory()
    emit('restored')
    snackbar.show(
      t('tool.modals.history.undoneRename', {
        count: report.restored_count,
      }),
    )
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    undoingId.value = null
  }
}
</script>

<template><Sheet :open="open" @update:open="(v: boolean) => { if (!v) { emit('close') } }"><SheetContent side="responsive" class="p-0 sm:max-w-md"><SheetHeader class="flex-row items-center justify-between gap-2 pr-10"><div class="min-w-0"><SheetTitle class="truncate">{{ t('tool.modals.history.title') }}</SheetTitle><SheetDescription class="truncate">{{ t('tool.modals.history.subtitle') }}</SheetDescription></div></SheetHeader><div class="border-b border-border px-5 py-2.5 shrink-0"><div class="flex flex-wrap items-center justify-between gap-2">
        <SegmentedControl size="sm" v-model="activeTab" :options="[
            {
              value: 'metadata',
              label: t('tool.modals.history.tabMetadata', { count: metadataBatches.length }),
              icon: LuPencil,
            },
            {
              value: 'rename',
              label: t('tool.modals.history.tabRename', { count: renameBatches.length }),
              icon: LuFileSignature,
            },
          ]" /><label class="inline-flex cursor-pointer items-start gap-2.5 text-sm"><Checkbox v-if="rootId" v-model="scopeAllRoots" /><span class="min-w-0 leading-snug"><span class="block font-medium text-foreground">{{ t('tool.modals.history.allRoots') }}</span></span></label>
      </div></div><div class="flex-1 overflow-y-auto p-5"><div class="space-y-3">
      <div
        v-if="errorMsg"
        role="alert"
        class="text-xs flex items-start gap-2 rounded-lg bg-destructive/15 px-4 py-3 text-destructive"
      >
        <LuAlertCircle class="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" /><span>{{ errorMsg }}</span>
      </div><div v-if="loading" class="flex items-center justify-center py-14">
        <LuLoader2 class="h-6 w-6 animate-spin text-primary" aria-hidden="true" />
      </div><!-- Tab 1: Metadata History --><template v-else-if="activeTab === 'metadata'">
        <MdEmptyState
          v-if="metadataBatches.length === 0"
          compact
          :icon="LuClock"
          :title="t('tool.modals.history.emptyMetaTitle')"
          :description="t('tool.modals.history.emptyMetaDesc')"
          class="rounded-lg bg-muted"
        /><div
          v-for="batch in metadataBatches"
          :key="batch.batch_id"
          class="overflow-hidden rounded-lg bg-background"
        >
          <div class="flex w-full items-center gap-3 rounded-md px-3 py-2 text-left text-sm transition-colors"><div class="min-w-0 flex-1"><div class="flex items-center gap-1.5"><Badge variant="secondary" class="px-1.5 py-0 text-[10px]">{{ domainBadge(batch.media_kind) }}</Badge><p class="truncate font-medium text-foreground">{{ batch.label }}</p></div><p class="truncate text-xs text-muted-foreground">{{ `${formatUnix(batch.created_at_unix)} · ${t('tool.modals.history.filesCount', { count: batch.updated_count })}` }}</p></div><div class="shrink-0"><Button variant="ghost" size="icon-sm" :title="t('tool.modals.history.viewDetails')" :aria-label="t('tool.modals.history.viewDetails')" @click="toggleExpand(batch.batch_id)"><component :is="expandedIds.has(batch.batch_id) ? LuChevronUp : LuChevronDown" class="size-4" aria-hidden="true" /></Button><Button variant="secondary" :loading="undoingId === batch.batch_id" :disabled="undoingId !== null" @click="handleUndoMetadata(batch)"><component :is="LuRotateCcw" v-if="!(undoingId === batch.batch_id)" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.modals.history.undo') }}</Button></div></div><div
            v-if="expandedIds.has(batch.batch_id)"
            class="max-h-44 divide-y divide-border/35 overflow-y-auto bg-muted/50 px-4 py-1"
          >
            <div v-for="rec in batch.records" :key="rec.rel_path" class="py-1.5">
              <div class="text-xs truncate font-medium text-foreground">{{ rec.file_name }}</div><div class="text-[11px] font-medium truncate font-mono text-muted-foreground">
                {{ rec.rel_path }}
              </div>
            </div>
          </div>
        </div>
      </template><!-- Tab 2: Rename History --><template v-else>
        <MdEmptyState
          v-if="renameBatches.length === 0"
          compact
          :icon="LuClock"
          :title="t('tool.modals.history.emptyRenameTitle')"
          :description="t('tool.modals.history.emptyRenameDesc')"
          class="rounded-lg bg-muted"
        /><div
          v-for="batch in renameBatches"
          :key="batch.batch_id"
          class="overflow-hidden rounded-lg bg-background"
        >
          <div class="flex w-full items-center gap-3 rounded-md px-3 py-2 text-left text-sm transition-colors"><div class="min-w-0 flex-1"><p class="truncate font-medium text-foreground">{{ t('tool.modals.history.batchRenameTitle', { count: batch.moved_count }) }}</p><p class="truncate text-xs text-muted-foreground">{{ formatUnix(batch.created_at_unix) }}</p></div><div class="shrink-0"><Button variant="ghost" size="icon-sm" :title="t('tool.modals.history.viewDetails')" :aria-label="t('tool.modals.history.viewDetails')" @click="toggleExpand(batch.batch_id)"><component :is="expandedIds.has(batch.batch_id) ? LuChevronUp : LuChevronDown" class="size-4" aria-hidden="true" /></Button><Button variant="secondary" :loading="undoingId === batch.batch_id" :disabled="undoingId !== null" @click="handleUndoRename(batch)"><component :is="LuRotateCcw" v-if="!(undoingId === batch.batch_id)" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.modals.history.undo') }}</Button></div></div><div
            v-if="expandedIds.has(batch.batch_id)"
            class="text-[11px] font-medium max-h-44 divide-y divide-border/35 overflow-y-auto bg-muted/50 px-4 py-1 font-mono"
          >
            <div v-for="mv in batch.moves" :key="mv.to_rel_path" class="space-y-0.5 py-1.5">
              <div class="truncate text-muted-foreground">
                {{ t('tool.modals.history.fromPrefix') }}{{ mv.from_rel_path }}
              </div><div class="truncate text-primary">
                {{ t('tool.modals.history.toPrefix') }}{{ mv.to_rel_path }}
              </div>
            </div>
          </div>
        </div>
      </template>
    </div></div></SheetContent></Sheet></template>
