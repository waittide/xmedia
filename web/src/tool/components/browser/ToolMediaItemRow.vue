<script setup lang="ts">
import {
  Button,
  Checkbox,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuBookOpen,
  LuClapperboard,
  LuDisc3,
  LuMoreVertical,
  LuFileSignature,
  LuFileText,
  LuFilm,
  LuFolder,
  LuImage,
  LuLayers,
  LuLoader2,
  LuMusic,
  LuPackageCheck,
  LuSparkles,
  LuTrash2,
} from 'vue-icons-plus/lu'
import { formatBytes } from '@/utils/format'
import { buildArtworkUrl } from '../../api'
import type { ScrapeSubItem } from '../../tasks'
import type { MediaFileEntry } from '../../types'

const props = defineProps<{
  file: MediaFileEntry
  selectionKey: string
  isInspecting: boolean
  isSelected: boolean
  rootBadge: string | undefined
  dirBadge: string | null
  taskStatus: ScrapeSubItem['status'] | undefined
  artworkVersion: number
  isOrigBackup: boolean
}>()

const emit = defineEmits<{
  inspectFile: [entry: MediaFileEntry]
  toggleSelectFile: [key: string, shiftKey?: boolean]
  openBookContentEditor: [entry: MediaFileEntry]
  openBookNormalizeEpub: [entries: MediaFileEntry[]]
  openComicPageManager: [entry: MediaFileEntry]
  openMusicToolbox: [entries: MediaFileEntry[]]
  openVideoToolbox: [entries: MediaFileEntry[]]
  openRename: [entries?: MediaFileEntry[]]
  enqueueScrapeFiles: [entries: MediaFileEntry[]]
  requestDeleteFiles: [paths: string[], deleteCompanions: boolean]
}>()

const { t } = useI18n()

const hasMissingChips = computed(
  () =>
    !props.file.completeness.has_cover ||
    !props.file.completeness.has_summary_or_lyrics ||
    !props.file.completeness.has_nfo_or_tag_block ||
    (props.file.media_kind === 'book' && props.file.extension === 'epub' && props.isOrigBackup),
)
</script>

<template><div
    class="group flex items-center gap-3 px-4 py-2.5 transition-colors duration-150"
    :class="isInspecting ? 'bg-secondary/75' : isSelected ? 'bg-primary/35' : 'hover:bg-muted/60'"
  >
    <div
      class="shrink-0"
      @click="emit('toggleSelectFile', selectionKey, $event.shiftKey)"
    >
      <Checkbox :model-value="isSelected" :aria-label="file.display_title || file.file_name" />
    </div><!-- Primary Inspect Trigger (Sibling to Checkbox & Action Buttons — Zero Nested Interactive Roles) --><button
      type="button"
      class="flex min-w-0 flex-1 cursor-pointer items-center gap-3.5 rounded-md py-0.5 text-left outline-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-secondary"
      @click="emit('inspectFile', file)"
    >
      <!-- Artwork Thumbnail --><div
        class="relative shrink-0 overflow-hidden rounded-md bg-muted"
        :class="file.media_kind === 'music' ? 'h-12 w-12' : 'h-14 w-10'"
      >
        <img
          v-if="file.completeness.has_cover"
          :src="
            buildArtworkUrl(
              file.root_id,
              file.rel_path,
              file.media_kind,
              artworkVersion,
              file.media_kind === 'video' ? 'poster' : 'cover',
            )
          "
          alt=""
          loading="lazy"
          referrerpolicy="no-referrer"
          class="h-full w-full object-cover"
        /><div
          v-else
          class="flex h-full w-full items-center justify-center text-muted-foreground"
        >
          <LuBookOpen v-if="file.media_kind === 'book'" class="h-4 w-4 opacity-55" aria-hidden="true" /><LuLayers v-else-if="file.media_kind === 'comic'" class="h-4 w-4 opacity-55" aria-hidden="true" /><LuDisc3 v-else-if="file.media_kind === 'music'" class="h-4 w-4 opacity-55" aria-hidden="true" /><LuClapperboard v-else class="h-4 w-4 opacity-55" aria-hidden="true" />
        </div>
      </div><!-- Title, Subtitle & File Meta --><div class="min-w-0 flex-1">
        <div class="flex items-center gap-2">
          <span class="text-sm font-medium truncate text-foreground">
            {{ file.display_title }}
          </span><span
            class="text-[11px] font-medium shrink-0 rounded-full bg-muted px-2 py-0.5 font-mono uppercase text-muted-foreground"
          >
            {{ file.extension }}
          </span><span
            v-if="rootBadge"
            class="text-[11px] font-medium hidden shrink-0 rounded-full bg-secondary/75 px-2 py-0.5 text-secondary-foreground sm:inline-flex"
          >
            {{ rootBadge }}
          </span><span
            v-if="taskStatus === 'running'"
            class="text-[11px] font-medium inline-flex shrink-0 items-center gap-1 rounded-full bg-primary px-2 py-0.5 text-primary-foreground"
          >
            <LuLoader2 class="h-3 w-3 animate-spin" aria-hidden="true" /><span>{{ t('tool.row.statusScraping') }}</span>
          </span><span
            v-else-if="taskStatus === 'queued'"
            class="text-[11px] font-medium shrink-0 rounded-full bg-muted px-2 py-0.5 text-muted-foreground"
          >
            {{ t('tool.row.statusQueued') }}
          </span><span
            v-else-if="taskStatus === 'unmatched'"
            class="text-[11px] font-medium shrink-0 rounded-full bg-warning/15 px-2 py-0.5 text-warning"
          >
            {{ t('tool.row.statusUnmatched') }}
          </span><span
            v-else-if="taskStatus === 'failed'"
            class="text-[11px] font-medium shrink-0 rounded-full bg-destructive/15 px-2 py-0.5 text-destructive"
          >
            {{ t('tool.row.statusFailed') }}
          </span><span
            v-if="file.year != null"
            class="text-[11px] font-medium shrink-0 font-mono text-muted-foreground"
          >
            {{ file.year }}
          </span>
        </div><div
          class="text-xs mt-0.5 flex flex-wrap items-center gap-x-2 gap-y-0.5 text-muted-foreground"
        >
          <span
            v-if="dirBadge"
            class="text-[11px] font-medium inline-flex max-w-[14rem] items-center gap-1 truncate rounded-full bg-muted px-2 py-0.5"
            :title="dirBadge"
          >
            <LuFolder class="h-3 w-3 shrink-0 text-primary" aria-hidden="true" /><span class="truncate">{{ dirBadge }}</span>
          </span><span v-if="file.display_subtitle" class="truncate">
            {{ file.display_subtitle }}
          </span><span class="truncate font-mono opacity-75">{{ file.file_name }}</span><span class="shrink-0 font-mono opacity-75">{{ formatBytes(file.file_size) }}</span>
        </div>
      </div><!-- Missing / Anomaly Chips Only (No Green Normal Noise) --><div v-if="hasMissingChips" class="hidden shrink-0 items-center gap-1 sm:flex">
        <span
          v-if="!file.completeness.has_cover"
          class="text-[11px] font-medium rounded-full bg-warning/15 px-2 py-0.5 text-warning"
        >
          {{ t('tool.row.missingCover') }}
        </span><span
          v-if="!file.completeness.has_summary_or_lyrics"
          class="text-[11px] font-medium rounded-full bg-muted px-2 py-0.5 text-muted-foreground"
        >
          {{
            file.media_kind === 'music'
              ? t('tool.row.missingLyrics')
              : t('tool.row.missingSummary')
          }}
        </span><span
          v-if="!file.completeness.has_nfo_or_tag_block"
          class="text-[11px] font-medium rounded-full bg-muted px-2 py-0.5 text-muted-foreground"
        >
          {{ t('tool.row.missingTags') }}
        </span><span
          v-if="file.media_kind === 'book' && file.extension === 'epub' && isOrigBackup"
          class="text-[11px] font-medium rounded-full bg-muted px-2 py-0.5 text-muted-foreground"
          :title="t('tool.row.origBackupHint')"
        >
          {{ t('tool.row.origBackup') }}
        </span>
      </div>
    </button><!-- Row Actions: 1 Quick Scrape Icon + Overflow MdMenu --><div class="flex shrink-0 items-center gap-0.5">
      <Button variant="ghost" size="icon-sm" :title="t('tool.row.quickScrape')" :aria-label="t('tool.row.quickScrape')" @click="emit('enqueueScrapeFiles', [file])"><component :is="LuSparkles" class="size-4" aria-hidden="true" /></Button><DropdownMenu><DropdownMenuTrigger as-child><Button variant="ghost" size="icon-sm" :title="t('tool.row.moreActions')" :aria-label="t('tool.row.moreActions')"><component :is="LuMoreVertical" class="size-4" aria-hidden="true" /></Button></DropdownMenuTrigger><DropdownMenuContent align="end" side="bottom"><DropdownMenuItem v-if="file.media_kind === 'book' && (file.extension === 'txt' || file.extension === 'epub')" @select="emit('openBookContentEditor', file)"><component :is="LuFileText" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ file.extension === 'txt' ? t('tool.row.editTxtConvert') : t('tool.row.editContent') }}</span></DropdownMenuItem><DropdownMenuItem v-if="
            file.media_kind === 'book' &&
            (file.extension === 'txt' || file.extension === 'epub' || file.extension === 'pdf') &&
            !isOrigBackup
          " @select="emit('openBookNormalizeEpub', [file])"><component :is="LuPackageCheck" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ 
            file.completeness.is_normalized
              ? t('tool.row.reNormalizeEpub')
              : t('tool.row.normalizeEpub')
           }}</span></DropdownMenuItem><DropdownMenuItem v-if="file.media_kind === 'comic'" @select="emit('openComicPageManager', file)"><component :is="LuImage" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('tool.row.comicPages') }}</span></DropdownMenuItem><DropdownMenuItem v-if="file.media_kind === 'music'" @select="emit('openMusicToolbox', [file])"><component :is="LuMusic" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('tool.row.musicToolbox') }}</span></DropdownMenuItem><DropdownMenuItem v-if="file.media_kind === 'video'" @select="emit('openVideoToolbox', [file])"><component :is="LuFilm" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('tool.row.videoToolbox') }}</span></DropdownMenuItem><DropdownMenuItem v-if="!file.completeness.is_organized" @select="emit('openRename', [file])"><component :is="LuFileSignature" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('tool.row.organizeItem') }}</span></DropdownMenuItem><DropdownMenuItem variant="destructive" @select="emit('requestDeleteFiles', [selectionKey], true)"><component :is="LuTrash2" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('tool.row.deleteWithCompanions') }}</span></DropdownMenuItem></DropdownMenuContent></DropdownMenu>
    </div>
  </div></template>
