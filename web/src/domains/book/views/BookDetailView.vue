<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import { RouterLink, useRoute } from 'vue-router'
import {
  LuBookOpen,
  LuCloud,
  LuDownload,
  LuFileCheck,
  LuImage,
  LuPencil,
  LuRefreshCw,
  LuRepeat,
  LuSparkles,
  LuTrash2,
  LuUploadCloud,
  LuX,
} from 'vue-icons-plus/lu'
import { bookInteractionsApi, type InteractionTargetScope } from '@/api/interactions'
import {
  MediaDetailTemplate,
  type MediaDetailSpec,
  type MediaDetailTag,
} from '@/components/domain'
import { CommentsPanel, type PluginCommentsLoader } from '@/components/interactions'
import MediaScrapeModal from '@/components/scraper/MediaScrapeModal.vue'
import {
  DropdownMenuItem,
} from '@/components/ui'
import { api } from '@/domains/book/api'
import BookDetailSections from '@/domains/book/components/BookDetailSections.vue'
import BookMetadataModal from '@/domains/book/components/BookMetadataModal.vue'
import BookSourceSwitchDialog from '@/domains/book/components/BookSourceSwitchDialog.vue'
import OnlineDownloadModal from '@/domains/book/components/OnlineDownloadModal.vue'
import { useBookDetailActions } from '@/domains/book/composables/useBookDetailActions'
import { usePushMediaToSync } from '@/composables/usePushMediaToSync'
import { useBookI18n as useI18n } from '@/domains/book/i18n'
import {
  formatProgressPercentValue,
  hasBookProgress,
  normalizeBookProgressPercent,
} from '@/domains/book/utils/bookVm'
import { libraryRoute, playRoute } from '@/sources'
import { useAuthStore } from '@/stores/auth'
import { useThemeStore } from '@/stores/theme'
import { formatBytes } from '@/utils/format'

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
const route = useRoute()
const authStore = useAuthStore()
const themeStore = useThemeStore()
const {
  showPushAction,
  canPushMedia,
  pushMenuLabel,
  isPushing: isPushingSync,
  pushMedia: pushMediaToSync,
} = usePushMediaToSync()

const coverInputRef = ref<HTMLInputElement | null>(null)

const {
  book,
  toc,
  bookmarks,
  loading,
  loadError,
  trackedSourceName,
  refreshingToc,
  syncingEpub,
  deletingBook,
  unbindingBook,
  deletingBookmarkIds,
  editModalOpen,
  switchSourceOpen,
  switchingSourceKey,
  onlineDownloadTarget,
  onlineDownloadJobId,
  trackedDownloadJob,
  onlineDownloadsStore,
  loadDetail,
  goBack,
  triggerFileDownload,
  handleMetadataSaved,
  onCoverChange,
  handleRefreshTrackedToc,
  handleSyncTrackedEpub,
  handleSwitchTrackedSource,
  openTrackedBatchDownload,
  closeTrackedDownloadModal,
  handleUnbindBook,
  handleDeleteBook,
  deleteBookmark,
  openTocTargetInReader,
  openBookmarkInReader,
} = useBookDetailActions()

const hasProgress = computed(() => hasBookProgress(book.value?.progress))

const progressPercent = computed<number | null>(() =>
  normalizeBookProgressPercent(book.value?.progress),
)

const progressLabel = computed(() =>
  progressPercent.value !== null
    ? t('catalog.progressLabel', { percent: formatProgressPercentValue(progressPercent.value) })
    : '',
)

const formattedLanguage = computed(() => {
  const raw = book.value?.metadata.language
  if (!raw) return null
  try {
    const dn = new Intl.DisplayNames([themeStore.locale], { type: 'language' })
    return dn.of(raw) || raw
  } catch {
    return raw
  }
})

const detailTags = computed<MediaDetailTag[]>(() =>
  (book.value?.metadata.tags ?? []).map((tg) => ({
    label: `#${tg}`,
    value: tg,
    to: libraryRoute('book', { tag: tg }),
  })),
)

const detailSpecs = computed<MediaDetailSpec[]>(() => {
  const b = book.value
  if (!b) return []
  const items: MediaDetailSpec[] = [
    { label: t('detail.library'), value: b.library_name || '—' },
    {
      label: t('detail.sourceMode'),
      value: b.is_managed ? t('catalog.managedBadge') : t('catalog.mountedBadge'),
    },
    { label: t('detail.format'), value: b.format.toUpperCase(), mono: true },
    { label: t('detail.fileSize'), value: formatBytes(b.file_size) },
  ]
  if (b.online_tracking) {
    if (trackedSourceName.value) {
      items.push({ label: t('online.sourceLabel'), value: trackedSourceName.value })
    }
    items.push({
      label: t('reader.toc'),
      value: t('online.trackedBadgeStatus', {
        cached: b.online_tracking.cached_chapters,
        total: b.online_tracking.total_chapters || '?',
      }),
    })
  }
  if (b.metadata.page_count) {
    items.push({
      label: t('detail.structure'),
      value: t('detail.pages', { count: b.metadata.page_count }),
    })
  } else if (b.metadata.chapter_count) {
    items.push({
      label: t('detail.structure'),
      value: t('detail.chapters', { count: b.metadata.chapter_count }),
    })
  }
  if (formattedLanguage.value) {
    items.push({ label: t('detail.language'), value: formattedLanguage.value })
  }
  if (b.metadata.series) {
    const idxSuffix =
      b.metadata.series_index !== null && b.metadata.series_index !== undefined
        ? ` #${b.metadata.series_index}`
        : ''
    items.push({ label: t('detail.series'), value: `${b.metadata.series}${idxSuffix}` })
  }
  if (b.metadata.rating !== null && b.metadata.rating !== undefined) {
    items.push({ label: t('detail.rating'), value: `★ ${b.metadata.rating.toFixed(1)}` })
  }
  if (b.metadata.publisher) {
    items.push({ label: t('detail.publisher'), value: b.metadata.publisher })
  }
  if (b.metadata.published_at) {
    items.push({ label: t('detail.publishedAt'), value: b.metadata.published_at })
  }
  if (b.metadata.isbn) {
    items.push({ label: t('detail.isbn'), value: b.metadata.isbn, mono: true })
  }
  return items
})

const readRoute = computed(() =>
  book.value ? playRoute({ scope: 'local', domain: 'book', id: book.value.id }) : undefined,
)

const scrapeModalOpen = ref(false)

const bookCoverUrl = computed(() =>
  book.value?.has_cover ? api.coverUrl(book.value.id, book.value.updated_at) : null,
)

const bookDetailInteraction = computed(() => {
  const b = book.value
  if (!b) return null
  const tracked = b.online_tracking
  if (tracked?.source_id && tracked.book_url) {
    return {
      scope: 'online' as InteractionTargetScope,
      targetKey: `${tracked.source_id}::${tracked.book_url}`,
      pluginLoader: (({ page, sort, signal }) =>
        bookInteractionsApi.fetchOnlineComments(
          {
            source_id: tracked.source_id,
            detail_url: tracked.book_url,
            page,
            sort,
          },
          { signal },
        )) as PluginCommentsLoader,
    }
  }
  return {
    scope: 'local' as InteractionTargetScope,
    targetKey: b.id,
    pluginLoader: null as PluginCommentsLoader | null,
  }
})
</script>

<template><div class="px-4 py-5 sm:px-6 sm:py-6">
    <MediaDetailTemplate
      :title="book?.metadata.title || ''"
      :cover="bookCoverUrl"
      aspect="poster"
      cover-style="book"
      :fallback-icon="LuBookOpen"
      :back-label="t('detail.back')"
      :progress-percent="progressPercent"
      :progress-label="progressLabel"
      :primary-action-label="hasProgress ? t('catalog.continueReading') : t('catalog.startReading')"
      :primary-action-icon="LuBookOpen"
      :primary-action-to="readRoute"
      :primary-action-disabled="Boolean(book?.is_missing)"
      :description="book?.metadata.description"
      :tags="detailTags"
      :specs="detailSpecs"
      :specs-title="t('detail.specifications')"
      :loading="loading"
      :error="loadError || (!loading && !book ? t('detail.notFound') : null)"
      :availability-warning="book?.is_missing ? t('catalog.missingBadge') : null"
      @back="goBack"
      @retry="loadDetail(String(route.params.id))"
    >
      <template #hero-meta>
        <div v-if="book" class="space-y-1">
          <p class="text-sm text-muted-foreground">
            <template v-if="book.metadata.authors.length > 0">
              <template v-for="(author, idx) in book.metadata.authors" :key="author">
                <RouterLink
                  :to="libraryRoute('book', { author })"
                  class="transition-colors duration-150 hover:text-primary hover:underline"
                >
                  {{ author }}
                </RouterLink><span v-if="idx < book.metadata.authors.length - 1">, </span>
              </template>
            </template><span v-else>{{ t('catalog.unknownAuthor') }}</span>
          </p><p class="text-xs font-medium flex flex-wrap items-center gap-x-2 gap-y-0.5 text-muted-foreground">
            <span class="font-mono uppercase">{{ book.format }}</span><template v-if="book.metadata.series">
              <span>·</span><span>
                {{ book.metadata.series
                }}<template
                  v-if="book.metadata.series_index !== null && book.metadata.series_index !== undefined"
                >
                  #{{ book.metadata.series_index }}
                </template>
              </span>
            </template><template v-if="book.metadata.rating !== null && book.metadata.rating !== undefined">
              <span>·</span><span>★ {{ book.metadata.rating.toFixed(1) }}</span>
            </template><template v-if="book.online_tracking">
              <span>·</span><span>
                {{
                  t('online.trackedBadgeStatus', {
                    cached: book.online_tracking.cached_chapters,
                    total: book.online_tracking.total_chapters || '?',
                  })
                }}
              </span><span
                v-if="book.online_tracking.epub_dirty"
                class="rounded-sm bg-muted px-1.5 py-0.5 text-[11px] font-medium text-foreground"
              >
                {{ t('online.epubDirtyBadge') }}
              </span>
            </template>
          </p>
        </div>
      </template><template v-if="book" #overflow-menu>
        <DropdownMenuItem
          v-if="showPushAction && !book.is_missing"
          :disabled="!canPushMedia || isPushingSync(`book:${book.id}`)"
          :title="!canPushMedia ? globalT('syncPush.adminOnlyHint') : undefined"
          @select="pushMediaToSync([{ kind: 'book', id: book.id }], `book:${book.id}`)"
        >
          <component :is="LuUploadCloud" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
          <span class="flex-1 truncate">{{ isPushingSync(`book:${book.id}`) ? globalT('syncPush.pushingBtn') : pushMenuLabel }}</span>
        </DropdownMenuItem>
        <DropdownMenuItem v-if="!book.is_missing" @select="triggerFileDownload"><component :is="LuDownload" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ book.online_tracking ? t('online.downloadEpub3') : t('catalog.download') }}</span></DropdownMenuItem><template v-if="book.online_tracking">
          <DropdownMenuItem :disabled="refreshingToc" @select="handleRefreshTrackedToc"><component :is="LuRefreshCw" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('online.refreshToc') }}</span></DropdownMenuItem><DropdownMenuItem v-if="book.online_tracking.epub_dirty" :disabled="syncingEpub" @select="handleSyncTrackedEpub"><component :is="LuFileCheck" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ syncingEpub ? t('online.syncingEpub') : t('online.syncEpub') }}</span></DropdownMenuItem><template v-if="authStore.isAdmin">
            <DropdownMenuItem @select="switchSourceOpen = true"><component :is="LuRepeat" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('online.switchSource') }}</span></DropdownMenuItem><DropdownMenuItem @select="openTrackedBatchDownload"><component :is="LuCloud" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('online.cacheChapters') }}</span></DropdownMenuItem>
          </template>
        </template><template v-if="authStore.isAdmin">
          <DropdownMenuItem @select="scrapeModalOpen = true"><component :is="LuSparkles" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ globalT('scraper.actionBtn') }}</span></DropdownMenuItem><DropdownMenuItem @select="editModalOpen = true"><component :is="LuPencil" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('detail.editMetadata') }}</span></DropdownMenuItem><DropdownMenuItem @select="coverInputRef?.click()"><component :is="LuImage" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('detail.replaceCover') }}</span></DropdownMenuItem>
        </template>
      </template><template v-if="book" #overflow-danger>
        <DropdownMenuItem variant="destructive" :disabled="unbindingBook" @select="handleUnbindBook"><component :is="LuX" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ globalT('pool.unbindBtn') }}</span></DropdownMenuItem><DropdownMenuItem variant="destructive" v-if="authStore.isAdmin" :disabled="deletingBook" @select="handleDeleteBook"><component :is="LuTrash2" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('detail.deleteBook') }}</span></DropdownMenuItem>
      </template><BookDetailSections
        v-if="book"
        :book-id="book.id"
        :toc="toc"
        :active-locator="book.progress?.locator"
        :bookmarks="bookmarks"
        :deleting-bookmark-ids="deletingBookmarkIds"
        @select-toc="openTocTargetInReader"
        @open-bookmark="openBookmarkInReader"
        @delete-bookmark="deleteBookmark"
      /><section v-if="bookDetailInteraction" class="mt-8 border-t border-border/60 pt-6">
        <CommentsPanel
          media-kind="book"
          :target-scope="bookDetailInteraction.scope"
          :target-key="bookDetailInteraction.targetKey"
          :plugin-loader="bookDetailInteraction.pluginLoader"
        />
      </section>
    </MediaDetailTemplate><input
      v-if="authStore.isAdmin"
      ref="coverInputRef"
      type="file"
      accept="image/*"
      class="hidden"
      @change="onCoverChange"
    /><MediaScrapeModal
      v-if="authStore.isAdmin && book"
      v-model:open="scrapeModalOpen"
      entity-kind="book"
      :entity-id="book.id"
      :initial-title="book.metadata.title"
      @applied="loadDetail(book.id)"
    /><BookMetadataModal
      :open="editModalOpen"
      :book="book"
      @close="editModalOpen = false"
      @saved="handleMetadataSaved"
    /><BookSourceSwitchDialog
      v-if="book?.online_tracking"
      :open="switchSourceOpen"
      :book-title="book.metadata.title"
      :current-source-id="book.online_tracking.source_id"
      :current-book-url="book.online_tracking.book_url"
      :switching-key="switchingSourceKey"
      show-clear-cache-option
      @close="switchSourceOpen = false"
      @select="handleSwitchTrackedSource"
    /><OnlineDownloadModal
      :open="onlineDownloadTarget !== null"
      :target="onlineDownloadTarget"
      :external-job="trackedDownloadJob"
      @close="closeTrackedDownloadModal"
      @job-updated="
        onlineDownloadJobId = $event.id;
        onlineDownloadsStore.trackJob($event)
      "
    />
  </div></template>
