<script setup lang="ts">
import { useI18n as useGlobalI18n } from 'vue-i18n'
import OptionalFields from '@/components/ui/OptionalFields.vue'
import { ref, watch } from 'vue'
import { LuPencil } from 'vue-icons-plus/lu'
import {
  Button,
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FormField,
} from '@/components/ui'
import { api } from '@/domains/book/api'
import { useBookI18n as useI18n } from '@/domains/book/i18n'
import type { BookSummaryDto } from '@/domains/book/types'

const props = defineProps<{
  open: boolean
  book: BookSummaryDto | null
}>()

const emit = defineEmits<{
  close: []
  saved: [book: BookSummaryDto]
}>()

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()

const saving = ref(false)
const errorMsg = ref('')

const formTitle = ref('')
const formAuthors = ref('')
const formTags = ref('')
const formSeries = ref('')
const formSeriesIndex = ref('')
const formRating = ref('')
const formIsbn = ref('')
const formLanguage = ref('')
const formPublisher = ref('')
const formPublishedAt = ref('')
const formDescription = ref('')

watch(
  [() => props.open, () => props.book?.id],
  ([isOpen]) => {
    if (!isOpen || !props.book) return
    errorMsg.value = ''
    const m = props.book.metadata
    formTitle.value = m.title
    formAuthors.value = m.authors.join(', ')
    formTags.value = m.tags.join(', ')
    formSeries.value = m.series ?? ''
    formSeriesIndex.value =
      m.series_index !== null && m.series_index !== undefined ? String(m.series_index) : ''
    formRating.value = m.rating !== null && m.rating !== undefined ? String(m.rating) : ''
    formIsbn.value = m.isbn ?? ''
    formLanguage.value = m.language ?? ''
    formPublisher.value = m.publisher ?? ''
    formPublishedAt.value = m.published_at ?? ''
    formDescription.value = m.description ?? ''
  },
  { immediate: true },
)

function parseOptionalNumber(val: string): number | null {
  const trimmed = val.trim()
  if (!trimmed) return null
  const num = Number(trimmed)
  return Number.isFinite(num) ? num : null
}

function splitCsv(val: string): string[] {
  return val
    .split(/[,，]/)
    .map((s) => s.trim())
    .filter(Boolean)
}

async function handleSave(): Promise<void> {
  if (!props.book || saving.value) return
  saving.value = true
  errorMsg.value = ''
  try {
    const updated = await api.updateBook(props.book.id, {
      title: formTitle.value.trim(),
      authors: splitCsv(formAuthors.value),
      tags: splitCsv(formTags.value),
      series: formSeries.value.trim() || null,
      series_index: parseOptionalNumber(formSeriesIndex.value),
      rating: parseOptionalNumber(formRating.value),
      isbn: formIsbn.value,
      language: formLanguage.value,
      publisher: formPublisher.value,
      published_at: formPublishedAt.value,
      description: formDescription.value,
    })
    emit('saved', updated)
    emit('close')
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : String(err)
  } finally {
    saving.value = false
  }
}
</script>

<template><Dialog :disable-close="saving" :open="open && book !== null" @update:open="(v: boolean) => { if (!v) { emit('close') } }"><DialogContent mobile-page :disable-close="saving" class="flex flex-col sm:max-w-lg"><DialogHeader class="flex-row items-start justify-between gap-3 pr-8"><div class="flex min-w-0 flex-col gap-1"><DialogTitle class="flex items-center gap-2"><LuPencil class="h-5 w-5" aria-hidden="true" /><span>{{ t('detail.editMetadata') }}</span></DialogTitle></div></DialogHeader><div
      v-if="errorMsg"
      role="alert"
      class="text-xs mb-4 rounded-md bg-destructive/15 px-3.5 py-2.5 text-destructive"
    >
      {{ errorMsg }}
    </div><form id="book-metadata-edit-form" class="space-y-4 py-1" @submit.prevent="handleSave">
      <FormField v-model="formTitle" :label="t('detail.bookTitle')" required />
      <FormField v-model="formAuthors" :label="t('detail.authors')" />
      <FormField v-model="formTags" :label="t('detail.tags')" />
      <FormField v-model="formDescription" multiline :rows="5" :label="t('detail.description')" />
      <OptionalFields :label="globalT('settings.seriesRating')">
        <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <FormField v-model="formSeries" :label="t('detail.series')" />
          <FormField v-model="formSeriesIndex" type="number" step="any" min="0" :label="t('detail.seriesIndex')" />
          <FormField v-model="formRating" type="number" step="0.1" min="0" max="10" :label="t('detail.rating')" />
        </div>
      </OptionalFields>
      <OptionalFields :label="globalT('settings.publishing')">
        <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <FormField v-model="formLanguage" :label="t('detail.language')" placeholder="zh-CN / en" />
          <FormField v-model="formIsbn" :label="t('detail.isbn')" />
          <FormField v-model="formPublisher" :label="t('detail.publisher')" />
          <FormField v-model="formPublishedAt" :label="t('detail.publishedAt')" placeholder="2024" />
        </div>
      </OptionalFields>
    </form><DialogFooter><Button variant="ghost" :disabled="saving" @click="emit('close')">{{ t('detail.cancel') }}</Button><Button type="submit" form="book-metadata-edit-form" :loading="saving">{{ t('detail.saveChanges') }}</Button></DialogFooter></DialogContent></Dialog></template>
