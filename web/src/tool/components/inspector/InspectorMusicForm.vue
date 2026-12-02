<script setup lang="ts">
import {
  Button,
  FormField,
  SegmentedControl,
} from '@/components/ui'
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { LuCopy } from 'vue-icons-plus/lu'
import type { MusicInspectorForm } from './types'

const props = defineProps<{
  form: MusicInspectorForm
  sidecarLrcFilename: string
  fileKey: string
}>()

const { t } = useI18n()
const lyricsTab = ref<'embedded' | 'sidecar'>('embedded')

const lyricsOptions = computed(() => [
  {
    value: 'embedded' as const,
    label: t('tool.forms.music.embeddedLyrics', {
      state: props.form.embeddedLyrics.trim()
        ? t('tool.forms.music.hasLyrics')
        : t('tool.forms.music.emptyLyrics'),
    }),
  },
  {
    value: 'sidecar' as const,
    label: t('tool.forms.music.sidecarLrc', {
      state: props.form.sidecarLrc.trim()
        ? t('tool.forms.music.hasLyrics')
        : t('tool.forms.music.emptyLyrics'),
    }),
  },
])

watch(
  () => props.fileKey,
  () => {
    if (!props.form.embeddedLyrics && props.form.sidecarLrc) {
      lyricsTab.value = 'sidecar'
    } else {
      lyricsTab.value = 'embedded'
    }
  },
  { immediate: true },
)

function syncLyricsBothWays(): void {
  if (lyricsTab.value === 'embedded') {
    props.form.sidecarLrc = props.form.embeddedLyrics
  } else {
    props.form.embeddedLyrics = props.form.sidecarLrc
  }
}
</script>

<template><div class="space-y-3">
    <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
      <div class="sm:col-span-2">
        <FormField size="sm" v-model="form.title" :label="t('tool.forms.music.title')" />
      </div><FormField size="sm" v-model="form.artist" :label="t('tool.forms.music.artist')" /><FormField size="sm" v-model="form.albumArtist" :label="t('tool.forms.music.albumArtist')" /><div class="sm:col-span-2">
        <FormField size="sm" v-model="form.album" :label="t('tool.forms.music.album')" />
      </div><div class="grid grid-cols-3 gap-2.5 sm:col-span-2">
        <FormField size="sm" v-model="form.track" type="number" min="0" :label="t('tool.forms.music.track')" /><FormField size="sm" v-model="form.disc" type="number" min="0" :label="t('tool.forms.music.disc')" /><FormField size="sm" v-model="form.year" type="number" min="0" :label="t('tool.forms.music.year')" />
      </div><FormField size="sm" v-model="form.genre" :label="t('tool.forms.music.genre')" /><FormField size="sm" v-model="form.comment" :label="t('tool.forms.music.comment')" />
    </div><!-- Dual Lyrics Editor (Tonal Surface, No Nested Harsh Border) --><div class="space-y-2.5 rounded-lg bg-background p-3">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <SegmentedControl size="sm" v-model="lyricsTab" :options="lyricsOptions" /><Button variant="ghost" :title="t('tool.forms.music.syncHint')" @click="syncLyricsBothWays"><component :is="LuCopy" class="size-4 shrink-0" aria-hidden="true" />{{
            lyricsTab === 'embedded'
              ? t('tool.forms.music.syncToLrc')
              : t('tool.forms.music.syncToEmbedded')
          }}</Button>
      </div><FormField v-if="lyricsTab === 'embedded'" v-model="form.embeddedLyrics" multiline :rows="7" :aria-label="t('tool.workbench.local.embeddedLyrics')" :placeholder="t('tool.forms.music.embeddedPlaceholder')" /><FormField v-else v-model="form.sidecarLrc" multiline :rows="7" :aria-label="sidecarLrcFilename" :placeholder="t('tool.forms.music.sidecarPlaceholder', { filename: sidecarLrcFilename })" />
    </div>
  </div></template>
