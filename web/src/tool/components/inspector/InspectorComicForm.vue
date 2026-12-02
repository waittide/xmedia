<script setup lang="ts">
import {
  FormField,
  SimpleSelect,
} from '@/components/ui'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import type { ComicInspectorForm } from './types'

defineProps<{
  form: ComicInspectorForm
}>()

const { t } = useI18n()

const directionOptions = computed(() => [
  { value: 'rtl', label: t('tool.forms.comic.dirRtl') },
  { value: 'ltr', label: t('tool.forms.comic.dirLtr') },
  { value: 'webtoon', label: t('tool.forms.comic.dirWebtoon') },
])
</script>

<template><div class="space-y-3">
    <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
      <div class="sm:col-span-2">
        <FormField size="sm" v-model="form.series" :label="t('tool.forms.comic.series')" />
      </div><div class="sm:col-span-2">
        <FormField size="sm" v-model="form.seriesGroup" :label="t('tool.forms.comic.seriesGroup')" :placeholder="t('tool.forms.comic.seriesGroupPlaceholder')" />
      </div><div class="sm:col-span-2">
        <FormField size="sm" v-model="form.title" :label="t('tool.forms.comic.title')" />
      </div><div class="grid grid-cols-3 gap-2.5 sm:col-span-2">
        <FormField size="sm" v-model="form.number" :label="t('tool.forms.comic.number')" /><FormField size="sm" v-model="form.volume" type="number" :label="t('tool.forms.comic.volume')" /><FormField size="sm" v-model="form.year" type="number" :label="t('tool.forms.common.year')" />
      </div><FormField size="sm" v-model="form.writers" :label="t('tool.forms.comic.writers')" /><FormField size="sm" v-model="form.pencillers" :label="t('tool.forms.comic.pencillers')" /><FormField size="sm" v-model="form.publisher" :label="t('tool.forms.common.publisher')" /><FormField size="sm" v-model="form.language" :label="t('tool.forms.common.language')" :placeholder="t('tool.forms.comic.languagePlaceholder')" /><div class="flex flex-col gap-1 sm:col-span-2">
        <span class="text-xs font-medium text-muted-foreground">
          {{ t('tool.forms.comic.direction') }}
        </span><SimpleSelect size="sm" v-model="form.direction" :options="directionOptions" />
      </div><FormField size="sm" v-model="form.genres" :label="t('tool.forms.comic.genres')" /><FormField size="sm" v-model="form.tags" :label="t('tool.forms.comic.tags')" /><div class="sm:col-span-2">
        <FormField v-model="form.summary" multiline :rows="5" :label="t('tool.forms.comic.summary')" />
      </div>
    </div>
  </div></template>
