<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import { LuChevronLeft, LuChevronRight, LuEye, LuImage, LuLock } from 'vue-icons-plus/lu'
import {
  MdButton,
  MdCircularProgress,
  MdDialog,
  MdIconButton,
  MdSegmentedButton,
  type SegmentedOption,
} from '@/components/ui'
import { useBookI18n as useI18n } from '@/domains/book/i18n'
import type { EpubIllustrationItem } from '@/domains/book/readers/EpubReader.vue'

type GalleryFilterMode = 'unlocked' | 'all'

const props = defineProps<{
  items: EpubIllustrationItem[]
  loading: boolean
  maxUnlockedChapterIndex: number
}>()

const emit = defineEmits<{
  select: [sectionHref: string]
}>()

const { t } = useI18n()

const filterMode = ref<GalleryFilterMode>('unlocked')
const revealedMap = reactive<Record<string, boolean>>({})
const activePreviewId = ref<string | null>(null)

function isUnlocked(item: EpubIllustrationItem): boolean {
  return item.chapterIndex <= props.maxUnlockedChapterIndex || Boolean(revealedMap[item.id])
}

function revealSingle(itemId: string): void {
  revealedMap[itemId] = true
}

const unlockedCount = computed(
  () => props.items.filter((item) => item.chapterIndex <= props.maxUnlockedChapterIndex).length,
)

const hasLockedItems = computed(() => unlockedCount.value < props.items.length)

const filterOptions = computed<SegmentedOption<GalleryFilterMode>[]>(() => [
  {
    value: 'unlocked',
    label: t('reader.illustrationsUnlockedTab', {
      unlocked: unlockedCount.value,
      total: props.items.length,
    }),
  },
  {
    value: 'all',
    label: t('reader.illustrationsAllTab', { total: props.items.length }),
  },
])

const visibleItems = computed<EpubIllustrationItem[]>(() => {
  if (filterMode.value === 'all' || !hasLockedItems.value) {
    return props.items
  }
  return props.items.filter((item) => isUnlocked(item))
})

interface ChapterIllustrationGroup {
  chapterIndex: number
  chapterTitle: string
  sectionHref: string
  items: EpubIllustrationItem[]
}

const groupedVisibleItems = computed<ChapterIllustrationGroup[]>(() => {
  const groups: ChapterIllustrationGroup[] = []
  const byChapter = new Map<number, ChapterIllustrationGroup>()
  for (const item of visibleItems.value) {
    let group = byChapter.get(item.chapterIndex)
    if (!group) {
      group = {
        chapterIndex: item.chapterIndex,
        chapterTitle: item.chapterTitle,
        sectionHref: item.sectionHref,
        items: [],
      }
      byChapter.set(item.chapterIndex, group)
      groups.push(group)
    }
    group.items.push(item)
  }
  return groups
})

const navigablePreviewItems = computed<EpubIllustrationItem[]>(() =>
  visibleItems.value.filter((item) => isUnlocked(item)),
)

const activePreviewIndex = computed(() =>
  activePreviewId.value
    ? navigablePreviewItems.value.findIndex((item) => item.id === activePreviewId.value)
    : -1,
)

const activePreviewItem = computed<EpubIllustrationItem | null>(() =>
  activePreviewIndex.value >= 0
    ? (navigablePreviewItems.value[activePreviewIndex.value] ?? null)
    : null,
)

function openPreview(item: EpubIllustrationItem): void {
  if (!isUnlocked(item)) return
  activePreviewId.value = item.id
}

function stepPreview(delta: number): void {
  const nextIdx = activePreviewIndex.value + delta
  const target = navigablePreviewItems.value[nextIdx]
  if (target) {
    activePreviewId.value = target.id
  }
}

function handleJumpToChapter(item: EpubIllustrationItem): void {
  activePreviewId.value = null
  emit('select', item.sectionHref)
}
</script>

<template>
  <div class="space-y-4">
    <MdSegmentedButton
      v-if="items.length > 0 && hasLockedItems"
      v-model="filterMode"
      :options="filterOptions"
      size="sm"
      full-width
      :show-check="false"
    />

    <div
      v-if="loading"
      class="flex flex-col items-center justify-center gap-2.5 py-10 text-on-surface-variant"
    >
      <MdCircularProgress indeterminate :size="28" :stroke-width="3" />
      <span class="text-body-small">{{ t('reader.illustrationsLoading') }}</span>
    </div>

    <div
      v-else-if="items.length === 0 || visibleItems.length === 0"
      class="flex flex-col items-center justify-center gap-2 py-10 text-center text-on-surface-variant"
    >
      <LuImage class="h-8 w-8 opacity-50" aria-hidden="true" />
      <p class="text-body-small">{{ t('reader.illustrationsEmpty') }}</p>
      <MdButton
        v-if="items.length > 0 && filterMode === 'unlocked'"
        variant="tonal"
        @click="filterMode = 'all'"
      >
        {{ t('reader.illustrationsAllTab', { total: items.length }) }}
      </MdButton>
    </div>

    <div v-else class="space-y-5">
      <section
        v-for="group in groupedVisibleItems"
        :key="`chap-group-${group.chapterIndex}`"
        class="space-y-2"
      >
        <div class="flex items-center justify-between gap-2">
          <h4 class="text-label-large truncate text-on-surface">
            {{ group.chapterTitle }}
          </h4>
          <span class="text-label-small shrink-0 tabular-nums text-on-surface-variant">
            {{ group.items.length }}
          </span>
        </div>

        <div class="grid grid-cols-2 gap-2.5">
          <div
            v-for="item in group.items"
            :key="item.id"
            class="relative overflow-hidden rounded-corner-md bg-surface-container"
          >
            <button
              v-if="isUnlocked(item)"
              type="button"
              class="md-state group block aspect-[3/4] w-full cursor-pointer overflow-hidden text-left"
              @click="openPreview(item)"
            >
              <img
                :src="item.src"
                :alt="item.alt || group.chapterTitle"
                loading="lazy"
                class="h-full w-full object-cover transition-transform duration-200 ease-standard group-hover:scale-[1.03]"
              />
            </button>

            <div
              v-else
              class="flex aspect-[3/4] w-full flex-col items-center justify-center gap-2 bg-surface-container-high px-3 text-center"
            >
              <LuLock class="h-5 w-5 text-on-surface-variant" aria-hidden="true" />
              <p class="text-label-small text-on-surface-variant">
                {{ t('reader.illustrationLockedHint', { chapter: item.chapterIndex + 1 }) }}
              </p>
              <MdButton variant="tonal" :icon="LuEye" @click="revealSingle(item.id)">
                {{ t('reader.illustrationRevealBtn') }}
              </MdButton>
            </div>
          </div>
        </div>
      </section>
    </div>

    <MdDialog
      :open="activePreviewItem !== null"
      :title="activePreviewItem?.chapterTitle || t('reader.illustrations')"
      size="lg"
      show-close
      footer-align="between"
      @close="activePreviewId = null"
    >
      <div v-if="activePreviewItem" class="relative flex items-center justify-center">
        <img
          :src="activePreviewItem.src"
          :alt="activePreviewItem.alt || activePreviewItem.chapterTitle"
          class="max-h-[72dvh] w-auto max-w-full rounded-corner-sm object-contain"
        />

        <MdIconButton
          v-if="activePreviewIndex > 0"
          variant="tonal"
          :icon="LuChevronLeft"
          :aria-label="t('reader.prevPage')"
          class="absolute left-2 top-1/2 -translate-y-1/2 shadow-elevation-1"
          @click="stepPreview(-1)"
        />
        <MdIconButton
          v-if="activePreviewIndex >= 0 && activePreviewIndex + 1 < navigablePreviewItems.length"
          variant="tonal"
          :icon="LuChevronRight"
          :aria-label="t('reader.nextPage')"
          class="absolute right-2 top-1/2 -translate-y-1/2 shadow-elevation-1"
          @click="stepPreview(1)"
        />
      </div>

      <template #footer>
        <span class="text-label-medium tabular-nums text-on-surface-variant">
          {{ activePreviewIndex + 1 }} / {{ navigablePreviewItems.length }}
        </span>
        <div class="flex items-center gap-2">
          <MdButton
            v-if="activePreviewItem"
            variant="tonal"
            @click="handleJumpToChapter(activePreviewItem)"
          >
            {{ t('reader.illustrationJumpChapter') }}
          </MdButton>
        </div>
      </template>
    </MdDialog>
  </div>
</template>
