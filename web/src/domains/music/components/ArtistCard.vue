<script setup lang="ts">
import { computed } from 'vue'
import { RouterLink } from 'vue-router'
import { LuMic } from 'vue-icons-plus/lu'
import type { MediaItemCardLayout } from '@/components/domain'
import {
  MediaCoverImage,
} from '@/components/ui'
import { buildCoverUrl } from '../api'
import { useMusicI18n as useI18n } from '../i18n'
import type { ArtistDto } from '../types'

const props = withDefaults(
  defineProps<{
    artist: ArtistDto
    layout?: MediaItemCardLayout
  }>(),
  {
    layout: 'vertical',
  },
)

const { t } = useI18n()

const coverSrc = computed(() =>
  props.artist.cover_key ? buildCoverUrl(props.artist.id, 280) : null,
)
const artistTo = computed(() => ({
  path: '/music/library',
  query: { artist: props.artist.id },
}))
</script>

<template><article
    v-if="layout === 'horizontal'"
    class="group relative flex items-center gap-3 rounded-md bg-card p-2.5 text-left transition-colors duration-150 hover:bg-muted"
  >
    <div class="h-12 w-12 shrink-0">
      <MediaCoverImage
        :src="coverSrc"
        :alt="artist.name"
        aspect-class="aspect-square h-full w-full"
        rounded="rounded-full"
        bg-class="bg-muted"
        :fallback-icon="LuMic"
        fallback-icon-class="h-5 w-5 text-muted-foreground/50"
        class="album-shadow"
      />
    </div><div class="min-w-0 flex-1">
      <RouterLink
        :to="artistTo"
        class="block min-w-0 outline-none after:absolute after:inset-0 after:rounded-md focus-visible:after:outline-3 focus-visible:after:outline-offset-2 focus-visible:after:outline-secondary"
      >
        <h3 class="text-sm font-medium truncate text-foreground" :title="artist.name">
          {{ artist.name }}
        </h3><p class="text-xs mt-0.5 truncate tabular-nums text-muted-foreground">
          {{ t('common.albumsCount', { count: artist.album_count }) }} ·
          {{ t('common.tracksCount', { count: artist.track_count }) }}
        </p>
      </RouterLink>
    </div>
  </article><article
    v-else
    class="group relative flex flex-col items-center rounded-lg p-3 text-center transition-colors duration-150 hover:bg-card"
  >
    <div class="mb-3 w-3/4 max-w-40">
      <MediaCoverImage
        :src="coverSrc"
        :alt="artist.name"
        aspect-class="aspect-square"
        rounded="rounded-full"
        bg-class="bg-muted"
        :fallback-icon="LuMic"
        fallback-icon-class="h-10 w-10 text-muted-foreground/50"
        class="album-shadow"
      />
    </div><div class="w-full min-w-0">
      <RouterLink
        :to="artistTo"
        class="block min-w-0 outline-none after:absolute after:inset-0 after:rounded-lg focus-visible:after:outline-3 focus-visible:after:outline-offset-2 focus-visible:after:outline-secondary"
      >
        <h3 class="text-sm font-medium truncate text-foreground" :title="artist.name">
          {{ artist.name }}
        </h3><p class="text-xs mt-0.5 truncate tabular-nums text-muted-foreground">
          {{ t('common.albumsCount', { count: artist.album_count }) }} ·
          {{ t('common.tracksCount', { count: artist.track_count }) }}
        </p>
      </RouterLink>
    </div>
  </article></template>
