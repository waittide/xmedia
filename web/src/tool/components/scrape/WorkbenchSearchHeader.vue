<script setup lang="ts">
import {
  Button,
  FormField,
  SegmentedControl,
} from '@/components/ui'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { LuCheck, LuKey, LuSearch, LuSparkles } from 'vue-icons-plus/lu'
import type { MediaFileDetail, ProviderStatusDto, ScrapeTargetKind } from '../../types'
import type { ApplyFillMode } from '../inspector/useMetadataForm'

defineProps<{
  detail: MediaFileDetail | null
  candidatesCount: number
  fillMode: ApplyFillMode
  targetKind: ScrapeTargetKind
  targetTabs: Array<{ value: ScrapeTargetKind; label: string }>
  keyword: string
  artistOrAuthor: string
  albumOrSeries: string
  isbn: string
  yearInput: string
  seasonInput: string
  episodeInput: string
  canSearch: boolean
  searching: boolean
  providers: ProviderStatusDto[]
  enabledProviderIds: string[]
  recentFlash: string | null
  searchError: string | null
}>()

const emit = defineEmits<{
  'update:fillMode': [value: ApplyFillMode]
  'update:targetKind': [value: ScrapeTargetKind]
  'update:keyword': [value: string]
  'update:artistOrAuthor': [value: string]
  'update:albumOrSeries': [value: string]
  'update:isbn': [value: string]
  'update:yearInput': [value: string]
  'update:seasonInput': [value: string]
  'update:episodeInput': [value: string]
  search: []
  'toggle-provider': [provider: ProviderStatusDto]
}>()

const { t } = useI18n()

const fillModeOptions = computed(() => [
  { value: 'overwrite' as const, label: t('tool.workbench.search.modeOverwrite') },
  { value: 'fill_missing' as const, label: t('tool.workbench.search.modeFillMissing') },
])
</script>

<template><div class="shrink-0 space-y-2.5 bg-card p-3">
    <div class="flex items-center justify-between gap-2">
      <div class="text-sm font-medium flex items-center gap-1.5 text-foreground">
        <LuSparkles class="h-4 w-4 text-primary" aria-hidden="true" /><span>{{ t('tool.workbench.search.heading') }}</span><span
          v-if="candidatesCount > 0"
          class="text-[11px] font-medium rounded-full bg-muted px-1.5 py-0.5 text-muted-foreground"
        >
          {{ candidatesCount }}
        </span>
      </div><SegmentedControl size="sm" :model-value="fillMode" :options="fillModeOptions" @update:model-value="emit('update:fillMode', $event)" />
    </div><SegmentedControl size="sm" v-if="detail && targetTabs.length > 1" :model-value="targetKind" :options="targetTabs" @update:model-value="emit('update:targetKind', $event)" /><!-- Search Inputs --><div class="flex items-center gap-1.5">
      <div class="min-w-0 flex-1">
        <FormField size="sm" :model-value="keyword" :disabled="!detail" :placeholder="t('tool.workbench.search.keywordPlaceholder')" :aria-label="t('tool.workbench.search.keywordPlaceholder')" @update:model-value="emit('update:keyword', $event)" @enter="emit('search')" />
      </div><Button :loading="searching" :disabled="!canSearch" @click="emit('search')"><component :is="LuSearch" v-if="!(searching)" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.common.search') }}</Button>
    </div><!-- Domain-Specific Secondary Query Inputs --><div v-if="detail?.entry.media_kind === 'book'" class="grid grid-cols-2 gap-1.5">
      <FormField size="sm" :model-value="artistOrAuthor" :placeholder="t('tool.workbench.search.authorOptional')" :aria-label="t('tool.workbench.search.authorOptional')" @update:model-value="emit('update:artistOrAuthor', $event)" @enter="emit('search')" /><FormField size="sm" :model-value="isbn" :placeholder="t('tool.workbench.search.isbnOptional')" :aria-label="t('tool.workbench.search.isbnOptional')" @update:model-value="emit('update:isbn', $event)" @enter="emit('search')" />
    </div><div v-else-if="detail?.entry.media_kind === 'music'" class="grid grid-cols-5 gap-1.5">
      <div class="col-span-2">
        <FormField size="sm" :model-value="artistOrAuthor" :placeholder="t('tool.workbench.search.artistOptional')" :aria-label="t('tool.workbench.search.artistOptional')" @update:model-value="emit('update:artistOrAuthor', $event)" @enter="emit('search')" />
      </div><div class="col-span-2">
        <FormField size="sm" :model-value="albumOrSeries" :placeholder="t('tool.workbench.search.albumOptional')" :aria-label="t('tool.workbench.search.albumOptional')" @update:model-value="emit('update:albumOrSeries', $event)" @enter="emit('search')" />
      </div><FormField size="sm" :model-value="yearInput" :placeholder="t('tool.workbench.search.yearOptional')" :aria-label="t('tool.workbench.search.yearOptional')" @update:model-value="emit('update:yearInput', $event)" @enter="emit('search')" />
    </div><div
      v-else-if="detail?.entry.media_kind === 'video' && targetKind === 'tv_show'"
      class="grid grid-cols-3 gap-1.5"
    >
      <FormField size="sm" :model-value="seasonInput" :placeholder="t('tool.workbench.search.seasonShort')" :aria-label="t('tool.workbench.search.seasonShort')" @update:model-value="emit('update:seasonInput', $event)" @enter="emit('search')" /><FormField size="sm" :model-value="episodeInput" :placeholder="t('tool.workbench.search.episodeShort')" :aria-label="t('tool.workbench.search.episodeShort')" @update:model-value="emit('update:episodeInput', $event)" @enter="emit('search')" /><FormField size="sm" :model-value="yearInput" :placeholder="t('tool.workbench.search.yearOptional')" :aria-label="t('tool.workbench.search.yearOptional')" @update:model-value="emit('update:yearInput', $event)" @enter="emit('search')" />
    </div><div v-else-if="detail?.entry.media_kind === 'video'" class="grid grid-cols-2 gap-1.5">
      <FormField size="sm" :model-value="yearInput" :placeholder="t('tool.workbench.search.releaseYearOptional')" :aria-label="t('tool.workbench.search.releaseYearOptional')" @update:model-value="emit('update:yearInput', $event)" @enter="emit('search')" />
    </div><div v-else class="grid grid-cols-3 gap-1.5">
      <div class="col-span-2">
        <FormField size="sm" :model-value="artistOrAuthor" :disabled="!detail" :placeholder="t('tool.workbench.search.creatorOptional')" :aria-label="t('tool.workbench.search.creatorOptional')" @update:model-value="emit('update:artistOrAuthor', $event)" @enter="emit('search')" />
      </div><FormField size="sm" :model-value="yearInput" :disabled="!detail" :placeholder="t('tool.workbench.search.yearOptional')" :aria-label="t('tool.workbench.search.yearOptional')" @update:model-value="emit('update:yearInput', $event)" @enter="emit('search')" />
    </div><!-- Provider Toggle Chips --><div v-if="providers.length > 0" class="flex flex-wrap gap-1">
      <Button size="xs" :variant="(p.configured && enabledProviderIds.includes(p.id)) ? 'default' : 'outline'" v-for="p in providers" :key="p.id" :title="p.description" @click="emit('toggle-provider', p)" class="h-7 rounded-md text-xs"><template #icon>
          <LuKey
            v-if="!p.configured && p.requires_api_key"
            class="h-3.5 w-3.5 shrink-0 text-warning"
            aria-hidden="true"
          />
        </template><span
          v-if="p.configured && enabledProviderIds.includes(p.id)"
          class="mr-1 font-mono opacity-80"
        >
          #{{ enabledProviderIds.indexOf(p.id) + 1 }}
        </span><span>{{ p.name }}</span></Button>
    </div><!-- Flash Feedback --><div
      v-if="recentFlash"
      class="text-xs flex items-center gap-1.5 rounded-md bg-success/15 px-2.5 py-1 text-success"
    >
      <LuCheck class="h-3.5 w-3.5 shrink-0" aria-hidden="true" /><span class="truncate">{{ recentFlash }}</span>
    </div><div
      v-if="searchError"
      role="alert"
      class="text-xs rounded-md bg-destructive/15 px-2.5 py-1.5 text-destructive"
    >
      {{ searchError }}
    </div>
  </div></template>
