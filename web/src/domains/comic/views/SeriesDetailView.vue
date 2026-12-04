<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n as useGlobalI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import {
  LuBookOpen,
  LuCheckCheck,
  LuCloud,
  LuImage,
  LuPencil,
  LuPlay,
  LuRefreshCw,
  LuTrash2,
  LuUpload,
  LuX,
} from 'vue-icons-plus/lu'
import { comicInteractionsApi, type InteractionTargetScope } from '@/api/interactions'
import { MediaDetailTemplate } from '@/components/domain'
import { CommentsPanel, type PluginCommentsLoader } from '@/components/interactions'
import {
  DropdownMenuItem,
} from '@/components/ui'
import { navigateBackOrFallback } from '@/composables/useBrowseSessionCache'
import { withAuthUrl } from '@/domains/comic/api'
import ChapterMetadataModal from '@/domains/comic/components/ChapterMetadataModal.vue'
import ComicSeriesChaptersSection from '@/domains/comic/components/ComicSeriesChaptersSection.vue'
import SeriesMetadataModal from '@/domains/comic/components/SeriesMetadataModal.vue'
import { useComicSeriesDetail } from '@/domains/comic/composables/useComicSeriesDetail'
import { useComicI18n as useI18n } from '@/domains/comic/i18n'
import { libraryRoute } from '@/sources'
import { useAuthStore } from '@/stores/auth'

const { t } = useI18n()
const { t: globalT } = useGlobalI18n()
const router = useRouter()
const auth = useAuthStore()

function handleBack(): void {
  navigateBackOrFallback(router, libraryRoute('comic'))
}

const coverInputRef = ref<HTMLInputElement | null>(null)
const chapterUploadRef = ref<HTMLInputElement | null>(null)

const {
  detail,
  loading,
  loadError,
  editSeriesOpen,
  editingChapter,
  refreshingTrackedToc,
  cachingSeries,
  cachingChapterIds,
  isManagedSeries,
  isTrackedSeries,
  trackedCacheStats,
  heroSubtitle,
  overallProgressPercent,
  allCompleted,
  primaryActionLabel,
  detailTags,
  detailSpecs,
  loadDetail,
  refreshPage,
  primaryReadAction,
  openChapter,
  onSeriesMetadataSaved,
  toggleChapterRead,
  handleMarkPreviousRead,
  handleMarkSeriesRead,
  handleMarkVolumeRead,
  onPickCover,
  onUploadChaptersToSeries,
  handleDeleteSeries,
  handleDeleteChapter,
  handleRefreshTrackedToc,
  handleCacheAllChapters,
  handleUnbindSeries,
  handleCacheChapter,
} = useComicSeriesDetail()

const comicDetailInteraction = computed(() => {
  const d = detail.value
  const s = d?.series
  if (!d || !s) return null
  const tracked = d.online_tracking
  if (tracked?.source_id && tracked.comic_url) {
    return {
      scope: 'online' as InteractionTargetScope,
      targetKey: `${tracked.source_id}::${tracked.comic_url}`,
      pluginLoader: (({ page, sort, signal }) =>
        comicInteractionsApi.fetchOnlineComments(
          {
            source_id: tracked.source_id,
            detail_url: tracked.comic_url,
            page,
            sort,
          },
          { signal },
        )) as PluginCommentsLoader,
    }
  }
  return {
    scope: 'local' as InteractionTargetScope,
    targetKey: s.id,
    pluginLoader: null as PluginCommentsLoader | null,
  }
})
</script>

<template><div class="px-4 py-6 sm:px-6 md:px-8">
    <input
      v-if="auth.isAdmin && isManagedSeries"
      ref="chapterUploadRef"
      type="file"
      multiple
      accept=".cbz,.zip,.epub"
      class="hidden"
      @change="onUploadChaptersToSeries"
    /><input
      v-if="auth.isAdmin"
      ref="coverInputRef"
      type="file"
      accept="image/*"
      class="hidden"
      @change="onPickCover"
    /><MediaDetailTemplate
      :title="detail?.series.title || ''"
      :subtitle="heroSubtitle"
      :cover="detail?.cover_url ? withAuthUrl(detail.cover_url) : null"
      aspect="poster"
      cover-style="book"
      :fallback-icon="LuBookOpen"
      :show-back="true"
      :back-label="t('series.backToLibrary')"
      :progress-percent="overallProgressPercent"
      :progress-label="
        detail
          ? t('series.progressChapters', {
              done: detail.completed_chapters,
              total: detail.series.chapter_count,
            })
          : ''
      "
      :primary-action-label="primaryActionLabel"
      :primary-action-icon="LuPlay"
      :primary-action-disabled="!detail || detail.chapters.length === 0"
      :description="detail?.series.summary || null"
      :tags="detailTags"
      :specs="detailSpecs"
      :specs-title="t('series.specsTitle')"
      :loading="loading && !detail"
      :error="loadError"
      @back="handleBack"
      @primary-action="primaryReadAction"
      @retry="loadDetail"
    >
      <template v-if="detail && isTrackedSeries" #hero-meta>
        <div class="mt-1 flex flex-wrap items-center gap-2">
          <span
            class="text-xs font-medium inline-flex items-center gap-1.5 rounded-full bg-secondary px-2.5 py-0.5 text-secondary-foreground"
          >
            <LuCloud class="h-3.5 w-3.5 shrink-0" aria-hidden="true" /><span>
              {{
                t('online.trackedBadgeStatus', {
                  cached: trackedCacheStats.cached,
                  total: trackedCacheStats.total,
                })
              }}
            </span>
          </span>
        </div>
      </template><template v-if="detail" #overflow-menu="{ close }">
        <template v-if="isTrackedSeries">
          <DropdownMenuItem :disabled="refreshingTrackedToc" @select="
              close();
              handleRefreshTrackedToc()
            "><component :is="LuRefreshCw" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ 
              refreshingTrackedToc ? t('online.refreshingTrackedToc') : t('online.refreshTrackedToc')
             }}</span></DropdownMenuItem><DropdownMenuItem v-if="trackedCacheStats.uncached > 0" :disabled="cachingSeries" @select="
              close();
              handleCacheAllChapters()
            "><component :is="LuCloud" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ cachingSeries ? t('online.cachingAllChapters') : t('online.cacheAllChapters') }}</span></DropdownMenuItem>
        </template><DropdownMenuItem v-if="auth.isAdmin && isManagedSeries" @select="
            close();
            chapterUploadRef?.click()
          "><component :is="LuUpload" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('series.uploadToSeries') }}</span></DropdownMenuItem><DropdownMenuItem @select="
            close();
            handleMarkSeriesRead(!allCompleted)
          "><component :is="LuCheckCheck" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ allCompleted ? t('series.markAllUnread') : t('series.markAllRead') }}</span></DropdownMenuItem><DropdownMenuItem v-if="auth.isAdmin" @select="
            close();
            editSeriesOpen = true
          "><component :is="LuPencil" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('series.editMetadata') }}</span></DropdownMenuItem><DropdownMenuItem v-if="auth.isAdmin" @select="
            close();
            coverInputRef?.click()
          "><component :is="LuImage" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('series.changeCover') }}</span></DropdownMenuItem><DropdownMenuItem @select="
            close();
            refreshPage()
          "><component :is="LuRefreshCw" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ globalT('common.refresh') }}</span></DropdownMenuItem>
      </template><template v-if="detail" #overflow-danger="{ close }">
        <DropdownMenuItem variant="destructive" @select="
            close();
            handleUnbindSeries()
          "><component :is="LuX" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ globalT('pool.unbindBtn') }}</span></DropdownMenuItem><DropdownMenuItem variant="destructive" v-if="auth.isAdmin" @select="
            close();
            handleDeleteSeries()
          "><component :is="LuTrash2" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('series.deleteSeries') }}</span></DropdownMenuItem>
      </template><ComicSeriesChaptersSection
        v-if="detail"
        :detail="detail"
        :is-admin="auth.isAdmin"
        :caching-chapter-ids="cachingChapterIds"
        @open-chapter="openChapter"
        @cache-chapter="handleCacheChapter"
        @toggle-chapter-read="toggleChapterRead"
        @mark-prev-read="handleMarkPreviousRead"
        @mark-volume-read="handleMarkVolumeRead"
        @edit-chapter="editingChapter = $event"
        @delete-chapter="handleDeleteChapter"
      /><section v-if="comicDetailInteraction" class="mt-8 border-t border-border/60 pt-6">
        <CommentsPanel
          media-kind="comic"
          :target-scope="comicDetailInteraction.scope"
          :target-key="comicDetailInteraction.targetKey"
          :plugin-loader="comicDetailInteraction.pluginLoader"
        />
      </section>
    </MediaDetailTemplate><SeriesMetadataModal
      :open="editSeriesOpen"
      :series="detail?.series ?? null"
      @close="editSeriesOpen = false"
      @saved="onSeriesMetadataSaved"
    /><ChapterMetadataModal
      :open="Boolean(editingChapter)"
      :chapter="editingChapter"
      @close="editingChapter = null"
      @saved="loadDetail"
    />
  </div></template>
