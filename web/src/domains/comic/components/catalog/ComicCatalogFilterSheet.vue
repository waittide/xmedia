<script setup lang="ts">
import OptionalFields from '@/components/ui/OptionalFields.vue'
import { computed } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import {
  type SelectOption,
  SimpleSelect,
} from '@/components/ui'
import type { ComicBrowseView } from '@/domains/comic/composables/useComicLibraryCatalog'
import { useComicI18n } from '@/domains/comic/i18n'
import { resolveLibrarySeriesCount, useSidebarStore } from '@/domains/comic/store'

defineProps<{
  activeView: ComicBrowseView
  viewOptions: ReadonlyArray<{ value: ComicBrowseView; label: string }>
  libraryId: string
  statusFilter: string
  readStatusFilter: string
  sortBy: string
  sortOrder: string
}>()

const emit = defineEmits<{
  patchQuery: [patch: Record<string, string | null | undefined>]
  changeView: [view: ComicBrowseView]
}>()

const { t } = useComicI18n()
const { t: globalT } = useGlobalI18n()
const sidebarStore = useSidebarStore()

const statusOptions = computed<SelectOption[]>(() => [
  { value: '', label: t('series.all') },
  { value: 'ongoing', label: t('series.statusOngoing') },
  { value: 'completed', label: t('series.statusCompleted') },
  { value: 'hiatus', label: t('series.statusHiatus') },
])

const readOptions = computed<SelectOption[]>(() => [
  { value: '', label: t('series.all') },
  { value: 'unread', label: t('series.readUnread') },
  { value: 'in_progress', label: t('series.readInProgress') },
  { value: 'completed', label: t('series.readCompleted') },
])

const libraryOptions = computed<SelectOption[]>(() => [
  { value: '', label: t('series.all') },
  ...sidebarStore.libraries.map((lib) => ({
    value: lib.id,
    label: lib.name,
    badge: resolveLibrarySeriesCount(lib),
  })),
])

const sortOptions = computed<SelectOption[]>(() => [
  { value: 'updated_at', label: t('series.sortUpdated') },
  { value: 'created_at', label: t('series.sortCreated') },
  { value: 'title', label: t('series.sortTitle') },
  { value: 'chapter_count', label: t('series.sortChapters') },
])

const orderOptions = computed<SelectOption[]>(() => [
  { value: 'desc', label: t('series.sortDesc') },
  { value: 'asc', label: t('series.sortAsc') },
])
</script>

<template><div class="space-y-4">
    <div class="space-y-1.5">
      <span class="text-xs font-medium block text-muted-foreground">
        {{ globalT('domainUi.browseViewLabel') }}
      </span>
      <SimpleSelect
        :aria-label="globalT('domainUi.browseViewLabel')"
        :model-value="activeView" :options="viewOptions" class="h-10"
        @change="emit('changeView', $event as ComicBrowseView)"
      />
    </div><template v-if="activeView === 'items'">
      <OptionalFields
        :label="globalT('settings.advancedFilters')"
        :summary="[libraryId && libraryOptions.find(o => o.value === libraryId)?.label,
          statusFilter && statusOptions.find(o => o.value === statusFilter)?.label,
          readStatusFilter && readOptions.find(o => o.value === readStatusFilter)?.label].filter(Boolean).join(' · ')"
      >
        <div class="space-y-1.5">
          <span class="text-xs font-medium block text-muted-foreground">
            {{ t('series.filterLibrary') }}
          </span><SimpleSelect :model-value="libraryId" :options="libraryOptions" @update:model-value="emit('patchQuery', { library: String($event) || null, page: null })" />
        </div><div class="space-y-1.5">
          <span class="text-xs font-medium block text-muted-foreground">
            {{ t('series.filterStatus') }}
          </span><SimpleSelect :model-value="statusFilter" :options="statusOptions" @update:model-value="emit('patchQuery', { status: String($event) || null, page: null })" />
        </div><div class="space-y-1.5">
          <span class="text-xs font-medium block text-muted-foreground">
            {{ t('series.filterReadStatus') }}
          </span><SimpleSelect :model-value="readStatusFilter" :options="readOptions" @update:model-value="
              emit('patchQuery', { read_status: String($event) || null, page: null })
            " />
        </div>
      </OptionalFields>
      <div class="space-y-4">
      <div class="space-y-1.5">
        <span class="text-xs font-medium block text-muted-foreground">
          {{ t('library.sortLabel') }}
        </span><SimpleSelect :model-value="sortBy" :options="sortOptions" @update:model-value="
            emit('patchQuery', { sort: String($event) === 'updated_at' ? null : String($event) })
          " />
      </div><div class="space-y-1.5">
        <span class="text-xs font-medium block text-muted-foreground">
          {{ t('library.sortOrderLabel') }}
        </span><SimpleSelect :model-value="sortOrder" :options="orderOptions" @update:model-value="
            emit('patchQuery', { order: String($event) === 'desc' ? null : String($event) })
          " />
      </div>
    </div>
    </template>
  </div></template>
