<script setup lang="ts">
import { computed } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import {
  Button,
  type SelectOption,
  SimpleSelect,
} from '@/components/ui'
import type { VideoLibraryView } from '@/domains/video/composables/useVideoLibraryCatalog'
import { useVideoI18n } from '@/domains/video/i18n'
import { useVideoStore } from '@/domains/video/store'
import type { VideoKindFilter } from '@/domains/video/types'

defineProps<{
  selectedLibrary: string
  selectedGenre: string
  selectedTag: string
  kindFilter: VideoKindFilter
  sortKey: string
  sortOptions: SelectOption[]
  activeView: VideoLibraryView
  viewOptions: ReadonlyArray<{ value: VideoLibraryView; label: string }>
  showVideoSort: boolean
}>()

const emit = defineEmits<{
  patchQuery: [patch: Record<string, string | null | undefined>]
  sortChange: [val: string]
  changeView: [view: VideoLibraryView]
}>()

const { t } = useVideoI18n()
const { t: globalT } = useGlobalI18n()
const videoStore = useVideoStore()

const libraryOptions = computed<SelectOption[]>(() => [
  { value: '', label: t('catalog.allLibraries') },
  ...videoStore.libraries.map((l) => ({ value: l.id, label: l.name, badge: l.video_count })),
])

const genreOptions = computed<SelectOption[]>(() => [
  { value: '', label: t('catalog.allGenres') },
  ...videoStore.genres.map((g) => ({ value: g.name, label: g.name, badge: g.count })),
])

const tagOptions = computed<SelectOption[]>(() => [
  { value: '', label: t('catalog.allTags') },
  ...videoStore.tags.map((tg) => ({ value: tg.name, label: `#${tg.name}`, badge: tg.count })),
])

const kindOptions = computed<SelectOption[]>(() => [
  { value: 'all', label: t('catalog.kindAll') },
  { value: 'standalone', label: t('catalog.kindStandalone') },
  { value: 'episodes', label: t('catalog.kindEpisodes') },
])
</script>

<template><div class="space-y-4">
    <div class="space-y-1.5">
      <span class="text-xs font-medium block text-muted-foreground">
        {{ globalT('domainUi.browseViewLabel') }}
      </span><div class="flex flex-wrap gap-1.5">
        <Button size="xs" :variant="(activeView === opt.value) ? 'default' : 'outline'" v-for="opt in viewOptions" :key="opt.value" @click="emit('changeView', opt.value)" class="h-7 rounded-md text-xs"><span>{{ opt.label }}</span></Button>
      </div>
    </div><template v-if="activeView !== 'genres' && activeView !== 'tags'">
    <div class="space-y-1.5">
      <span class="text-xs font-medium block text-muted-foreground">
        {{ t('catalog.libraryLabel') }}
      </span><SimpleSelect size="sm" :model-value="selectedLibrary" :options="libraryOptions" @change="emit('patchQuery', { library: $event || null })" />
    </div><div class="space-y-1.5">
      <span class="text-xs font-medium block text-muted-foreground">
        {{ t('catalog.genreLabel') }}
      </span><SimpleSelect size="sm" :model-value="selectedGenre" :options="genreOptions" searchable @change="emit('patchQuery', { genre: $event || null })" />
    </div><div v-if="videoStore.tags.length > 0 || selectedTag" class="space-y-1.5">
      <span class="text-xs font-medium block text-muted-foreground">
        {{ t('catalog.tagLabel') }}
      </span><SimpleSelect size="sm" :model-value="selectedTag" :options="tagOptions" searchable @change="emit('patchQuery', { tag: $event || null })" />
    </div><div v-if="activeView === 'items'" class="space-y-1.5">
      <span class="text-xs font-medium block text-muted-foreground">
        {{ t('catalog.kindLabel') }}
      </span><SimpleSelect size="sm" :model-value="kindFilter" :options="kindOptions" @change="emit('patchQuery', { kind: $event === 'all' ? null : $event })" />
    </div><div v-if="showVideoSort" class="space-y-1.5">
      <span class="text-xs font-medium block text-muted-foreground">
        {{ t('catalog.sortLabel') }}
      </span><SimpleSelect size="sm" :model-value="sortKey" :options="sortOptions" @change="emit('sortChange', $event)" />
    </div>
    </template>
  </div></template>
