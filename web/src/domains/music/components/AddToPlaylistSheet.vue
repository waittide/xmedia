<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { LuCheck, LuListMusic, LuLoader2, LuPlus } from 'vue-icons-plus/lu'
import {
  Button,
  Input,
  MediaCoverImage,
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
} from '@/components/ui'
import { useAuthStore } from '@/stores/auth'
import { useSnackbarStore } from '@/stores/snackbar'
import { api, buildCoverUrl } from '../api'
import { useMusicI18n as useI18n } from '../i18n'
import { useMusicStore } from '../store'
import type { PlaylistSummaryDto } from '../types'

const props = defineProps<{
  open: boolean
  trackIds: string[]
  trackTitle?: string
}>()

const emit = defineEmits<{
  'update:open': [value: boolean]
  added: [playlistId: string]
}>()

const { t } = useI18n()
const authStore = useAuthStore()
const musicStore = useMusicStore()
const snackbarStore = useSnackbarStore()

const loading = ref(false)
const creating = ref(false)
const newName = ref('')
const busyPlaylistId = ref<string | null>(null)
const addedIds = ref<Set<string>>(new Set())

const editablePlaylists = computed<PlaylistSummaryDto[]>(() => {
  const uid = authStore.user?.id
  const isAdmin = authStore.isAdmin
  return musicStore.playlists.filter((pl) => isAdmin || (uid && pl.owner_id === uid))
})

watch(
  () => props.open,
  async (isOpen) => {
    if (!isOpen) return
    addedIds.value = new Set()
    newName.value = ''
    loading.value = true
    try {
      const list = await api.listPlaylists()
      musicStore.playlists = list
    } catch {
      // Keep cached playlists if refresh fails
    } finally {
      loading.value = false
    }
  },
)

async function handleSelectPlaylist(pl: PlaylistSummaryDto): Promise<void> {
  if (props.trackIds.length === 0 || busyPlaylistId.value) return
  busyPlaylistId.value = pl.id
  try {
    await api.updatePlaylist(pl.id, { add_track_ids: props.trackIds })
    const next = new Set(addedIds.value)
    next.add(pl.id)
    addedIds.value = next
    musicStore.bumpCatalogVersion()
    void musicStore.refreshSidebar()
    snackbarStore.show(t('common.addedToPlaylist'))
    emit('added', pl.id)
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    busyPlaylistId.value = null
  }
}

async function handleCreateAndAdd(): Promise<void> {
  const trimmed = newName.value.trim()
  if (!trimmed || creating.value) return
  creating.value = true
  try {
    const detail = await api.createPlaylist({
      name: trimmed,
      track_ids: props.trackIds,
    })
    newName.value = ''
    musicStore.bumpCatalogVersion()
    await musicStore.refreshSidebar()
    snackbarStore.show(t('playlist.createdToast', { name: detail.playlist.name }))
    emit('added', detail.playlist.id)
    emit('update:open', false)
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    creating.value = false
  }
}
</script>

<template>
  <Sheet :open="open" @update:open="emit('update:open', $event)">
    <SheetContent side="responsive" class="p-0 sm:max-w-md">
      <SheetHeader class="border-b border-border/50 px-5 py-4 pr-11">
        <SheetTitle class="truncate">{{ t('playlist.addToPlaylistTitle') }}</SheetTitle>
        <SheetDescription v-if="trackTitle" class="truncate">
          {{ trackTitle }}
        </SheetDescription>
      </SheetHeader>

      <div class="flex flex-1 flex-col overflow-hidden">
        <!-- Quick Create & Add Form -->
        <form
          class="flex shrink-0 items-center gap-2 border-b border-border/40 bg-muted/25 px-5 py-3.5"
          @submit.prevent="handleCreateAndAdd"
        >
          <Input
            v-model="newName"
            :placeholder="t('playlist.createAndAddPlaceholder')"
            class="h-9 flex-1 text-sm"
            :disabled="creating"
          />
          <Button
            type="submit"
            size="sm"
            class="h-9 shrink-0"
            :disabled="!newName.trim() || creating"
            :loading="creating"
          >
            <LuPlus v-if="!creating" class="size-4 shrink-0" aria-hidden="true" />
            <span>{{ t('playlist.createAndAddBtn') }}</span>
          </Button>
        </form>

        <!-- Playlist List -->
        <div class="flex-1 overflow-y-auto px-3 py-3">
          <div v-if="loading && editablePlaylists.length === 0" class="flex justify-center py-8">
            <LuLoader2 class="size-5 animate-spin text-muted-foreground" aria-hidden="true" />
          </div>

          <div
            v-else-if="editablePlaylists.length === 0"
            class="px-4 py-10 text-center text-sm text-muted-foreground"
          >
            {{ t('playlist.emptyPlaylists') }}
          </div>

          <div v-else class="space-y-1">
            <button
              v-for="pl in editablePlaylists"
              :key="pl.id"
              type="button"
              :disabled="busyPlaylistId === pl.id"
              class="group flex w-full cursor-pointer items-center gap-3 rounded-xl px-2.5 py-2 text-left transition-colors hover:bg-muted disabled:opacity-60"
              @click="handleSelectPlaylist(pl)"
            >
              <div class="size-11 shrink-0 overflow-hidden rounded-lg bg-muted">
                <MediaCoverImage
                  :src="pl.cover_key ? buildCoverUrl(pl.id, 96) : null"
                  :alt="pl.name"
                  aspect-class="aspect-square h-full w-full"
                  rounded="rounded-lg"
                  :fallback-icon="LuListMusic"
                  fallback-icon-class="size-4 text-muted-foreground/60"
                />
              </div>

              <div class="min-w-0 flex-1">
                <p class="truncate text-sm font-medium text-foreground group-hover:text-primary">
                  {{ pl.name }}
                </p>
                <p class="truncate text-xs text-muted-foreground">
                  {{ t('common.tracksCount', { count: pl.track_count }) }}
                </p>
              </div>

              <div class="shrink-0 pr-1">
                <LuLoader2
                  v-if="busyPlaylistId === pl.id"
                  class="size-4 animate-spin text-primary"
                  aria-hidden="true"
                />
                <LuCheck
                  v-else-if="addedIds.has(pl.id)"
                  class="size-4 text-emerald-500"
                  aria-hidden="true"
                />
                <LuPlus
                  v-else
                  class="size-4 text-muted-foreground opacity-60 transition-opacity group-hover:opacity-100"
                  aria-hidden="true"
                />
              </div>
            </button>
          </div>
        </div>
      </div>
    </SheetContent>
  </Sheet>
</template>
