<script setup lang="ts">
import {
  LuBookmark,
  LuCheck,
  LuDisc3,
  LuDownload,
  LuLibrary,
  LuUser,
} from 'vue-icons-plus/lu'
import {
  DropdownMenuItem,
} from '@/components/ui'
import { useMusicI18n as useI18n } from '../i18n'
import { usePlayerStore } from '../player'
import type { TranscodeProfile } from '../types'

withDefaults(
  defineProps<{
    qualityOptions: Array<{ value: TranscodeProfile; label: string; trailing: string }>
    onlineQualityOptions: Array<{ value: string; label: string }>
    hasQualityMenuItems: boolean
    savingBookmark: boolean
    downloadingCurrent: boolean
    showEntityLinks?: boolean
  }>(),
  {
    showEntityLinks: false,
  },
)

const emit = defineEmits<{
  download: []
  bookmark: []
  navigate: [path: string]
}>()

const { t } = useI18n()
const playerStore = usePlayerStore()
</script>

<template><template v-if="hasQualityMenuItems">
    <div
      class="text-[11px] font-medium flex items-center justify-between px-3 py-1.5 text-muted-foreground"
    >
      <span>{{ t('player.qualityHeading') }}</span><span v-if="playerStore.qualitySummary" class="font-mono">
        {{ playerStore.qualitySummary }}
      </span>
    </div><template v-if="playerStore.currentLocalTrack">
      <DropdownMenuItem v-for="opt in qualityOptions" :key="opt.value" @select="playerStore.setTranscodeProfile(opt.value)" :class="(playerStore.transcodeProfile === opt.value) ? 'bg-accent font-medium' : ''"><span class="flex-1 truncate">{{ opt.label }}</span><span class="ml-auto text-xs text-muted-foreground tabular-nums">{{ opt.trailing }}</span></DropdownMenuItem>
    </template><template v-else-if="playerStore.isCurrentOnline">
      <DropdownMenuItem v-for="opt in onlineQualityOptions" :key="opt.value" @select="playerStore.setOnlineQuality(opt.value)" :class="( (playerStore.currentOnlineItem?.selectedQuality ?? onlineQualityOptions[0]?.value) === opt.value ) ? 'bg-accent font-medium' : ''"><span class="flex-1 truncate">{{ opt.label }}</span></DropdownMenuItem>
    </template>
  </template><div v-if="hasQualityMenuItems" class="my-1 border-t border-border" role="separator" /><DropdownMenuItem v-if="playerStore.isCurrentOnline" :disabled="playerStore.trackingCurrentOnline" @select="playerStore.trackCurrentOnlineToLibrary()"><component :is="playerStore.isCurrentOnlineTracked ? LuCheck : LuLibrary" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ 
      playerStore.isCurrentOnlineTracked
        ? t('online.trackedInLibrary')
        : t('online.trackToLibrary')
     }}</span></DropdownMenuItem><DropdownMenuItem :disabled="downloadingCurrent" @select="emit('download')"><component :is="LuDownload" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('common.download') }}</span></DropdownMenuItem><template v-if="playerStore.currentLocalTrack">
    <DropdownMenuItem :disabled="savingBookmark" @select="emit('bookmark')"><component :is="LuBookmark" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('player.bookmarkBtn') }}</span></DropdownMenuItem><template v-if="showEntityLinks">
      <DropdownMenuItem @select="emit('navigate', `/music/library?artist=${playerStore.currentLocalTrack.artist_id}`)"><component :is="LuUser" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('common.viewArtist') }}</span></DropdownMenuItem><DropdownMenuItem @select="emit('navigate', `/music/item/${playerStore.currentLocalTrack.album_id}`)"><component :is="LuDisc3" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('common.viewAlbum') }}</span></DropdownMenuItem>
    </template>
  </template></template>
