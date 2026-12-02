<script setup lang="ts">
import { nextTick, ref, watch } from 'vue'
import {
  LuArrowDown,
  LuArrowUp,
  LuDisc3,
  LuDownload,
  LuMoreVertical,
  LuTrash2,
  LuVolume2,
} from 'vue-icons-plus/lu'
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui'
import MediaCoverImage from '@/components/ui/MediaCoverImage.vue'
import { useSnackbarStore } from '@/stores/snackbar'
import { buildCoverUrl } from '../api'
import { downloadQueueItem } from '../download'
import { useMusicI18n as useI18n } from '../i18n'
import { resolveOnlineItemCoverUrl, usePlayerStore, type PlayerQueueItem } from '../player'

const props = withDefaults(
  defineProps<{
    active?: boolean
    compact?: boolean
  }>(),
  {
    active: false,
    compact: false,
  },
)

const { t } = useI18n()
const snackbarStore = useSnackbarStore()
const playerStore = usePlayerStore()
const rowRefs = ref<(HTMLDivElement | null)[]>([])
const downloadingKeys = ref<Record<string, boolean>>({})

function setRowRef(el: unknown, idx: number): void {
  rowRefs.value[idx] = el instanceof HTMLDivElement ? el : null
}

async function scrollActiveIntoView(): Promise<void> {
  if (!props.active) return
  const idx = playerStore.currentIndex
  if (idx < 0) return
  await nextTick()
  const el = rowRefs.value[idx]
  if (el && typeof el.scrollIntoView === 'function') {
    el.scrollIntoView({ block: 'nearest', behavior: 'smooth' })
  }
}

watch(
  () => [props.active, playerStore.currentIndex] as const,
  ([isActive]) => {
    if (isActive) {
      void scrollActiveIntoView()
    }
  },
  { immediate: true },
)

watch(
  () => playerStore.queue.length,
  () => {
    rowRefs.value = []
  },
)

function itemTitle(item: PlayerQueueItem): string {
  if (item.kind === 'local') return item.track.title
  if (item.kind === 'remote') return item.song.title
  return item.resolved?.track.title || item.track.title
}

function itemSubtitle(item: PlayerQueueItem): string {
  if (item.kind === 'local') {
    return [item.track.artist_name, item.track.album_title].filter(Boolean).join(' · ')
  }
  if (item.kind === 'remote') {
    return [item.song.artist, item.song.album].filter(Boolean).join(' · ')
  }
  const artist = item.resolved?.track.artist || item.track.artist
  const album = item.resolved?.track.album ?? item.track.album
  return [artist, album].filter(Boolean).join(' · ')
}

function itemCoverSrc(item: PlayerQueueItem): string | null {
  if (item.kind === 'online') return resolveOnlineItemCoverUrl(item)
  if (item.kind === 'remote') return item.song.cover_url ?? null
  return item.track.cover_key ? buildCoverUrl(item.track.id, 80) : null
}

function itemSourceLabel(item: PlayerQueueItem): string | null {
  if (item.kind === 'online' || item.kind === 'remote') {
    return item.source_name
  }
  return null
}

async function handleDownloadItem(item: PlayerQueueItem): Promise<void> {
  if (downloadingKeys.value[item.key]) return
  downloadingKeys.value = { ...downloadingKeys.value, [item.key]: true }
  const title = itemTitle(item)
  try {
    await downloadQueueItem(item)
    snackbarStore.show(t('online.downloadStartedToast', { title }))
  } catch (err) {
    snackbarStore.show({
      message: t('online.downloadFailedToast', {
        message: err instanceof Error ? err.message : String(err),
      }),
      tone: 'error',
    })
  } finally {
    const next = { ...downloadingKeys.value }
    delete next[item.key]
    downloadingKeys.value = next
  }
}
</script>

<template><div
    v-if="playerStore.queue.length === 0"
    class="text-xs flex h-44 items-center justify-center text-muted-foreground"
  >
    {{ t('player.noTrack') }}
  </div><div v-else class="flex flex-col gap-1">
    <div
      v-for="(item, idx) in playerStore.queue"
      :key="`${item.key}-${idx}`"
      :ref="(el) => setRowRef(el, idx)"
      class="group flex items-center gap-2 rounded-md transition-colors duration-150"
      :class="[ compact ? 'px-2.5 py-1.5' : 'px-3 py-2', idx === playerStore.currentIndex ? 'bg-secondary text-secondary-foreground' : 'text-foreground hover:bg-muted', ]"
    >
      <button
        type="button"
        class="flex min-w-0 flex-1 cursor-pointer items-center gap-3 overflow-hidden text-left focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-secondary"
        @click="playerStore.playAtIndex(idx)"
      >
        <MediaCoverImage
          :src="itemCoverSrc(item)"
          :alt="itemTitle(item)"
          aspect-class="h-10 w-10 shrink-0"
          rounded="rounded-md"
          :fallback-icon="LuDisc3"
        /><span class="min-w-0 flex-1 overflow-hidden">
          <span class="flex min-w-0 items-center gap-1.5">
            <LuVolume2
              v-if="idx === playerStore.currentIndex"
              class="h-3.5 w-3.5 shrink-0 text-secondary-foreground"
              aria-hidden="true"
            /><span
              class="text-sm font-medium min-w-0 flex-1 truncate font-medium"
              :title="itemTitle(item)"
            >
              {{ itemTitle(item) }}
            </span>
          </span><span class="mt-0.5 flex min-w-0 items-center gap-1.5">
            <span
              class="text-xs min-w-0 flex-1 truncate"
              :class="idx === playerStore.currentIndex ? 'text-secondary-foreground/80' : 'text-muted-foreground'"
              :title="itemSubtitle(item) || undefined"
            >
              {{ itemSubtitle(item) }}
            </span><span
              v-if="itemSourceLabel(item)"
              class="text-[11px] font-medium max-w-24 shrink-0 truncate rounded-full px-1.5 py-0.5"
              :class="idx === playerStore.currentIndex ? 'bg-on-secondary-container/12 text-secondary-foreground' : 'bg-muted text-muted-foreground'"
              :title="itemSourceLabel(item) || undefined"
            >
              {{ itemSourceLabel(item) }}
            </span>
          </span>
        </span>
      </button><div class="flex shrink-0 items-center gap-0.5">
        <div class="sm:hidden">
          <DropdownMenu><DropdownMenuTrigger as-child><Button variant="ghost" size="icon-sm" :aria-label="t('common.moreActions')"><component :is="LuMoreVertical" class="size-4" aria-hidden="true" /></Button></DropdownMenuTrigger><DropdownMenuContent align="end" side="bottom"><DropdownMenuItem v-if="playerStore.queue.length > 1" :disabled="idx === 0" @select="playerStore.moveQueueItem(idx, idx - 1)"><component :is="LuArrowUp" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('player.moveUp') }}</span></DropdownMenuItem><DropdownMenuItem v-if="playerStore.queue.length > 1" :disabled="idx === playerStore.queue.length - 1" @select="playerStore.moveQueueItem(idx, idx + 1)"><component :is="LuArrowDown" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('player.moveDown') }}</span></DropdownMenuItem><DropdownMenuItem :disabled="Boolean(downloadingKeys[item.key])" @select="handleDownloadItem(item)"><component :is="LuDownload" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('common.download') }}</span></DropdownMenuItem><DropdownMenuItem variant="destructive" @select="playerStore.removeQueueAt(idx)"><component :is="LuTrash2" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('common.delete') }}</span></DropdownMenuItem></DropdownMenuContent></DropdownMenu>
        </div><div class="hidden items-center gap-0.5 sm:flex">
          <div
            v-if="playerStore.queue.length > 1"
            class="hidden items-center gap-0.5 group-focus-within:flex group-hover:flex"
          >
            <Button variant="ghost" size="icon-sm" :title="t('player.moveUp')" :disabled="idx === 0" :aria-label="t('player.moveUp')" @click="playerStore.moveQueueItem(idx, idx - 1)"><component :is="LuArrowUp" class="size-4" aria-hidden="true" /></Button><Button variant="ghost" size="icon-sm" :title="t('player.moveDown')" :disabled="idx === playerStore.queue.length - 1" :aria-label="t('player.moveDown')" @click="playerStore.moveQueueItem(idx, idx + 1)"><component :is="LuArrowDown" class="size-4" aria-hidden="true" /></Button>
          </div><Button variant="ghost" size="icon-sm" :title="t('common.download')" :loading="Boolean(downloadingKeys[item.key])" :aria-label="t('common.download')" @click="handleDownloadItem(item)"><component :is="LuDownload" v-if="!(Boolean(downloadingKeys[item.key]))" class="size-4" aria-hidden="true" /></Button><Button variant="ghost" size="icon-sm" :title="t('common.delete')" :aria-label="t('common.delete')" @click="playerStore.removeQueueAt(idx)"><component :is="LuTrash2" class="size-4" aria-hidden="true" /></Button>
        </div>
      </div>
    </div>
  </div></template>
