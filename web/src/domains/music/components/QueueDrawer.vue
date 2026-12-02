<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { LuDownload, LuTrash2 } from 'vue-icons-plus/lu'
import {
  Button,
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
} from '@/components/ui'
import { useMusicI18n as useI18n } from '../i18n'
import { usePlayerStore } from '../player'
import QueueListContent from './QueueListContent.vue'

const { t } = useI18n()
const playerStore = usePlayerStore()

const restoring = ref(false)
const confirmingClear = ref(false)
const confirmingRestore = ref(false)

const queueSubtitle = computed(() =>
  [t('player.queueSubtitle'), t('common.tracksCount', { count: playerStore.queue.length })]
    .filter(Boolean)
    .join(' · '),
)

watch(
  () => [playerStore.queueOpen, playerStore.queue.length] as const,
  ([isOpen, len]) => {
    if (!isOpen || len === 0) {
      confirmingClear.value = false
      confirmingRestore.value = false
    }
  },
)

function requestClearQueue(): void {
  if (playerStore.queue.length === 0) return
  confirmingRestore.value = false
  confirmingClear.value = true
}

function confirmClearQueue(): void {
  confirmingClear.value = false
  playerStore.clearQueue()
}

async function runRestoreCloudQueue(): Promise<void> {
  if (restoring.value) return
  restoring.value = true
  confirmingRestore.value = false
  try {
    await playerStore.restoreRemoteQueue(true)
  } finally {
    restoring.value = false
  }
}

function requestRestoreCloudQueue(): void {
  confirmingClear.value = false
  if (playerStore.queue.length > 0) {
    confirmingRestore.value = true
    return
  }
  void runRestoreCloudQueue()
}
</script>

<template><Sheet :open="playerStore.queueOpen" @update:open="(v: boolean) => { if (!v) { playerStore.queueOpen = false } }"><SheetContent side="responsive" class="p-0 sm:max-w-md"><SheetHeader class="flex-row items-center justify-between gap-2 pr-10"><div class="min-w-0"><SheetTitle class="truncate">{{ t('player.queueTitle') }}</SheetTitle><SheetDescription class="truncate">{{ queueSubtitle }}</SheetDescription></div></SheetHeader><div class="border-b border-border px-5 py-2.5 shrink-0"><!-- Inline Confirm Clear (avoids closing/flickering sheet and preserves [role="dialog"] E2E flow) --><div
        v-if="confirmingClear"
        class="flex flex-wrap items-center justify-between gap-2 rounded-md bg-destructive/15 px-3 py-2 text-destructive"
      >
        <span class="text-xs">
          {{ t('player.clearQueueConfirm', { count: playerStore.queue.length }) }}
        </span><div class="flex shrink-0 items-center gap-1">
          <Button variant="destructive" @click="confirmClearQueue">{{ t('player.clearQueueConfirmAction') }}</Button><Button variant="ghost" @click="confirmingClear = false">{{ t('player.cancel') }}</Button>
        </div>
      </div><!-- Inline Confirm Restore Cloud Queue --><div
        v-else-if="confirmingRestore"
        class="flex flex-wrap items-center justify-between gap-2 rounded-md bg-secondary px-3 py-2 text-secondary-foreground"
      >
        <span class="text-xs">
          {{ t('player.syncFromCloudConfirm', { count: playerStore.queue.length }) }}
        </span><div class="flex shrink-0 items-center gap-1">
          <Button :loading="restoring" @click="runRestoreCloudQueue">{{ t('player.syncFromCloudConfirmAction') }}</Button><Button variant="ghost" @click="confirmingRestore = false">{{ t('player.cancel') }}</Button>
        </div>
      </div><!-- Default Action Bar --><div
        v-else
        class="flex items-center justify-between gap-2 rounded-md bg-card px-3 py-2"
      >
        <Button variant="ghost" :loading="restoring" @click="requestRestoreCloudQueue"><component :is="LuDownload" v-if="!(restoring)" class="size-4 shrink-0" aria-hidden="true" />{{ t('player.syncFromCloud') }}</Button><Button variant="destructive" v-if="playerStore.queue.length > 0" @click="requestClearQueue"><component :is="LuTrash2" class="size-4 shrink-0" aria-hidden="true" />{{ t('player.clearQueue') }}</Button>
      </div></div><div class="flex-1 overflow-y-auto p-5"><QueueListContent :active="playerStore.queueOpen" /></div></SheetContent></Sheet></template>
