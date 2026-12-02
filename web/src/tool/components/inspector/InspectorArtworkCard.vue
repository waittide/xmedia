<script setup lang="ts">
import {
  Button,
  SegmentedControl,
} from '@/components/ui'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuBookOpen,
  LuClapperboard,
  LuDisc3,
  LuFileText,
  LuFilm,
  LuImage,
  LuLayers,
  LuMusic,
  LuUpload,
} from 'vue-icons-plus/lu'
import { formatDuration } from '@/utils/format'
import type { MediaFileDetail, MediaFileEntry } from '../../types'
import InspectorQuickActionsMenu, {
  type InspectorUploadSlot,
} from './InspectorQuickActionsMenu.vue'

const props = defineProps<{
  detail: MediaFileDetail
  artworkSrc: string | null
  hasPendingCover: boolean
  isDirty: boolean
  showDirtyBadge?: boolean
  videoArtworkSlot: 'poster' | 'fanart' | 'thumb'
  uploadingArtwork: boolean
  polishingBook: boolean
  bookCoverLocked: boolean
  videoPosterLocked: boolean
}>()

const emit = defineEmits<{
  'update:videoArtworkSlot': [slot: 'poster' | 'fanart' | 'thumb']
  uploadArtwork: [slot: InspectorUploadSlot]
  toggleBookCoverLock: []
  toggleVideoPosterLock: []
  openContentEditor: [entry: MediaFileEntry]
  openNormalizeEpub: [entry: MediaFileEntry]
  polishBook: []
  openComicPages: [entry: MediaFileEntry]
  openComicOptimize: [entry: MediaFileEntry]
  openMusicTools: [entry: MediaFileEntry]
  openVideoTools: [entry: MediaFileEntry]
  openRename: [entry: MediaFileEntry]
  requestDelete: [entry: MediaFileEntry]
}>()

const { t } = useI18n()

const videoSlotOptions = computed(() => [
  { value: 'poster' as const, label: t('tool.inspector.slotPoster') },
  { value: 'fanart' as const, label: t('tool.inspector.slotFanart') },
  { value: 'thumb' as const, label: t('tool.inspector.slotThumb') },
])
</script>

<template><div class="flex gap-3.5 rounded-lg bg-background p-3.5">
    <div class="flex shrink-0 flex-col items-center gap-1.5">
      <div
        class="relative overflow-hidden rounded-md bg-muted"
        :class="detail.entry.media_kind === 'music' ? 'h-24 w-24 album-shadow' : 'h-32 w-24 book-shadow'"
      >
        <img
          v-if="artworkSrc"
          :src="artworkSrc"
          alt="artwork"
          referrerpolicy="no-referrer"
          class="h-full w-full object-cover"
        /><div
          v-else
          class="flex h-full w-full flex-col items-center justify-center gap-1 text-muted-foreground"
        >
          <LuBookOpen
            v-if="detail.entry.media_kind === 'book'"
            class="h-6 w-6 opacity-55"
            aria-hidden="true"
          /><LuLayers
            v-else-if="detail.entry.media_kind === 'comic'"
            class="h-6 w-6 opacity-55"
            aria-hidden="true"
          /><LuDisc3
            v-else-if="detail.entry.media_kind === 'music'"
            class="h-6 w-6 opacity-55"
            aria-hidden="true"
          /><LuClapperboard v-else class="h-6 w-6 opacity-55" aria-hidden="true" /><span class="text-[11px] font-medium">{{ t('tool.inspector.noCover') }}</span>
        </div><span
          v-if="hasPendingCover"
          class="text-[11px] font-medium absolute inset-x-0 bottom-0 bg-primary/90 py-0.5 text-center text-primary-foreground"
        >
          {{ t('tool.inspector.pendingCover') }}
        </span>
      </div><SegmentedControl size="sm" v-if="detail.metadata.kind === 'video'" :model-value="videoArtworkSlot" :options="videoSlotOptions" @update:model-value="emit('update:videoArtworkSlot', $event)" />
    </div><div class="flex min-w-0 flex-1 flex-col justify-between gap-2">
      <div>
        <div class="flex flex-wrap items-center gap-1.5">
          <span
            class="text-[11px] font-medium rounded-full bg-primary px-2.5 py-0.5 font-mono uppercase text-primary-foreground"
          >
            {{ detail.entry.extension }}
          </span><span
            v-if="showDirtyBadge && isDirty"
            class="text-[11px] font-medium rounded-full bg-warning/15 px-2 py-0.5 text-warning"
          >
            {{ t('tool.inspector.unsaved') }}
          </span><template v-if="detail.metadata.kind === 'music'">
            <span
              class="text-[11px] font-medium rounded-full bg-muted px-2 py-0.5 text-muted-foreground"
            >
              {{ formatDuration(detail.metadata.data.duration_secs, '—') }}
            </span><span
              v-if="detail.metadata.data.bit_rate_kbps"
              class="text-[11px] font-medium rounded-full bg-muted px-2 py-0.5 font-mono text-muted-foreground"
            >
              {{ detail.metadata.data.bit_rate_kbps }} kbps
            </span>
          </template><template v-else-if="detail.metadata.kind === 'comic'">
            <span
              class="text-[11px] font-medium rounded-full bg-muted px-2 py-0.5 text-muted-foreground"
            >
              {{ t('tool.inspector.pagesCount', { count: detail.metadata.data.page_count }) }}
            </span><span
              class="text-[11px] font-medium rounded-full bg-muted px-2 py-0.5 text-muted-foreground"
            >
              {{
                detail.metadata.data.has_comic_info_xml
                  ? t('tool.inspector.hasComicInfo')
                  : t('tool.inspector.noComicInfo')
              }}
            </span>
          </template><template v-else-if="detail.metadata.kind === 'video'">
            <span
              v-if="detail.metadata.data.width && detail.metadata.data.height"
              class="text-[11px] font-medium rounded-full bg-muted px-2 py-0.5 font-mono text-muted-foreground"
            >
              {{ detail.metadata.data.width }}×{{ detail.metadata.data.height }}
            </span><span
              v-if="detail.metadata.data.video_codec"
              class="text-[11px] font-medium rounded-full bg-muted px-2 py-0.5 font-mono uppercase text-muted-foreground"
            >
              {{ detail.metadata.data.video_codec }}
            </span>
          </template><template v-else-if="detail.metadata.kind === 'book'">
            <span
              class="text-[11px] font-medium rounded-full bg-muted px-2 py-0.5 text-muted-foreground"
            >
              {{
                detail.metadata.data.format === 'epub'
                  ? t('tool.inspector.epubEmbedded')
                  : t('tool.inspector.sidecarOpf', {
                      format: detail.metadata.data.format.toUpperCase(),
                    })
              }}
            </span>
          </template>
        </div><div
          v-if="detail.metadata.kind === 'video'"
          class="text-xs mt-2 space-y-0.5 text-muted-foreground"
        >
          <div v-if="detail.metadata.data.audio_streams.length > 0" class="truncate">
            {{
              t('tool.inspector.audioStreams', {
                summary: detail.metadata.data.audio_streams
                  .map((a) => `${a.codec.toUpperCase()}${a.language ? ` [${a.language}]` : ''}`)
                  .join(' · '),
              })
            }}
          </div><div
            v-if="
              detail.metadata.data.subtitle_streams.length > 0 ||
              detail.metadata.data.sidecar_subtitles.length > 0
            "
            class="truncate"
          >
            {{
              t('tool.inspector.subtitlesSummary', {
                embedded: detail.metadata.data.subtitle_streams.length,
                sidecar: detail.metadata.data.sidecar_subtitles.length,
              })
            }}
          </div>
        </div>
      </div><div class="flex items-center gap-2">
        <Button variant="secondary" v-if="
            detail.entry.media_kind === 'book' &&
            (detail.entry.extension === 'txt' || detail.entry.extension === 'epub')
          " @click="emit('openContentEditor', detail.entry)"><component :is="LuFileText" class="size-4 shrink-0" aria-hidden="true" />{{
            detail.entry.extension === 'txt'
              ? t('tool.inspector.txtConvertEpub')
              : t('tool.inspector.editContent')
          }}</Button><Button variant="secondary" v-else-if="detail.entry.media_kind === 'comic'" @click="emit('openComicPages', detail.entry)"><component :is="LuImage" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.inspector.comicPages') }}</Button><Button variant="secondary" v-else-if="detail.entry.media_kind === 'music'" @click="emit('openMusicTools', detail.entry)"><component :is="LuMusic" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.inspector.musicToolbox') }}</Button><Button variant="secondary" v-else-if="detail.entry.media_kind === 'video'" @click="emit('openVideoTools', detail.entry)"><component :is="LuFilm" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.inspector.videoToolbox') }}</Button><Button variant="secondary" v-else :loading="uploadingArtwork" @click="emit('uploadArtwork', 'cover')"><component :is="LuUpload" v-if="!(uploadingArtwork)" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.actions.uploadCoverBtn') }}</Button><InspectorQuickActionsMenu
          :detail="detail"
          :uploading-artwork="uploadingArtwork"
          :polishing-book="polishingBook"
          :book-cover-locked="bookCoverLocked"
          :video-poster-locked="videoPosterLocked"
          @upload-artwork="emit('uploadArtwork', $event)"
          @toggle-book-cover-lock="emit('toggleBookCoverLock')"
          @toggle-video-poster-lock="emit('toggleVideoPosterLock')"
          @open-normalize-epub="emit('openNormalizeEpub', $event)"
          @polish-book="emit('polishBook')"
          @open-comic-optimize="emit('openComicOptimize', $event)"
          @open-rename="emit('openRename', $event)"
          @request-delete="emit('requestDelete', $event)"
        />
      </div>
    </div>
  </div></template>
