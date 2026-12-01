<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useLibraryViewMode, type LibraryViewMode } from '@/components/domain/mediaLayout'
import { MdSelect, type SelectOption } from '@/components/ui'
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
  <div class="flex flex-col gap-4 sm:gap-5">
    <!-- Display Mode (Grid / List dropdown for Book, Comic, Music, Video) -->
    <section class="rounded-corner-xl bg-surface-container-low px-4 py-4 sm:px-6">
      <div class="flex flex-wrap items-center justify-between gap-4">
        <div class="min-w-0 flex-1">
          <h3 class="text-title-small text-on-surface">
            {{ t('settings.displayModeLabel') }}
          </h3>
          <p class="text-body-small mt-0.5 text-on-surface-variant">
            {{ t('settings.displayModeHint') }}
          </p>
        </div>

        <div class="w-40 shrink-0 sm:w-44">
          <MdSelect
            :model-value="viewMode"
            :options="displayModeOptions"
            size="sm"
            :aria-label="t('settings.displayModeLabel')"
            @update:model-value="handleDisplayModeChange"
          />
        </div>
      </div>
    </section>

    <!-- Book Reading Appearance & Reading Schemes -->
    <div
      v-if="domain === 'book'"
      id="book"
      class="rounded-corner-xl bg-surface-container-low p-4 sm:p-6"
    >
      <BookTypographySheet :compact="false" show-flow-mode show-metrics />
    </div>
  </div>
</template>
