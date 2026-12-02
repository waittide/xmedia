<script setup lang="ts">
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui'
import { useI18n } from 'vue-i18n'
import {
  LuFileArchive,
  LuFileSignature,
  LuImage,
  LuLock,
  LuMoreVertical,
  LuPackageCheck,
  LuTrash2,
  LuUnlock,
  LuUpload,
  LuWand2,
} from 'vue-icons-plus/lu'
import type { MediaFileDetail, MediaFileEntry } from '../../types'

export type InspectorUploadSlot = 'cover' | 'series_cover' | 'poster' | 'fanart' | 'thumb'

defineProps<{
  detail: MediaFileDetail
  uploadingArtwork: boolean
  polishingBook: boolean
  bookCoverLocked: boolean
  videoPosterLocked: boolean
}>()

const emit = defineEmits<{
  uploadArtwork: [slot: InspectorUploadSlot]
  toggleBookCoverLock: []
  toggleVideoPosterLock: []
  openNormalizeEpub: [entry: MediaFileEntry]
  polishBook: []
  openComicOptimize: [entry: MediaFileEntry]
  openRename: [entry: MediaFileEntry]
  requestDelete: [entry: MediaFileEntry]
}>()

const { t } = useI18n()
</script>

<template><DropdownMenu><DropdownMenuTrigger as-child><Button variant="secondary" size="icon" :title="t('tool.inspector.moreActions')" :aria-label="t('tool.inspector.moreActions')"><component :is="LuMoreVertical" class="size-4" aria-hidden="true" /></Button></DropdownMenuTrigger><DropdownMenuContent align="end" side="bottom"><template v-if="detail.entry.media_kind !== 'video'">
      <DropdownMenuItem :disabled="uploadingArtwork" @select="emit('uploadArtwork', 'cover')"><component :is="LuUpload" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ 
          detail.entry.media_kind === 'comic'
            ? t('tool.inspector.chapterCover')
            : t('tool.actions.uploadCover')
         }}</span></DropdownMenuItem><DropdownMenuItem v-if="detail.entry.media_kind === 'comic' && detail.entry.rel_path.includes('/')" :disabled="uploadingArtwork" @select="emit('uploadArtwork', 'series_cover')"><component :is="LuImage" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('tool.inspector.seriesCover') }}</span></DropdownMenuItem><DropdownMenuItem v-if="
          detail.entry.media_kind === 'comic' &&
          (detail.entry.extension === 'cbz' || detail.entry.extension === 'zip')
        " @select="emit('openComicOptimize', detail.entry)"><component :is="LuFileArchive" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('tool.inspector.optimizeComic') }}</span></DropdownMenuItem><DropdownMenuItem v-if="detail.metadata.kind === 'book' && detail.metadata.data.writable" @select="emit('toggleBookCoverLock')"><component :is="bookCoverLocked ? LuUnlock : LuLock" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ bookCoverLocked ? t('tool.inspector.coverLocked') : t('tool.inspector.lockCover') }}</span></DropdownMenuItem><DropdownMenuItem v-if="
          detail.entry.media_kind === 'book' &&
          (detail.entry.extension === 'txt' ||
            detail.entry.extension === 'epub' ||
            detail.entry.extension === 'pdf')
        " @select="emit('openNormalizeEpub', detail.entry)"><component :is="LuPackageCheck" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ 
          detail.entry.completeness.is_normalized
            ? t('tool.inspector.normalizedEpub')
            : t('tool.inspector.normalizeToEpub')
         }}</span></DropdownMenuItem><DropdownMenuItem v-if="detail.entry.media_kind === 'book' && detail.entry.extension === 'epub'" :disabled="polishingBook" @select="emit('polishBook')"><component :is="LuWand2" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('tool.inspector.polishBook') }}</span></DropdownMenuItem>
    </template><template v-else>
      <DropdownMenuItem :disabled="uploadingArtwork" @select="emit('uploadArtwork', 'poster')"><component :is="LuImage" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('tool.actions.uploadPoster') }}</span></DropdownMenuItem><DropdownMenuItem :disabled="uploadingArtwork" @select="emit('uploadArtwork', 'fanart')"><component :is="LuUpload" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('tool.actions.uploadFanart') }}</span></DropdownMenuItem><DropdownMenuItem @select="emit('toggleVideoPosterLock')"><component :is="videoPosterLocked ? LuUnlock : LuLock" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ 
          videoPosterLocked ? t('tool.inspector.posterLocked') : t('tool.inspector.lockPoster')
         }}</span></DropdownMenuItem>
    </template><DropdownMenuItem :disabled="Boolean(detail.entry.completeness.is_organized)" @select="emit('openRename', detail.entry)"><component :is="LuFileSignature" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ 
        detail.entry.completeness.is_organized
          ? t('tool.inspector.organized')
          : t('tool.inspector.organize')
       }}</span></DropdownMenuItem><DropdownMenuItem variant="destructive" @select="emit('requestDelete', detail.entry)"><component :is="LuTrash2" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('tool.inspector.deleteEntry') }}</span></DropdownMenuItem></DropdownMenuContent></DropdownMenu></template>
