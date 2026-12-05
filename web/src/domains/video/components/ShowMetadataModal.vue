<script setup lang="ts">
import { ref, watch } from 'vue'
import { LuTv } from 'vue-icons-plus/lu'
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
import type { ShowSummaryDto } from '../types'
import PosterUploadField from './PosterUploadField.vue'

const props = defineProps<{
  open: boolean
  show: ShowSummaryDto | null
}>()

const emit = defineEmits<{
  close: []
  saved: [updated: ShowSummaryDto]
}>()

const { t } = useI18n()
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
  usePosterUploadPreview(() => props.show?.poster_key)

watch(
  [() => props.open, () => props.show?.id],
  ([isOpen]) => {
    clearPendingPoster()
    const s = props.show
    if (isOpen && s) {
      title.value = s.title
      originalTitle.value = s.original_title ?? ''
      summary.value = s.summary
      yearInput.value = s.year != null ? String(s.year) : ''
      ratingInput.value = s.rating != null ? String(s.rating) : ''
      studioInput.value = s.studio ?? ''
      premieredInput.value = s.premiered ?? ''
      contentRatingInput.value = s.content_rating ?? ''
      genresInput.value = s.genres.join(', ')
      tagsInput.value = s.tags.join(', ')
    }
  },
  { immediate: true },
)

async function handleSave(): Promise<void> {
  if (!props.show || !title.value.trim()) return
  saving.value = true
  try {
    let updated = await api.updateShow(props.show.id, {
      title: title.value.trim(),
      original_title: originalTitle.value.trim() || null,
      summary: summary.value.trim(),
      year: parseOptionalInt(yearInput.value),
      rating: parseOptionalRating(ratingInput.value),
      studio: studioInput.value.trim() || null,
      premiered: premieredInput.value.trim() || null,
      content_rating: contentRatingInput.value.trim() || null,
      genres: parseCsvList(genresInput.value),
      tags: parseCsvList(tagsInput.value),
    })

    if (pendingPosterFile.value) {
      updated = await api.uploadShowPoster(props.show.id, pendingPosterFile.value)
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

<template><Dialog :open="open" @update:open="(v: boolean) => { if (!v) { emit('close') } }"><DialogContent class="flex flex-col sm:max-w-lg"><DialogHeader class="flex-row items-start justify-between gap-3 pr-8"><div class="flex min-w-0 flex-col gap-1"><DialogTitle class="flex items-center gap-2"><LuTv class="h-5 w-5" aria-hidden="true" /><span>{{ t('metadata.editShowTitle') }}</span></DialogTitle></div></DialogHeader><form class="space-y-4 py-1" @submit.prevent="handleSave">
      <PosterUploadField
        :preview-src="previewPosterUrl"
        :alt="title || show?.title || ''"
        aspect-class="aspect-[2/3]"
        width-class="w-16"
        :fallback-icon="LuTv"
        :button-label="t('common.uploadPoster')"
        :pending-file-name="pendingPosterFile?.name ?? null"
        @select-file="selectPosterFile"
      /><FormField size="sm" v-model="title" required :label="t('metadata.fieldTitle')" /><FormField size="sm" v-model="originalTitle" :label="t('metadata.fieldOriginalTitle')" /><div class="grid grid-cols-3 gap-3"><FormField size="sm" v-model="yearInput" type="number" :label="t('metadata.fieldYear')" /><FormField size="sm" v-model="ratingInput" type="number" step="0.1" min="0" max="10" :label="t('metadata.fieldRating')" /><FormField size="sm" v-model="contentRatingInput" :label="t('metadata.fieldContentRating')" /></div><div class="grid grid-cols-2 gap-3"><FormField size="sm" v-model="studioInput" :label="t('metadata.fieldStudio')" /><FormField size="sm" v-model="premieredInput" placeholder="YYYY-MM-DD" :label="t('metadata.fieldPremiered')" /></div><FormField size="sm" v-model="genresInput" :label="t('metadata.fieldGenres')" /><FormField size="sm" v-model="tagsInput" :label="t('metadata.fieldTags')" /><FormField v-model="summary" multiline :rows="4" :label="t('metadata.fieldSummary')" />
    </form><DialogFooter><Button variant="ghost" :disabled="saving" @click="emit('close')">{{ t('common.cancel') }}</Button><Button :loading="saving" :disabled="!title.trim()" @click="handleSave">{{ t('common.save') }}</Button></DialogFooter></DialogContent></Dialog></template>
