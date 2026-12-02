<script setup lang="ts">
import { ref } from 'vue'
import { LuPlus, LuTrash2 } from 'vue-icons-plus/lu'
import {
  Button,
  FormField,
} from '@/components/ui'
import { useBookI18n as useI18n } from '@/domains/book/i18n'
import type { Bookmark } from '@/domains/book/types'

defineProps<{
  bookmarks: Bookmark[]
}>()

const emit = defineEmits<{
  add: [label: string]
  select: [locator: string, scrollRatio: number]
  remove: [bookmarkId: string]
}>()

const { t } = useI18n()
const bookmarkLabel = ref('')

function handleSubmit(): void {
  const label = bookmarkLabel.value.trim()
  bookmarkLabel.value = ''
  emit('add', label)
}
</script>

<template><div class="space-y-4">
    <form class="space-y-2.5" @submit.prevent="handleSubmit">
      <FormField size="sm" v-model="bookmarkLabel" :placeholder="t('reader.bookmarkTitlePlaceholder')" /><Button type="submit" class="w-full"><component :is="LuPlus" class="size-4 shrink-0" aria-hidden="true" />{{ t('reader.addBookmark') }}</Button>
    </form><p
      v-if="bookmarks.length === 0"
      class="text-xs py-6 text-center text-muted-foreground"
    >
      {{ t('reader.noBookmarks') }}
    </p><div v-else class="space-y-1.5">
      <div
        v-for="bm in bookmarks"
        :key="bm.id"
        class="flex items-center justify-between gap-2 rounded-md bg-muted px-3 py-2.5"
      >
        <button
          type="button"
          class="min-w-0 flex-1 cursor-pointer rounded-md text-left"
          @click="emit('select', bm.location.locator, bm.location.scroll_ratio ?? 0)"
        >
          <div class="text-sm font-medium truncate text-foreground">{{ bm.title }}</div><div class="text-[11px] font-medium mt-0.5 tabular-nums text-primary">
            {{ Math.round(bm.location.progress_percent) }}%
          </div>
        </button><Button variant="ghost" size="icon-sm" :aria-label="t('common.delete')" @click="emit('remove', bm.id)"><component :is="LuTrash2" class="size-4" aria-hidden="true" /></Button>
      </div>
    </div>
  </div></template>
