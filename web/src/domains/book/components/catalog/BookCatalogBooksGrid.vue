<script setup lang="ts">
import { computed } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import { LuBookOpen, LuTrash2, LuX } from 'vue-icons-plus/lu'
import { MediaItemCard, mediaGridClassFor, mediaListClass, type LibraryViewMode } from '@/components/domain'
import {
  DropdownMenuItem,
} from '@/components/ui'
import { api } from '@/domains/book/api'
import { useBookI18n } from '@/domains/book/i18n'
import type { BookSummaryDto } from '@/domains/book/types'
import { bookSummaryToVM, hasBookProgress } from '@/domains/book/utils/bookVm'
import { itemRoute, playRoute, type MediaItemVM } from '@/sources'
import { useAuthStore } from '@/stores/auth'
import { useDialogStore } from '@/stores/dialog'
import { useSnackbarStore } from '@/stores/snackbar'

const props = withDefaults(
  defineProps<{
    books: readonly BookSummaryDto[]
    viewMode?: LibraryViewMode
  }>(),
  {
    viewMode: 'grid',
  },
)

const emit = defineEmits<{
  mutated: []
}>()

const { t } = useBookI18n()
const { t: globalT } = useGlobalI18n()
const authStore = useAuthStore()
const dialogStore = useDialogStore()
const snackbarStore = useSnackbarStore()

const localBookVMs = computed<Array<{ book: BookSummaryDto; vm: MediaItemVM }>>(() =>
  props.books.map((book) => ({
    book,
    vm: bookSummaryToVM(book, {
      unknownAuthor: t('catalog.unknownAuthor'),
      missingLabel: t('catalog.missingBadge'),
    }),
  })),
)

async function handleDeleteBookFromCard(book: BookSummaryDto): Promise<void> {
  const confirmed = await dialogStore.confirm({
    title: t('detail.deleteBook'),
    message: t('detail.confirmDeleteBook', { title: book.metadata.title }),
    danger: true,
  })
  if (!confirmed) return
  try {
    await api.deleteBook(book.id)
    emit('mutated')
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}

async function handleUnbindBookFromCard(book: BookSummaryDto): Promise<void> {
  const confirmed = await dialogStore.confirm({
    title: globalT('pool.unbindConfirmTitle'),
    message: book.online_tracking
      ? globalT('pool.unbindOnlineConfirmMessage', { title: book.metadata.title })
      : globalT('pool.unbindConfirmMessage', { title: book.metadata.title }),
    danger: true,
    confirmText: globalT('pool.unbindBtn'),
  })
  if (!confirmed) return
  try {
    await api.unbindItem(book.id)
    snackbarStore.show(globalT('pool.unboundToast'))
    emit('mutated')
  } catch (err) {
    snackbarStore.show({
      message: err instanceof Error ? err.message : String(err),
      tone: 'error',
    })
  }
}
</script>

<template><div :class="viewMode === 'list' ? mediaListClass() : mediaGridClassFor('poster')">
    <MediaItemCard
      v-for="entry in localBookVMs"
      :key="entry.book.id"
      :item="entry.vm"
      aspect="poster"
      :layout="viewMode === 'list' ? 'horizontal' : 'vertical'"
      cover-style="book"
    >
      <template #menu>
        <DropdownMenuItem v-if="!entry.book.is_missing" :to="playRoute({ scope: 'local', domain: 'book', id: entry.book.id })"><component :is="LuBookOpen" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ 
            hasBookProgress(entry.book.progress)
              ? t('catalog.continueReading')
              : t('catalog.startReading')
           }}</span></DropdownMenuItem><DropdownMenuItem :to="itemRoute({ scope: 'local', domain: 'book', id: entry.book.id })"><component :is="LuBookOpen" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('catalog.openDetail') }}</span></DropdownMenuItem><DropdownMenuItem variant="destructive" @select="handleUnbindBookFromCard(entry.book)"><component :is="LuX" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ globalT('pool.unbindBtn') }}</span></DropdownMenuItem><DropdownMenuItem variant="destructive" v-if="authStore.isAdmin" @select="handleDeleteBookFromCard(entry.book)"><component :is="LuTrash2" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('detail.deleteBook') }}</span></DropdownMenuItem>
      </template>
    </MediaItemCard>
  </div></template>
