<script setup lang="ts">
import type { Component } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import {
  Button,
  type SelectOption,
  SimpleSelect,
} from '@/components/ui'
import type { MusicViewMode } from '../composables/useMusicLibraryCatalog'
import { useMusicI18n as useI18n } from '../i18n'
import type { AlbumListType, ArtistRoleFilter } from '../types'

defineProps<{
  activeView: MusicViewMode
  viewChips: ReadonlyArray<{ value: MusicViewMode; label: string; icon?: Component }>
  selectedLibrary: string
  selectedGenre: string
  selectedTag: string
  tracksSortKey: string
  albumListType: AlbumListType
  artistRoleFilter: ArtistRoleFilter
  libraryOptions: SelectOption[]
  genreOptions: SelectOption[]
  tagOptions: SelectOption[]
  trackSortOptions: SelectOption[]
  albumTypeOptions: SelectOption[]
  artistRoleOptions: SelectOption[]
}>()

const emit = defineEmits<{
  'update:view': [value: MusicViewMode]
  'update:library': [value: string]
  'update:genre': [value: string]
  'update:tag': [value: string]
  'update:trackSort': [value: string]
  'update:albumSort': [value: string]
  'update:artistRole': [value: string]
}>()

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
</script>

<template><div class="space-y-4">
    <div class="space-y-1.5">
      <span class="text-xs font-medium block text-muted-foreground">
        {{ globalT('domainUi.browseViewLabel') }}
      </span><div class="flex flex-wrap gap-1.5">
        <Button size="xs" :variant="(activeView === chip.value) ? 'default' : 'outline'" v-for="chip in viewChips" :key="chip.value" @click="emit('update:view', chip.value)" class="h-7 rounded-md text-xs"><component :is="chip.icon" class="size-3.5 shrink-0" aria-hidden="true" /><span>{{ chip.label }}</span></Button>
      </div>
    </div><div v-if="activeView === 'items' || activeView === 'tracks'" class="space-y-1.5">
      <label class="text-xs font-medium text-muted-foreground">
        {{ t('catalog.allLibraries') }}
      </label><SimpleSelect :model-value="selectedLibrary" :options="libraryOptions" @update:model-value="emit('update:library', String($event))" />
    </div><div v-if="activeView === 'items' || activeView === 'tracks'" class="space-y-1.5">
      <label class="text-xs font-medium text-muted-foreground">
        {{ t('nav.genres') }}
      </label><SimpleSelect :model-value="selectedGenre" :options="genreOptions" searchable @update:model-value="emit('update:genre', String($event))" />
    </div><div v-if="activeView === 'tracks'" class="space-y-1.5">
      <label class="text-xs font-medium text-muted-foreground">
        {{ t('nav.tags') }}
      </label><SimpleSelect :model-value="selectedTag" :options="tagOptions" searchable @update:model-value="emit('update:tag', String($event))" />
    </div><div v-if="activeView === 'tracks'" class="space-y-1.5">
      <label class="text-xs font-medium text-muted-foreground">
        {{ globalT('common.sort') }}
      </label><SimpleSelect :model-value="tracksSortKey" :options="trackSortOptions" @update:model-value="emit('update:trackSort', String($event))" />
    </div><div v-else-if="activeView === 'items'" class="space-y-1.5">
      <label class="text-xs font-medium text-muted-foreground">
        {{ globalT('common.sort') }}
      </label><SimpleSelect :model-value="albumListType" :options="albumTypeOptions" @update:model-value="emit('update:albumSort', String($event))" />
    </div><div v-else-if="activeView === 'artists'" class="space-y-1.5">
      <label class="text-xs font-medium text-muted-foreground">
        {{ t('nav.artists') }}
      </label><SimpleSelect :model-value="artistRoleFilter" :options="artistRoleOptions" @update:model-value="emit('update:artistRole', String($event))" />
    </div>
  </div></template>
