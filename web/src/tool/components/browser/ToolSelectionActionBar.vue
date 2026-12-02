<script setup lang="ts">
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuColumns3,
  LuMoreHorizontal,
  LuFileSignature,
  LuFilm,
  LuLayers,
  LuMusic,
  LuPackageCheck,
  LuPencil,
  LuSearchCheck,
  LuSlidersHorizontal,
  LuSparkles,
  LuTrash2,
  LuX,
} from 'vue-icons-plus/lu'
import type { MediaFileEntry } from '../../types'

const props = defineProps<{
  selectedCount: number
  isFolderManagerMode: boolean
  folderSelectionSummary: string
  checkedFiles: MediaFileEntry[]
  unorganizedCheckedFiles: MediaFileEntry[]
  selectedBookEntries: MediaFileEntry[]
  selectedComicEntries: MediaFileEntry[]
  selectedMusicEntries: MediaFileEntry[]
  selectedVideoEntries: MediaFileEntry[]
  selectedRawPaths: string[]
  selectedFolderCount: number
  checkedSelectionKeys: string[]
  lastScrapeSummary: string
}>()

const emit = defineEmits<{
  clearSelection: []
  quickScrapeSelection: []
  configureScrapeSelection: []
  openScrapeWorkbench: [entries: MediaFileEntry[]]
  openBatchMetadata: []
  openRename: [entries: MediaFileEntry[]]
  openDryRun: []
  openBookNormalizeEpub: [entries: MediaFileEntry[]]
  openComicSeriesTools: []
  openMusicToolbox: [entries: MediaFileEntry[]]
  openVideoToolbox: [entries: MediaFileEntry[]]
  requestDeleteFiles: [paths: string[], deleteCompanions: boolean]
}>()

const { t } = useI18n()

const deleteLabel = computed(() => {
  if (props.isFolderManagerMode) {
    return props.selectedFolderCount > 0
      ? t('tool.selectionBar.deleteSelectedCount', { count: props.selectedRawPaths.length })
      : t('tool.selectionBar.deleteFilesCount', { count: props.selectedRawPaths.length })
  }
  return t('tool.selectionBar.delete')
})

const organizeLabel = computed(() => {
  if (
    props.unorganizedCheckedFiles.length > 0 &&
    props.unorganizedCheckedFiles.length < props.checkedFiles.length
  ) {
    return t('tool.selectionBar.organizeCount', { count: props.unorganizedCheckedFiles.length })
  }
  return t('tool.selectionBar.organize')
})

function triggerDelete(): void {
  if (props.isFolderManagerMode) {
    emit('requestDeleteFiles', props.selectedRawPaths, false)
  } else {
    emit('requestDeleteFiles', props.checkedSelectionKeys, true)
  }
}
</script>

<template><Teleport to="body">
    <Transition name="md-bar-up">
      <div
        v-if="selectedCount > 0"
        class="fixed bottom-[calc(5.75rem+env(safe-area-inset-bottom,0px))] left-1/2 z-40 flex max-w-[94vw] -translate-x-1/2 flex-nowrap items-center gap-1.5 rounded-full bg-muted py-1.5 pr-2.5 pl-2 shadow-lg sm:bottom-5"
      >
        <Button variant="ghost" size="icon-sm" :title="t('tool.selectionBar.clearSelect')" :aria-label="t('tool.selectionBar.clearSelect')" @click="emit('clearSelection')"><component :is="LuX" class="size-4" aria-hidden="true" /></Button><span class="text-xs font-medium truncate pr-1 whitespace-nowrap text-foreground">
          {{
            isFolderManagerMode
              ? folderSelectionSummary
              : t('tool.batch.selectedCount', { count: selectedCount })
          }}
        </span><div class="mx-0.5 h-5 w-px shrink-0 bg-border" /><!-- Primary Actions (2-3 buttons max + Overflow MdMenu so bar NEVER wraps) --><template v-if="checkedFiles.length > 0">
          <Button :title="t('tool.selectionBar.quickScrapeTitle', { summary: lastScrapeSummary })" @click="emit('quickScrapeSelection')" class="shrink-0 whitespace-nowrap"><component :is="LuSparkles" class="size-4 shrink-0" aria-hidden="true" />{{
              isFolderManagerMode
                ? t('tool.selectionBar.quickScrapeCount', { count: checkedFiles.length })
                : t('tool.selectionBar.quickScrape')
            }}</Button><Button variant="secondary" :title="t('tool.selectionBar.workbenchTitle')" @click="emit('openScrapeWorkbench', checkedFiles)" class="hidden shrink-0 whitespace-nowrap sm:inline-flex"><component :is="LuColumns3" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.selectionBar.workbenchBtn') }}</Button><Button variant="outline" v-if="unorganizedCheckedFiles.length > 0" :title="
              unorganizedCheckedFiles.length < checkedFiles.length
                ? t('tool.selectionBar.organizePartialTitle', {
                    skipped: checkedFiles.length - unorganizedCheckedFiles.length,
                  })
                : t('tool.selectionBar.organizeTitle')
            " @click="emit('openRename', checkedFiles)" class="hidden shrink-0 whitespace-nowrap md:inline-flex"><component :is="LuFileSignature" class="size-4 shrink-0" aria-hidden="true" />{{ organizeLabel }}</Button><DropdownMenu><DropdownMenuTrigger as-child><Button variant="secondary" class="shrink-0 whitespace-nowrap"><component :is="LuMoreHorizontal" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.common.more') }}</Button></DropdownMenuTrigger><DropdownMenuContent align="end" side="top"><DropdownMenuItem @select="emit('openScrapeWorkbench', checkedFiles)" class="sm:hidden"><component :is="LuColumns3" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('tool.selectionBar.workbench') }}</span></DropdownMenuItem><DropdownMenuItem @select="emit('configureScrapeSelection')"><component :is="LuSlidersHorizontal" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('tool.selectionBar.configureStrategy') }}</span></DropdownMenuItem><DropdownMenuItem @select="emit('openBatchMetadata')"><component :is="LuPencil" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('tool.selectionBar.batchEdit') }}</span></DropdownMenuItem><DropdownMenuItem :disabled="unorganizedCheckedFiles.length === 0" @select="emit('openRename', checkedFiles)"><component :is="LuFileSignature" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ organizeLabel }}</span></DropdownMenuItem><DropdownMenuItem v-if="!isFolderManagerMode" @select="emit('openDryRun')"><component :is="LuSearchCheck" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('tool.selectionBar.dryRun') }}</span></DropdownMenuItem><DropdownMenuItem v-if="selectedBookEntries.length > 0" @select="emit('openBookNormalizeEpub', selectedBookEntries)"><component :is="LuPackageCheck" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('tool.selectionBar.normalizeEpub') }}</span></DropdownMenuItem><DropdownMenuItem v-if="selectedComicEntries.length > 0" @select="emit('openComicSeriesTools')"><component :is="LuLayers" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('tool.selectionBar.comicTools') }}</span></DropdownMenuItem><DropdownMenuItem v-if="selectedMusicEntries.length > 0" @select="emit('openMusicToolbox', selectedMusicEntries)"><component :is="LuMusic" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('tool.selectionBar.musicTools') }}</span></DropdownMenuItem><DropdownMenuItem v-if="selectedVideoEntries.length > 0" @select="emit('openVideoToolbox', selectedVideoEntries)"><component :is="LuFilm" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ t('tool.selectionBar.videoTools') }}</span></DropdownMenuItem><DropdownMenuItem variant="destructive" @select="triggerDelete"><component :is="LuTrash2" class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" /><span class="flex-1 truncate">{{ deleteLabel }}</span></DropdownMenuItem></DropdownMenuContent></DropdownMenu>
        </template><!-- Non-media raw files / empty folders selected --><Button variant="destructive" v-else @click="triggerDelete" class="shrink-0 whitespace-nowrap"><component :is="LuTrash2" class="size-4 shrink-0" aria-hidden="true" />{{ deleteLabel }}</Button>
      </div>
    </Transition>
  </Teleport></template>
