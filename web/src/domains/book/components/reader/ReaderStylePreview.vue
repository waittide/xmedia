<script setup lang="ts">
import { ref } from 'vue'
import { LuChevronDown } from 'vue-icons-plus/lu'
import { useReaderAppearance } from '@/domains/book/composables/useReaderAppearance'
import { useBookI18n } from '@/domains/book/i18n'
import type { ReaderLiveStatus } from '@/domains/book/readerSchemes'
import ReaderStatusToolbar from './ReaderStatusToolbar.vue'

defineProps<{ status: ReaderLiveStatus }>()
const { t } = useBookI18n()
const appearance = useReaderAppearance()
const expanded = ref(false)
</script>

<template>
  <section
    class="overflow-hidden rounded-xl border shadow-xs"
    :style="{
      backgroundColor: appearance.resolvedBgColor.value,
      color: appearance.resolvedTextColor.value,
    }"
  >
    <button
      type="button"
      class="flex min-h-10 w-full cursor-pointer items-center justify-between px-4 text-xs font-medium opacity-75"
      :aria-expanded="expanded"
      @click="expanded = !expanded"
    >
      {{ t('reader.previewLabel') }}
      <LuChevronDown class="size-4" :class="{ 'rotate-180': expanded }" aria-hidden="true" />
    </button>
    <div v-if="expanded" class="px-4 py-2">
      <ReaderStatusToolbar position="top" :status="status" preview-mode />
    </div>
    <div
      class="px-4 pb-4"
      :style="{
        fontFamily: appearance.fontStack.value,
        paddingLeft: expanded ? `min(25%, ${appearance.marginLeftPx.value}px)` : undefined,
        paddingRight: expanded ? `min(25%, ${appearance.marginRightPx.value}px)` : undefined,
        paddingTop: expanded ? appearance.marginTopPx.value + 'px' : undefined,
        paddingBottom: expanded ? appearance.marginBottomPx.value + 'px' : undefined,
      }"
    >
      <div v-if="expanded" :style="{ textAlign: appearance.chapterAlign.value, marginBottom: appearance.chapterSpacingPx.value + 'px' }">
        <span v-if="appearance.chapterShowVolume.value" class="mb-1.5 inline-block rounded-full bg-current/10 px-2.5 py-0.5 text-xs">
          {{ status.volumeTitle }}
        </span>
        <h4 class="font-semibold leading-snug" :style="{ fontSize: appearance.chapterFontSizePx.value + 'px' }">
          {{ status.chapterTitle }}
        </h4>
      </div>
      <div
        :style="{
          fontSize: appearance.fontSizePx.value + 'px',
          fontWeight: appearance.fontWeight.value,
          lineHeight: String(appearance.lineHeight.value),
          letterSpacing: appearance.letterSpacingEm.value + 'em',
          textAlign: appearance.textAlign.value,
          textIndent: `min(45%, ${appearance.paragraphIndentEm.value}em)`,
        }"
      >
        <p :class="{ 'line-clamp-2': !expanded }">{{ t('reader.previewParagraph1') }}</p>
        <p v-if="expanded" :style="{ marginTop: appearance.paragraphSpacingPx.value + 'px' }">
          {{ t('reader.previewParagraph2') }}
        </p>
      </div>
    </div>
    <div v-if="expanded" class="px-4 py-2">
      <ReaderStatusToolbar position="bottom" :status="status" preview-mode />
    </div>
  </section>
</template>
