<script setup lang="ts">
import { computed, ref } from 'vue'
import { RouterLink } from 'vue-router'
import { LuDisc3, LuPlay } from 'vue-icons-plus/lu'
import type { MediaItemCardLayout } from '@/components/domain'
import {
  Button,
  MediaCoverImage,
} from '@/components/ui'
import { useSnackbarStore } from '@/stores/snackbar'
import { api, buildCoverUrl } from '../api'
import { useMusicI18n as useI18n } from '../i18n'
import { usePlayerStore } from '../player'
import type { AlbumDto } from '../types'

const props = withDefaults(
  defineProps<{
    album: AlbumDto
    layout?: MediaItemCardLayout
  }>(),
  {
    layout: 'vertical',
  },
)

const { t } = useI18n()
const playerStore = usePlayerStore()
const snackbarStore = useSnackbarStore()

const playingLoading = ref(false)

const coverSrc = computed(() =>
  props.album.cover_key ? buildCoverUrl(props.album.id, 320) : null,
)
const albumTo = computed(() => `/music/item/${encodeURIComponent(props.album.id)}`)
const artistTo = computed(() => ({
  path: '/music/library',
  query: { artist: props.album.album_artist_id },
}))

async function quickPlayAlbum(ev: MouseEvent): Promise<void> {
  ev.preventDefault()
  ev.stopPropagation()
  if (playingLoading.value) return
  playingLoading.value = true
  try {
    const detail = await api.getAlbum(props.album.id)
    if (detail.tracks.length > 0) {
      playerStore.playQueue(detail.tracks, 0)
    }
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    playingLoading.value = false
  }
}
</script>

<template><article
    v-if="layout === 'horizontal'"
    class="group relative flex items-center gap-3 rounded-md bg-card p-2.5 text-foreground transition-colors duration-150 hover:bg-muted"
  >
    <div class="album-shadow relative h-14 w-14 shrink-0 overflow-hidden rounded-md bg-muted">
      <MediaCoverImage
        :src="coverSrc"
        :alt="album.title"
        aspect-class="aspect-square h-full w-full"
        rounded="rounded-md"
        bg-class="bg-muted"
        :fallback-icon="LuDisc3"
        fallback-icon-class="h-6 w-6 text-muted-foreground/50"
      />
    </div><div class="min-w-0 flex-1">
      <RouterLink
        :to="albumTo"
        class="block outline-none after:absolute after:inset-0 after:rounded-md focus-visible:after:outline-3 focus-visible:after:outline-offset-2 focus-visible:after:outline-secondary"
      >
        <h3
          class="text-sm font-medium truncate text-foreground transition-colors duration-150 group-hover:text-primary"
          :title="album.title"
        >
          {{ album.title }}
        </h3>
      </RouterLink><div class="text-xs mt-0.5 flex items-center gap-1.5 text-muted-foreground">
        <RouterLink
          :to="artistTo"
          class="relative z-10 min-w-0 truncate hover:text-primary hover:underline"
        >
          {{ album.album_artist_name }}
        </RouterLink><span v-if="album.year" class="shrink-0 tabular-nums">· {{ album.year }}</span>
      </div>
    </div><div class="relative z-10 shrink-0">
      <Button variant="secondary" size="icon-sm" :loading="playingLoading" :disabled="playingLoading" :title="t('common.playAll')" :aria-label="t('common.playAll')" @click="quickPlayAlbum"><LuPlay class="ml-0.5 h-4 w-4 fill-current" aria-hidden="true" /></Button>
    </div>
  </article><article v-else class="group relative flex flex-col text-foreground">
    <div class="album-shadow relative overflow-hidden rounded-md bg-muted">
      <MediaCoverImage
        :src="coverSrc"
        :alt="album.title"
        aspect-class="aspect-square"
        rounded="rounded-md"
        bg-class="bg-muted"
        :fallback-icon="LuDisc3"
        fallback-icon-class="h-10 w-10 text-muted-foreground/50"
      /><div
        class="absolute right-2 bottom-2 z-20 hidden transition-opacity duration-150 sm:block [@media(hover:hover)]:pointer-events-none [@media(hover:hover)]:opacity-0 sm:group-focus-within:pointer-events-auto sm:group-focus-within:opacity-100 sm:group-hover:pointer-events-auto sm:group-hover:opacity-100"
      >
        <Button variant="default" size="icon-sm" :loading="playingLoading" :disabled="playingLoading" :title="t('common.playAll')" :aria-label="t('common.playAll')" @click="quickPlayAlbum" class="shadow-xs"><LuPlay class="ml-0.5 h-4 w-4 fill-current" aria-hidden="true" /></Button>
      </div>
    </div><div class="mt-1.5 min-w-0">
      <RouterLink
        :to="albumTo"
        class="block outline-none after:absolute after:inset-0 after:rounded-md focus-visible:after:outline-3 focus-visible:after:outline-offset-2 focus-visible:after:outline-secondary"
      >
        <h3 class="text-sm truncate font-medium leading-snug text-foreground transition-colors duration-150 group-hover:text-primary" :title="album.title">
          {{ album.title }}
        </h3>
      </RouterLink><div class="text-xs font-medium mt-0.5 flex items-center gap-1.5 text-muted-foreground">
        <RouterLink
          :to="artistTo"
          class="relative z-10 min-w-0 truncate hover:text-primary hover:underline"
        >
          {{ album.album_artist_name }}
        </RouterLink><span v-if="album.year" class="shrink-0 tabular-nums">· {{ album.year }}</span>
      </div>
    </div>
  </article></template>
