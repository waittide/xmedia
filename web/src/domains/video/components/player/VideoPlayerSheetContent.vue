<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { LuCheck, LuDownload } from 'vue-icons-plus/lu'
import {
  Button,
  FormField,
  type SelectOption,
  SimpleSelect,
} from '@/components/ui'
import { VIDEO_SPEED_OPTIONS } from '@/domains/video/composables/useVideoPlayerCore'
import { useVideoI18n as useI18n } from '@/domains/video/i18n'

export interface VideoPlayerEpisodeItem {
  id: string
  label: string
  subtitle?: string
  active: boolean
  watched?: boolean
  disabled?: boolean
}

const props = defineProps<{
  sheetKey: string | null
  teleportTo: HTMLElement | null
  playbackRate: number
  qualityValue: string
  qualityOptions: SelectOption[]
  lineValue: string
  lineOptions: SelectOption[]
  audioValue: string
  audioOptions: SelectOption[]
  subtitleValue: string
  subtitleOptions: SelectOption[]
  downloadUrl: string | null
  episodes: VideoPlayerEpisodeItem[]
  episodeGroupValue: string
  episodeGroupOptions: SelectOption[]
}>()

const emit = defineEmits<{
  'select-speed': [rateValue: string]
  'update:quality': [value: string]
  'update:line': [value: string]
  'update:audio': [value: string]
  'update:subtitle': [value: string]
  'select-episode': [id: string]
}>()

const { t } = useI18n()

const episodeFilter = ref('')

watch(
  () => props.sheetKey,
  (next) => {
    if (next !== 'episodes') {
      episodeFilter.value = ''
    }
  },
)

const filteredEpisodes = computed(() => {
  const q = episodeFilter.value.trim().toLowerCase()
  if (!q) return props.episodes
  return props.episodes.filter(
    (ep) =>
      ep.label.toLowerCase().includes(q) ||
      (ep.subtitle?.toLowerCase().includes(q) ?? false),
  )
})
</script>

<template><div v-if="sheetKey === 'episodes'" class="space-y-4">
    <div v-if="episodeGroupOptions.length > 1" class="space-y-1.5">
      <span class="text-xs font-medium block text-muted-foreground">
        {{ t('player.lineLabel') }}
      </span><SimpleSelect size="sm" :portal-to="teleportTo ?? undefined" :model-value="episodeGroupValue" :options="episodeGroupOptions" @change="emit('update:line', $event)" />
    </div><FormField size="sm" v-if="episodes.length > 12" v-model="episodeFilter" type="search" clearable :placeholder="t('online.filterEpisodesPlaceholder')" /><div class="space-y-1.5">
      <button
        v-for="ep in filteredEpisodes"
        :key="ep.id"
        type="button"
        :disabled="ep.disabled"
        class="flex w-full cursor-pointer items-center justify-between gap-3 rounded-md px-3.5 py-2.5 text-left transition-colors duration-150 disabled:cursor-not-allowed disabled:opacity-38"
        :class="ep.active ? 'bg-primary text-primary-foreground' : 'bg-card text-foreground hover:bg-muted'"
        @click="emit('select-episode', ep.id)"
      >
        <div class="min-w-0 flex-1">
          <div class="text-sm font-medium truncate">{{ ep.label }}</div><div v-if="ep.subtitle" class="text-xs mt-0.5 truncate opacity-80">
            {{ ep.subtitle }}
          </div>
        </div><LuCheck v-if="ep.active || ep.watched" class="h-4 w-4 shrink-0" aria-hidden="true" />
      </button>
    </div>
  </div><div v-else-if="sheetKey === 'settings'" class="space-y-5">
    <div class="space-y-2">
      <span class="text-xs font-medium block text-muted-foreground">
        {{ t('player.speed') }}
      </span><div class="flex flex-wrap gap-1.5">
        <Button size="xs" :variant="(String(playbackRate) === opt.value) ? 'default' : 'outline'" v-for="opt in VIDEO_SPEED_OPTIONS" :key="opt.value" @click="emit('select-speed', opt.value)" class="h-7 rounded-md text-xs"><span>{{ opt.label }}</span></Button>
      </div>
    </div><div v-if="qualityOptions.length > 0" class="space-y-1.5">
      <span class="text-xs font-medium block text-muted-foreground">
        {{ t('player.quality') }}
      </span><SimpleSelect size="sm" :portal-to="teleportTo ?? undefined" :model-value="qualityValue" :options="qualityOptions" @change="emit('update:quality', $event)" />
    </div><div v-if="lineOptions.length > 1" class="space-y-1.5">
      <span class="text-xs font-medium block text-muted-foreground">
        {{ t('player.lineLabel') }}
      </span><SimpleSelect size="sm" :portal-to="teleportTo ?? undefined" :model-value="lineValue" :options="lineOptions" @change="emit('update:line', $event)" />
    </div><div v-if="audioOptions.length > 1" class="space-y-1.5">
      <span class="text-xs font-medium block text-muted-foreground">
        {{ t('player.audioTrack') }}
      </span><SimpleSelect size="sm" :portal-to="teleportTo ?? undefined" :model-value="audioValue" :options="audioOptions" @change="emit('update:audio', $event)" />
    </div><div v-if="subtitleOptions.length > 1" class="space-y-1.5">
      <span class="text-xs font-medium block text-muted-foreground">
        {{ t('player.subtitles') }}
      </span><SimpleSelect size="sm" :portal-to="teleportTo ?? undefined" :model-value="subtitleValue" :options="subtitleOptions" @change="emit('update:subtitle', $event)" />
    </div><div v-if="downloadUrl" class="pt-2">
      <Button variant="secondary" :href="downloadUrl" class="w-full"><component :is="LuDownload" class="size-4 shrink-0" aria-hidden="true" />{{ t('common.downloadBtn') }}</Button>
    </div>
  </div></template>
