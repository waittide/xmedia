<script setup lang="ts">
import {
  Button,
  FormField,
} from '@/components/ui'
import { useI18n } from 'vue-i18n'
import { LuFileText, LuLock, LuUnlock } from 'vue-icons-plus/lu'
import type { BookInspectorForm } from './types'

const props = withDefaults(
  defineProps<{
    form: BookInspectorForm
    bookFormat: string
    writable: boolean
    isEpub: boolean
    hasCover: boolean
    polishingBook: boolean
    hideLocks?: boolean
  }>(),
  {
    hideLocks: false,
  },
)

defineEmits<{
  polish: []
}>()

const { t } = useI18n()

function isBookFieldLocked(field: string): boolean {
  return props.form.lockedFields.includes(field)
}

function toggleBookFieldLock(field: string): void {
  if (props.form.lockedFields.includes(field)) {
    props.form.lockedFields = props.form.lockedFields.filter((f) => f !== field)
  } else {
    props.form.lockedFields = [...props.form.lockedFields, field]
  }
}

function lockFilledBookFields(): void {
  const next = new Set(props.form.lockedFields)
  if (props.form.title.trim()) next.add('title')
  if (props.form.authors.trim()) next.add('authors')
  if (props.form.series.trim()) next.add('series')
  if (props.form.subseries.trim()) next.add('subseries')
  if (props.form.seriesIndex.trim()) next.add('series_index')
  if (props.form.isbn.trim()) next.add('isbn')
  if (props.form.publisher.trim()) next.add('publisher')
  if (props.form.publishedAt.trim()) next.add('published_at')
  if (props.form.language.trim()) next.add('language')
  if (props.form.tags.trim()) next.add('tags')
  if (props.form.description.trim()) next.add('description')
  if (props.hasCover) next.add('cover')
  props.form.lockedFields = Array.from(next)
}
</script>

<template><div class="space-y-3">
    <div
      v-if="bookFormat !== 'epub'"
      class="text-xs flex items-center gap-2 rounded-md bg-primary/75 px-3 py-2 text-primary-foreground"
    >
      <LuFileText class="h-4 w-4 shrink-0" aria-hidden="true" /><span>{{ t('tool.forms.book.sidecarNotice', { format: bookFormat.toUpperCase() }) }}</span>
    </div><div
      v-if="writable && !hideLocks"
      class="text-xs font-medium flex flex-wrap items-center justify-between gap-2 rounded-md bg-background px-3 py-1.5"
    >
      <span class="flex items-center gap-1.5 text-muted-foreground">
        <LuLock class="h-3.5 w-3.5 text-warning" aria-hidden="true" /><span>{{ t('tool.forms.common.fieldLocks', { count: form.lockedFields.length }) }}</span>
      </span><div class="flex items-center gap-1">
        <Button variant="ghost" @click="lockFilledBookFields">{{ t('tool.forms.common.lockFilled') }}</Button><Button variant="ghost" v-if="form.lockedFields.length > 0" @click="form.lockedFields = []">{{ t('tool.forms.common.unlockAll') }}</Button>
      </div>
    </div><div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
      <div class="sm:col-span-2">
        <FormField size="sm" v-model="form.title" :disabled="!writable" :label="t('tool.forms.book.title')"><template v-if="writable && !hideLocks" #trailing>
            <Button variant="ghost" size="icon-sm" :aria-label="t('tool.forms.common.toggleLock', { field: t('tool.forms.book.title') })" @click="toggleBookFieldLock('title')" class="-mr-2" :class="(isBookFieldLocked('title')) ? 'bg-accent text-accent-foreground' : ''"><component :is="isBookFieldLocked('title') ? LuLock : LuUnlock" class="size-4" aria-hidden="true" /></Button>
          </template></FormField>
      </div><div class="sm:col-span-2">
        <FormField size="sm" v-model="form.authors" :disabled="!writable" :label="t('tool.forms.book.authors')"><template v-if="writable && !hideLocks" #trailing>
            <Button variant="ghost" size="icon-sm" :aria-label="t('tool.forms.common.toggleLock', { field: t('tool.forms.book.authors') })" @click="toggleBookFieldLock('authors')" class="-mr-2" :class="(isBookFieldLocked('authors')) ? 'bg-accent text-accent-foreground' : ''"><component :is="isBookFieldLocked('authors') ? LuLock : LuUnlock" class="size-4" aria-hidden="true" /></Button>
          </template></FormField>
      </div><div class="grid grid-cols-1 gap-2.5 sm:col-span-2 sm:grid-cols-12">
        <div class="sm:col-span-5">
          <FormField size="sm" v-model="form.series" :disabled="!writable" :label="t('tool.forms.book.series')" :placeholder="t('tool.forms.book.seriesPlaceholder')"><template v-if="writable && !hideLocks" #trailing>
              <Button variant="ghost" size="icon-sm" :aria-label="t('tool.forms.common.toggleLock', { field: t('tool.forms.book.series') })" @click="toggleBookFieldLock('series')" class="-mr-2" :class="(isBookFieldLocked('series')) ? 'bg-accent text-accent-foreground' : ''"><component :is="isBookFieldLocked('series') ? LuLock : LuUnlock" class="size-4" aria-hidden="true" /></Button>
            </template></FormField>
        </div><div class="sm:col-span-4">
          <FormField size="sm" v-model="form.subseries" :disabled="!writable" :label="t('tool.forms.book.subseries')" :placeholder="t('tool.forms.book.subseriesPlaceholder')"><template v-if="writable && !hideLocks" #trailing>
              <Button variant="ghost" size="icon-sm" :aria-label="t('tool.forms.common.toggleLock', { field: t('tool.forms.book.subseries') })" @click="toggleBookFieldLock('subseries')" class="-mr-2" :class="(isBookFieldLocked('subseries')) ? 'bg-accent text-accent-foreground' : ''"><component :is="isBookFieldLocked('subseries') ? LuLock : LuUnlock" class="size-4" aria-hidden="true" /></Button>
            </template></FormField>
        </div><div class="sm:col-span-3">
          <FormField size="sm" v-model="form.seriesIndex" :disabled="!writable" :label="t('tool.forms.book.seriesIndex')" :placeholder="t('tool.forms.book.seriesIndexPlaceholder')"><template v-if="writable && !hideLocks" #trailing>
              <Button variant="ghost" size="icon-sm" :aria-label="t('tool.forms.common.toggleLock', { field: t('tool.forms.book.seriesIndex') })" @click="toggleBookFieldLock('series_index')" class="-mr-2" :class="(isBookFieldLocked('series_index')) ? 'bg-accent text-accent-foreground' : ''"><component :is="isBookFieldLocked('series_index') ? LuLock : LuUnlock" class="size-4" aria-hidden="true" /></Button>
            </template></FormField>
        </div>
      </div><FormField size="sm" v-model="form.isbn" :disabled="!writable" :label="t('tool.forms.book.isbn')"><template v-if="writable && !hideLocks" #trailing>
          <Button variant="ghost" size="icon-sm" :aria-label="t('tool.forms.common.toggleLock', { field: t('tool.forms.book.isbn') })" @click="toggleBookFieldLock('isbn')" class="-mr-2" :class="(isBookFieldLocked('isbn')) ? 'bg-accent text-accent-foreground' : ''"><component :is="isBookFieldLocked('isbn') ? LuLock : LuUnlock" class="size-4" aria-hidden="true" /></Button>
        </template></FormField><FormField size="sm" v-model="form.publisher" :disabled="!writable" :label="t('tool.forms.book.publisher')"><template v-if="writable && !hideLocks" #trailing>
          <Button variant="ghost" size="icon-sm" :aria-label="t('tool.forms.common.toggleLock', { field: t('tool.forms.book.publisher') })" @click="toggleBookFieldLock('publisher')" class="-mr-2" :class="(isBookFieldLocked('publisher')) ? 'bg-accent text-accent-foreground' : ''"><component :is="isBookFieldLocked('publisher') ? LuLock : LuUnlock" class="size-4" aria-hidden="true" /></Button>
        </template></FormField><FormField size="sm" v-model="form.publishedAt" :disabled="!writable" :label="t('tool.forms.book.publishedAt')" placeholder="YYYY-MM-DD"><template v-if="writable && !hideLocks" #trailing>
          <Button variant="ghost" size="icon-sm" :aria-label="t('tool.forms.common.toggleLock', { field: t('tool.forms.book.publishedAt') })" @click="toggleBookFieldLock('published_at')" class="-mr-2" :class="(isBookFieldLocked('published_at')) ? 'bg-accent text-accent-foreground' : ''"><component :is="isBookFieldLocked('published_at') ? LuLock : LuUnlock" class="size-4" aria-hidden="true" /></Button>
        </template></FormField><FormField size="sm" v-model="form.language" :disabled="!writable" :label="t('tool.forms.book.language')" placeholder="zh / en / ja"><template v-if="writable && !hideLocks" #trailing>
          <Button variant="ghost" size="icon-sm" :aria-label="t('tool.forms.common.toggleLock', { field: t('tool.forms.book.language') })" @click="toggleBookFieldLock('language')" class="-mr-2" :class="(isBookFieldLocked('language')) ? 'bg-accent text-accent-foreground' : ''"><component :is="isBookFieldLocked('language') ? LuLock : LuUnlock" class="size-4" aria-hidden="true" /></Button>
        </template></FormField><div class="sm:col-span-2">
        <FormField size="sm" v-model="form.tags" :disabled="!writable" :label="t('tool.forms.book.tags')"><template v-if="writable && !hideLocks" #trailing>
            <Button variant="ghost" size="icon-sm" :aria-label="t('tool.forms.common.toggleLock', { field: t('tool.forms.book.tags') })" @click="toggleBookFieldLock('tags')" class="-mr-2" :class="(isBookFieldLocked('tags')) ? 'bg-accent text-accent-foreground' : ''"><component :is="isBookFieldLocked('tags') ? LuLock : LuUnlock" class="size-4" aria-hidden="true" /></Button>
          </template></FormField>
      </div><div class="sm:col-span-2">
        <FormField v-model="form.description" multiline :rows="5" :disabled="!writable" :label="t('tool.forms.book.description')"><template v-if="writable && !hideLocks" #trailing>
            <Button variant="ghost" size="icon-sm" :aria-label="t('tool.forms.common.toggleLock', { field: t('tool.forms.book.description') })" @click="toggleBookFieldLock('description')" class="-mr-2" :class="(isBookFieldLocked('description')) ? 'bg-accent text-accent-foreground' : ''"><component :is="isBookFieldLocked('description') ? LuLock : LuUnlock" class="size-4" aria-hidden="true" /></Button>
          </template></FormField>
      </div>
    </div>
  </div></template>
