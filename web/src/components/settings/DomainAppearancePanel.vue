<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useLibraryViewMode, type LibraryViewMode } from '@/components/domain/mediaLayout'
import {
  type SelectOption,
  SimpleSelect,
} from '@/components/ui'
import BookTypographySheet from '@/domains/book/components/reader/BookTypographySheet.vue'
import type { MediaKind } from '@/types/api'

const props = defineProps<{
  domain: MediaKind
}>()

const { t } = useI18n()

const viewMode = useLibraryViewMode(() => props.domain)

const displayModeOptions = computed<SelectOption<LibraryViewMode>[]>(() => [
  { value: 'grid', label: t('common.gridView') },
  { value: 'list', label: t('common.listView') },
])

function handleDisplayModeChange(next: string): void {
  viewMode.value = next === 'list' ? 'list' : 'grid'
}
</script>

<template>
  <div class="space-y-4">
    <section class="flex min-h-12 items-center justify-between gap-3 border-b pb-3">
      <h3 class="min-w-0 text-sm font-medium">{{ t('settings.displayModeLabel') }}</h3>
      <SimpleSelect
        :model-value="viewMode" :options="displayModeOptions" class="h-10 w-40 max-w-[58%]"
        :aria-label="t('settings.displayModeLabel')" @update:model-value="handleDisplayModeChange"
      />
    </section>
    <div v-if="domain === 'book'" id="book">
      <BookTypographySheet :compact="false" />
    </div>
  </div>
</template>
