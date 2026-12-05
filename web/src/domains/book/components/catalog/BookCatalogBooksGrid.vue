<script setup lang="ts">
import { useI18n as useGlobalI18n } from 'vue-i18n'
import { RouterLink } from 'vue-router'
import {
  LuBookOpen,
  LuHeart,
  LuMoreVertical,
  LuTrash2,
  LuX,
} from 'vue-icons-plus/lu'
import type { LibraryViewMode } from '@/components/domain'
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
  MediaCoverImage,
} from '@/components/ui'
import { api } from '@/domains/book/api'
import { useBookI18n } from '@/domains/book/i18n'
import type { BookSummaryDto } from '@/domains/book/types'
import { hasBookProgress } from '@/domains/book/utils/bookVm'
import { itemRoute, playRoute } from '@/sources'
import { useAuthStore } from '@/stores/auth'
import { useDialogStore } from '@/stores/dialog'
import { useSnackbarStore } from '@/stores/snackbar'

withDefaults(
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

function coverUrl(book: BookSummaryDto): string | null {
  return book.has_cover ? api.coverUrl(book.id, book.updated_at) : null
}

function progressPct(book: BookSummaryDto): number | null {
  if (!hasBookProgress(book.progress)) return null
  return Math.min(100, Math.max(0, Math.round(book.progress!.progress_percent)))
}

function authorText(book: BookSummaryDto): string {
  return book.metadata.authors.join(', ') || t('catalog.unknownAuthor')
}

function primaryRoute(book: BookSummaryDto) {
  if (!book.is_missing) {
    return playRoute({ scope: 'local', domain: 'book', id: book.id })
  }
  return itemRoute({ scope: 'local', domain: 'book', id: book.id })
}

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

<template>
  <!-- Legado-MD3 Dense Bookshelf List Mode (7–8 books per mobile screen) -->
  <div
    v-if="viewMode === 'list'"
    class="divide-y divide-border/35 overflow-hidden rounded-xl bg-card ring-1 ring-border/45"
  >
    <div
      v-for="book in books"
      :key="book.id"
      class="group relative flex items-center gap-3 px-2.5 py-2 transition-colors hover:bg-muted/60 sm:px-3.5 sm:py-2.5"
    >
      <!-- Compact 44x60 Hardcover Thumbnail -->
      <RouterLink
        :to="primaryRoute(book)"
        class="relative h-[60px] w-11 shrink-0 overflow-hidden rounded-md bg-muted shadow-xs ring-1 ring-black/10"
      >
        <MediaCoverImage
          :src="coverUrl(book)"
          :alt="book.metadata.title"
          aspect-class="h-full w-full"
          rounded="rounded-md"
          cover-style="plain"
          :fallback-icon="LuBookOpen"
          fallback-icon-class="size-4 text-muted-foreground/50"
        />
        <div
          class="pointer-events-none absolute inset-y-0 left-0 w-1 bg-gradient-to-r from-black/20 to-transparent"
        />
      </RouterLink>

      <!-- 3-Line Dense Metadata Column -->
      <RouterLink
        :to="primaryRoute(book)"
        class="flex min-w-0 flex-1 flex-col gap-0.5 outline-none"
      >
        <div class="flex items-center gap-1.5">
          <h3
            class="min-w-0 flex-1 truncate text-[13.5px] font-semibold leading-snug text-foreground group-hover:text-primary sm:text-sm"
          >
            {{ book.metadata.title }}
          </h3>
          <LuHeart
            v-if="book.is_favorite"
            class="size-3 shrink-0 fill-current text-rose-500"
            aria-hidden="true"
          />
          <span
            v-if="progressPct(book) != null"
            class="shrink-0 rounded-full px-1.5 py-0.5 text-[10px] font-semibold leading-none tabular-nums"
            :class="
              progressPct(book)! >= 99
                ? 'bg-emerald-500/15 text-emerald-600 dark:text-emerald-400'
                : 'bg-primary/12 text-primary'
            "
          >
            {{ progressPct(book) }}%
          </span>
          <span
            v-else
            class="shrink-0 rounded bg-muted px-1.5 py-0.5 font-mono text-[9.5px] font-medium uppercase leading-none text-muted-foreground"
          >
            {{ book.format }}
          </span>
        </div>

        <p class="truncate text-[11.5px] text-muted-foreground">
          {{ [authorText(book), book.library_name || book.metadata.publisher].filter(Boolean).join(' · ') }}
        </p>

        <div class="mt-0.5 flex items-center gap-2">
          <p
            v-if="book.online_tracking?.last_chapter"
            class="min-w-0 flex-1 truncate text-[11px] text-muted-foreground/85"
          >
            {{ book.online_tracking.last_chapter }}
          </p>
          <p
            v-else-if="book.metadata.description"
            class="min-w-0 flex-1 truncate text-[11px] text-muted-foreground/80"
          >
            {{ book.metadata.description }}
          </p>
          <div
            v-if="progressPct(book) != null && progressPct(book)! > 0 && progressPct(book)! < 100"
            class="h-1 w-16 shrink-0 overflow-hidden rounded-full bg-muted"
          >
            <div
              class="h-full rounded-full bg-primary"
              :style="{ width: `${progressPct(book)}%` }"
            />
          </div>
        </div>
      </RouterLink>

      <!-- Compact Overflow Menu -->
      <div class="shrink-0" @click.stop>
        <DropdownMenu>
          <DropdownMenuTrigger as-child>
            <Button variant="ghost" size="icon-sm" class="size-7 text-muted-foreground">
              <LuMoreVertical class="size-3.5" aria-hidden="true" />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" side="bottom">
            <DropdownMenuItem
              v-if="!book.is_missing"
              :to="playRoute({ scope: 'local', domain: 'book', id: book.id })"
            >
              <LuBookOpen class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
              <span class="flex-1 truncate">
                {{ hasBookProgress(book.progress) ? t('catalog.continueReading') : t('catalog.startReading') }}
              </span>
            </DropdownMenuItem>
            <DropdownMenuItem :to="itemRoute({ scope: 'local', domain: 'book', id: book.id })">
              <LuBookOpen class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
              <span class="flex-1 truncate">{{ t('catalog.openDetail') }}</span>
            </DropdownMenuItem>
            <DropdownMenuItem variant="destructive" @select="handleUnbindBookFromCard(book)">
              <LuX class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
              <span class="flex-1 truncate">{{ globalT('pool.unbindBtn') }}</span>
            </DropdownMenuItem>
            <DropdownMenuItem
              v-if="authStore.isAdmin"
              variant="destructive"
              @select="handleDeleteBookFromCard(book)"
            >
              <LuTrash2 class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
              <span class="flex-1 truncate">{{ t('detail.deleteBook') }}</span>
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      </div>
    </div>
  </div>

  <!-- Legado-MD3 High-Density Compact Cover Grid (3–7 cols) -->
  <div
    v-else
    class="grid grid-cols-3 gap-2 sm:grid-cols-4 sm:gap-2.5 md:grid-cols-5 lg:grid-cols-6 xl:grid-cols-7"
  >
    <article
      v-for="book in books"
      :key="book.id"
      class="group relative flex flex-col gap-1"
    >
      <div
        class="relative aspect-[2/3] w-full overflow-hidden rounded-lg bg-muted shadow-xs ring-1 ring-black/10 transition-shadow duration-200 group-hover:shadow-md"
      >
        <RouterLink :to="itemRoute({ scope: 'local', domain: 'book', id: book.id })" class="block h-full w-full">
          <MediaCoverImage
            :src="coverUrl(book)"
            :alt="book.metadata.title"
            aspect-class="aspect-[2/3]"
            rounded="rounded-lg"
            cover-style="plain"
            :fallback-icon="LuBookOpen"
            class="transition-transform duration-300 group-hover:scale-[1.03]"
          >
            <div
              class="pointer-events-none absolute inset-y-0 left-0 w-1.5 bg-gradient-to-r from-black/20 to-transparent"
            />
            <span
              class="pointer-events-none absolute top-1 left-1 rounded bg-black/60 px-1 py-0.5 font-mono text-[9px] font-semibold uppercase leading-none text-white backdrop-blur-xs"
            >
              {{ book.format }}
            </span>
            <span
              v-if="progressPct(book) != null"
              class="pointer-events-none absolute top-1 right-1 rounded px-1 py-0.5 text-[9.5px] font-semibold leading-none tabular-nums backdrop-blur-xs"
              :class="
                progressPct(book)! >= 99
                  ? 'bg-emerald-600/85 text-white'
                  : 'bg-primary/90 text-primary-foreground'
              "
            >
              {{ progressPct(book) }}%
            </span>
            <div
              v-if="progressPct(book) != null && progressPct(book)! > 0"
              class="pointer-events-none absolute right-0 bottom-0 left-0 h-[3px] bg-black/35"
            >
              <div
                class="h-full bg-primary"
                :style="{ width: `${progressPct(book)}%` }"
              />
            </div>
          </MediaCoverImage>
        </RouterLink>

        <!-- Compact Corner Overflow Menu -->
        <div
          class="absolute right-1 bottom-1.5 opacity-90 sm:opacity-0 sm:transition-opacity sm:group-hover:opacity-100"
          @click.stop
        >
          <DropdownMenu>
            <DropdownMenuTrigger as-child>
              <button
                type="button"
                class="inline-flex size-6 cursor-pointer items-center justify-center rounded-full bg-black/60 text-white backdrop-blur-xs transition-colors hover:bg-black/80"
              >
                <LuMoreVertical class="size-3.5" aria-hidden="true" />
              </button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" side="bottom">
              <DropdownMenuItem
                v-if="!book.is_missing"
                :to="playRoute({ scope: 'local', domain: 'book', id: book.id })"
              >
                <LuBookOpen class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                <span class="flex-1 truncate">
                  {{ hasBookProgress(book.progress) ? t('catalog.continueReading') : t('catalog.startReading') }}
                </span>
              </DropdownMenuItem>
              <DropdownMenuItem :to="itemRoute({ scope: 'local', domain: 'book', id: book.id })">
                <LuBookOpen class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                <span class="flex-1 truncate">{{ t('catalog.openDetail') }}</span>
              </DropdownMenuItem>
              <DropdownMenuItem variant="destructive" @select="handleUnbindBookFromCard(book)">
                <LuX class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                <span class="flex-1 truncate">{{ globalT('pool.unbindBtn') }}</span>
              </DropdownMenuItem>
              <DropdownMenuItem
                v-if="authStore.isAdmin"
                variant="destructive"
                @select="handleDeleteBookFromCard(book)"
              >
                <LuTrash2 class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                <span class="flex-1 truncate">{{ t('detail.deleteBook') }}</span>
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      </div>

      <RouterLink
        :to="itemRoute({ scope: 'local', domain: 'book', id: book.id })"
        class="min-w-0 px-0.5 outline-none"
      >
        <p class="line-clamp-2 text-[12px] font-medium leading-tight text-foreground group-hover:text-primary sm:text-[12.5px]">
          {{ book.metadata.title }}
        </p>
        <p class="mt-0.5 truncate text-[10.5px] text-muted-foreground">
          {{ authorText(book) }}
        </p>
      </RouterLink>
    </article>
  </div>
</template>
