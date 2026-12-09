<script setup lang="ts">
import { useI18n as useGlobalI18n } from 'vue-i18n'
import { computed, ref, watch } from 'vue'
import {
  LuArrowUpDown,
  LuBookOpen,
  LuCheck,
  LuCheckCheck,
  LuChevronDown,
  LuChevronRight,
  LuDownload,
  LuPencil,
  LuTrash2,
  LuUploadCloud,
} from 'vue-icons-plus/lu'
import {
  Button,
  Card,
  Checkbox,
  DropdownMenuItem,
  FormField,
  MdEmptyState,
} from '@/components/ui'
import { usePushMediaToSync } from '@/composables/usePushMediaToSync'
import ComicChapterRow from '@/domains/comic/components/ComicChapterRow.vue'
import { useComicI18n as useI18n } from '@/domains/comic/i18n'
import type { ChapterItemDto, SeriesDetailDto } from '@/domains/comic/types'

const props = defineProps<{
  detail: SeriesDetailDto
  isAdmin: boolean
  cachingChapterIds: Set<string>
}>()

const emit = defineEmits<{
  'open-chapter': [chapter: ChapterItemDto]
  'cache-chapter': [chapter: ChapterItemDto]
  'toggle-chapter-read': [chapter: ChapterItemDto]
  'mark-prev-read': [chapter: ChapterItemDto]
  'mark-volume-read': [volumeNumber: number]
  'edit-chapter': [chapter: ChapterItemDto]
  'delete-chapter': [chapter: ChapterItemDto]
}>()

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
const {
  showPushAction,
  canPushMedia,
  pushMenuLabel,
  isPushing: isPushingSync,
  pushMedia: pushMediaToSync,
} = usePushMediaToSync()

const orderAsc = ref(true)
const groupByVolume = ref(true)
const chapterQuery = ref('')
const collapsedVolumes = ref<Record<string, boolean>>({})

watch(
  () => props.detail.series.id,
  () => {
    collapsedVolumes.value = {}
    chapterQuery.value = ''
  },
)

function chapterKindBadge(ch: ChapterItemDto): string {
  if (ch.kind === 'volume') return t('series.kindVolume', { num: ch.number_label })
  if (ch.kind === 'special') return t('series.kindSpecial', { num: ch.number_label })
  return t('series.kindChapter', { num: ch.number_label })
}

function chapterMetaText(ch: ChapterItemDto): string {
  if (ch.online_tracking) {
    if (ch.online_tracking.cached) {
      return `${t('series.pagesCount', { count: ch.page_count })} · ${t('online.trackedCached')}`
    }
    return t('online.trackedUncached')
  }
  return t('series.pagesCount', { count: ch.page_count })
}

function chapterProgressPercent(ch: ChapterItemDto): number | null {
  if (ch.is_completed) return 100
  if (ch.current_page <= 0 || ch.page_count <= 0) return null
  return Math.min(100, Math.round((ch.current_page / ch.page_count) * 100))
}

const filteredSortedChapters = computed<ChapterItemDto[]>(() => {
  const q = chapterQuery.value.trim().toLowerCase()
  const base = orderAsc.value ? [...props.detail.chapters] : [...props.detail.chapters].reverse()
  if (!q) return base
  return base.filter(
    (ch) =>
      ch.title.toLowerCase().includes(q) ||
      ch.number_label.toLowerCase().includes(q) ||
      chapterKindBadge(ch).toLowerCase().includes(q),
  )
})

const hasAnyVolumes = computed(() =>
  props.detail.chapters.some((c) => c.volume_number !== null),
)

interface VolumeGroup {
  key: string
  volumeNumber: number | null
  title: string
  chapters: ChapterItemDto[]
}

const volumeGroups = computed<VolumeGroup[]>(() => {
  const groups = new Map<string, VolumeGroup>()
  for (const ch of filteredSortedChapters.value) {
    const key = ch.volume_number !== null ? String(ch.volume_number) : 'unassigned'
    let group = groups.get(key)
    if (!group) {
      group = {
        key,
        volumeNumber: ch.volume_number,
        title:
          ch.volume_number !== null
            ? t('series.volumeGroupTitle', { vol: ch.volume_number })
            : t('series.unassignedVolume'),
        chapters: [],
      }
      groups.set(key, group)
    }
    group.chapters.push(ch)
  }
  return Array.from(groups.values())
})

const displayChapterGroups = computed<Array<VolumeGroup & { showHeader: boolean }>>(() => {
  if (hasAnyVolumes.value && groupByVolume.value) {
    return volumeGroups.value.map((g) => ({ ...g, showHeader: true }))
  }
  return [
    {
      key: '__flat__',
      volumeNumber: null,
      title: '',
      chapters: filteredSortedChapters.value,
      showHeader: false,
    },
  ]
})

function toggleVolumeCollapse(key: string): void {
  collapsedVolumes.value[key] = !collapsedVolumes.value[key]
}
</script>

<template><section class="space-y-4">
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div class="flex items-center gap-2.5">
        <h2 class="text-lg font-semibold text-foreground">
          {{ t('series.chaptersHeader') }}
        </h2><span
          class="text-xs font-medium rounded-full bg-muted px-2.5 py-0.5 tabular-nums text-muted-foreground"
        >
          {{ detail.completed_chapters }} / {{ detail.series.chapter_count }}
        </span>
      </div><div class="flex flex-wrap items-center gap-2.5">
        <div v-if="detail.chapters.length > 10" class="w-48">
          <FormField size="sm" v-model="chapterQuery" type="search" clearable :placeholder="t('series.filterChaptersPlaceholder')" />
        </div><label class="inline-flex cursor-pointer items-start gap-2.5 text-sm"><Checkbox v-if="hasAnyVolumes" v-model="groupByVolume" /><span class="min-w-0 leading-snug"><span class="block font-medium text-foreground">{{ t('series.groupByVolume') }}</span></span></label><Button variant="outline" @click="orderAsc = !orderAsc"><component :is="LuArrowUpDown" class="size-4 shrink-0" aria-hidden="true" />{{ orderAsc ? t('series.orderAsc') : t('series.orderDesc') }}</Button>
      </div>
    </div><MdEmptyState
      v-if="filteredSortedChapters.length === 0"
      compact
      :icon="LuBookOpen"
      :title="t('series.noMatchingChapters')"
    /><div v-else class="space-y-3">
      <Card v-for="group in displayChapterGroups" :key="group.key" class="p-0 overflow-hidden"><div
          v-if="group.showHeader"
          class="flex items-center justify-between gap-2 bg-muted/60 px-4 py-2"
        >
          <button
            type="button"
            :aria-expanded="!collapsedVolumes[group.key]"
            class="text-sm font-medium flex min-w-0 flex-1 cursor-pointer items-center gap-2 rounded-md px-1.5 py-1.5 text-left text-foreground"
            @click="toggleVolumeCollapse(group.key)"
          >
            <LuChevronRight
              v-if="collapsedVolumes[group.key]"
              class="h-4 w-4 shrink-0"
              aria-hidden="true"
            /><LuChevronDown v-else class="h-4 w-4 shrink-0" aria-hidden="true" /><span class="truncate">{{ group.title }}</span><span class="text-xs shrink-0 tabular-nums text-muted-foreground">
              ({{ group.chapters.length }})
            </span>
          </button><Button variant="ghost" v-if="group.volumeNumber !== null" @click="emit('mark-volume-read', group.volumeNumber)">{{ t('series.markVolumeRead') }}</Button>
        </div><div
          v-if="!group.showHeader || !collapsedVolumes[group.key]"
          class="divide-y divide-border/50"
        >
          <ComicChapterRow
            v-for="ch in group.chapters"
            :key="ch.id"
            :badge="chapterKindBadge(ch)"
            :title="ch.title || chapterKindBadge(ch)"
            :meta-text="chapterMetaText(ch)"
            :progress-text="
              ch.current_page > 0 && !ch.is_completed
                ? t('series.readProgress', { page: ch.current_page, total: ch.page_count })
                : ''
            "
            :progress-percent="chapterProgressPercent(ch)"
            :completed="ch.is_completed"
            :completed-label="t('series.completedBadge')"
            :missing="ch.is_missing"
            :missing-label="t('series.missingBadge')"
            :active="detail.continue_reading?.chapter_id === ch.id"
            :menu-aria-label="t('series.chapterActions')"
            @open="emit('open-chapter', ch)"
          >
            <template #menu="{ close }">
              <DropdownMenuItem
                v-if="showPushAction && !ch.is_missing && (!ch.online_tracking || ch.online_tracking.cached)"
                :disabled="!canPushMedia || isPushingSync(`comic_chapter:${ch.id}`)"
                :title="!canPushMedia ? globalT('syncPush.adminOnlyHint') : undefined"
                @select="
                  close();
                  pushMediaToSync([{ kind: 'comic_chapter', id: ch.id }], `comic_chapter:${ch.id}`)
                "
              >
                <component :is="LuUploadCloud" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                <span class="flex-1 truncate">{{ isPushingSync(`comic_chapter:${ch.id}`) ? globalT('syncPush.pushingBtn') : pushMenuLabel }}</span>
              </DropdownMenuItem>
              <DropdownMenuItem v-if="ch.online_tracking && !ch.online_tracking.cached" :disabled="cachingChapterIds.has(ch.id)" @select="
                  close();
                  emit('cache-chapter', ch)
                "><component :is="LuDownload" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('online.cacheChapterBtn') }}</span></DropdownMenuItem><DropdownMenuItem @select="
                  close();
                  emit('toggle-chapter-read', ch)
                "><component :is="LuCheck" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ ch.is_completed ? t('series.markUnread') : t('series.markRead') }}</span></DropdownMenuItem><DropdownMenuItem @select="
                  close();
                  emit('mark-prev-read', ch)
                "><component :is="LuCheckCheck" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('series.markPrevRead') }}</span></DropdownMenuItem><DropdownMenuItem v-if="isAdmin" @select="
                  close();
                  emit('edit-chapter', ch)
                "><component :is="LuPencil" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('series.editChapter') }}</span></DropdownMenuItem><DropdownMenuItem variant="destructive" v-if="isAdmin" @select="
                  close();
                  emit('delete-chapter', ch)
                "><component :is="LuTrash2" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('series.deleteChapter') }}</span></DropdownMenuItem>
            </template>
          </ComicChapterRow>
        </div></Card>
    </div>
  </section></template>
