<script setup lang="ts">
import { useI18n as useGlobalI18n } from 'vue-i18n'
import OptionalFields from '@/components/ui/OptionalFields.vue'
import { ref, watch } from 'vue'
import { LuFilm } from 'vue-icons-plus/lu'
import {
  Button,
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FormField,
} from '@/components/ui'
import { useSnackbarStore } from '@/stores/snackbar'
import { api } from '../api'
import {
  parseCsvList,
  parseOptionalInt,
  usePosterUploadPreview,
} from '../composables/usePosterUploadPreview'
import { useVideoI18n as useI18n } from '../i18n'
import { useVideoStore } from '../store'
import type { VideoSummaryDto } from '../types'
import PosterUploadField from './PosterUploadField.vue'

const props = defineProps<{
  open: boolean
  video: VideoSummaryDto | null
}>()

const emit = defineEmits<{
  close: []
  saved: [updated: VideoSummaryDto]
}>()

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
const videoStore = useVideoStore()
const snackbar = useSnackbarStore()

const title = ref('')
const originalTitle = ref('')
const summary = ref('')
const yearInput = ref('')
const ratingInput = ref('')
const studioInput = ref('')
const premieredInput = ref('')
const contentRatingInput = ref('')
const seasonInput = ref('')
const episodeInput = ref('')
const genresInput = ref('')
const tagsInput = ref('')
const saving = ref(false)

function parseOptionalRating(raw: string): number | null {
  const trimmed = raw.trim()
  if (!trimmed) return null
  const n = Number.parseFloat(trimmed)
  if (!Number.isFinite(n) || n < 0) return null
  return Math.round(Math.min(10, n) * 10) / 10
}

const { pendingPosterFile, previewPosterUrl, clearPendingPoster, selectPosterFile } =
  usePosterUploadPreview(() => props.video?.poster_key)

watch(
  [() => props.open, () => props.video?.id],
  ([isOpen]) => {
    clearPendingPoster()
    const v = props.video
    if (isOpen && v) {
      title.value = v.title
      originalTitle.value = v.original_title ?? ''
      summary.value = v.summary
      yearInput.value = v.year != null ? String(v.year) : ''
      ratingInput.value = v.rating != null ? String(v.rating) : ''
      studioInput.value = v.studio ?? ''
      premieredInput.value = v.premiered ?? ''
      contentRatingInput.value = v.content_rating ?? ''
      seasonInput.value = v.season_number != null ? String(v.season_number) : ''
      episodeInput.value = v.episode_number != null ? String(v.episode_number) : ''
      genresInput.value = v.genres.join(', ')
      tagsInput.value = v.tags.join(', ')
    }
  },
  { immediate: true },
)

async function handleSave(): Promise<void> {
  if (!props.video || !title.value.trim()) return
  saving.value = true
  try {
    let updated = await api.updateVideo(props.video.id, {
      title: title.value.trim(),
      original_title: originalTitle.value.trim() || null,
      summary: summary.value.trim(),
      year: parseOptionalInt(yearInput.value),
      rating: parseOptionalRating(ratingInput.value),
      studio: studioInput.value.trim() || null,
      premiered: premieredInput.value.trim() || null,
      content_rating: contentRatingInput.value.trim() || null,
      season_number: parseOptionalInt(seasonInput.value),
      episode_number: parseOptionalInt(episodeInput.value),
      genres: parseCsvList(genresInput.value),
      tags: parseCsvList(tagsInput.value),
    })

    if (pendingPosterFile.value) {
      updated = await api.uploadVideoPoster(props.video.id, pendingPosterFile.value)
    }

    clearPendingPoster()
    await videoStore.refreshSidebar(true)
    videoStore.bumpCatalogVersion()
    emit('saved', updated)
    emit('close')
  } catch (err) {
    snackbar.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  } finally {
    saving.value = false
  }
}
</script>

<template><Dialog :disable-close="saving" :open="open" @update:open="(v: boolean) => { if (!v) { emit('close') } }"><DialogContent mobile-page :disable-close="saving" class="flex flex-col sm:max-w-lg"><DialogHeader class="flex-row items-start justify-between gap-3 pr-8"><div class="flex min-w-0 flex-col gap-1"><DialogTitle class="flex items-center gap-2"><LuFilm class="h-5 w-5" aria-hidden="true" /><span>{{ t('metadata.editVideoTitle') }}</span></DialogTitle></div></DialogHeader><form class="space-y-4 py-1" @submit.prevent="handleSave">
      <PosterUploadField
        :preview-src="previewPosterUrl"
        :alt="title || video?.title || ''"
        aspect-class="aspect-video"
        width-class="w-28"
        :fallback-icon="LuFilm"
        :button-label="t('common.uploadPoster')"
        :pending-file-name="pendingPosterFile?.name ?? null"
        @select-file="selectPosterFile"
      />
      <FormField v-model="title" required :label="t('metadata.fieldTitle')" />
      <FormField v-model="originalTitle" :label="t('metadata.fieldOriginalTitle')" />
      <FormField v-model="summary" multiline :rows="3" :label="t('metadata.fieldSummary')" />
      <OptionalFields :label="globalT('settings.videoRelease')">
        <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <FormField v-model="yearInput" type="number" :label="t('metadata.fieldYear')" />
          <FormField v-model="premieredInput" placeholder="YYYY-MM-DD" :label="t('metadata.fieldPremiered')" />
          <FormField v-model="ratingInput" type="number" step="0.1" min="0" max="10" :label="t('metadata.fieldRating')" />
          <FormField v-model="contentRatingInput" :label="t('metadata.fieldContentRating')" />
          <FormField v-model="seasonInput" type="number" :label="t('metadata.fieldSeason')" />
          <FormField v-model="episodeInput" type="number" :label="t('metadata.fieldEpisode')" />
        </div>
      </OptionalFields>
      <OptionalFields :label="globalT('settings.videoCredits')">
        <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <FormField v-model="studioInput" :label="t('metadata.fieldStudio')" />
          <FormField v-model="genresInput" :label="t('metadata.fieldGenres')" />
          <FormField v-model="tagsInput" :label="t('metadata.fieldTags')" />
        </div>
      </OptionalFields>
    </form><DialogFooter><Button variant="ghost" :disabled="saving" @click="emit('close')">{{ t('common.cancel') }}</Button><Button :loading="saving" :disabled="!title.trim()" @click="handleSave">{{ t('common.save') }}</Button></DialogFooter></DialogContent></Dialog></template>
