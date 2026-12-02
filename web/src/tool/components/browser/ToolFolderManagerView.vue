<script setup lang="ts">
import {
  Button,
  Checkbox,
} from '@/components/ui'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuBookOpen,
  LuChevronRight,
  LuClapperboard,
  LuDisc3,
  LuFile,
  LuFileSignature,
  LuFileText,
  LuFolder,
  LuHardDrive,
  LuImage,
  LuLayers,
  LuTrash2,
} from 'vue-icons-plus/lu'
import { formatBytes } from '@/utils/format'
import type {
  DirectorySnapshot,
  FolderEntryDto,
  ManagedRootDto,
  MediaFileEntry,
  RawFileEntryDto,
} from '../../types'

const props = defineProps<{
  isMultiRootSummary: boolean
  domainRoots: ManagedRootDto[]
  rootFileCounts: Record<string, number>
  snapshot: DirectorySnapshot | null
  sortedFolders: FolderEntryDto[]
  sortedRawFiles: RawFileEntryDto[]
  mediaEntryMap: Map<string, MediaFileEntry>
  folderModeSelectablePaths: string[]
  allFolderItemsSelected: boolean
  selectedPaths: Set<string>
  inspectingPath: string | null
}>()

const emit = defineEmits<{
  selectRoot: [rootId: string, preferredViewMode?: 'flat' | 'folders']
  enterFolder: [relPath: string, switchToItems?: boolean]
  toggleSelectAllRaw: [paths: string[]]
  toggleSelectFile: [relPath: string, shiftKey?: boolean, orderedPaths?: string[]]
  inspectFile: [entry: MediaFileEntry]
  openRename: [entries?: MediaFileEntry[]]
  requestDeleteFiles: [paths: string[], deleteCompanions: boolean]
}>()

const { t } = useI18n()

const isEmptyFolder = computed(
  () => props.sortedFolders.length === 0 && props.sortedRawFiles.length === 0,
)

function isOrigBackupFile(fileName: string): boolean {
  return /\.orig(?:\.[^./]+)?\.epub$/i.test(fileName)
}

function rawFileCategory(
  raw: RawFileEntryDto,
): 'image' | 'sidecar' | 'book' | 'comic' | 'music' | 'video' | 'other' {
  const ext = raw.extension.toLowerCase()
  if (['jpg', 'jpeg', 'png', 'webp', 'gif', 'bmp', 'avif', 'svg'].includes(ext)) {
    return 'image'
  }
  if (['opf', 'nfo', 'xml', 'lrc', 'srt', 'ass', 'ssa', 'vtt', 'json', 'cue'].includes(ext)) {
    return 'sidecar'
  }
  if (raw.media_kind === 'book') return 'book'
  if (raw.media_kind === 'comic') return 'comic'
  if (raw.media_kind === 'music') return 'music'
  if (raw.media_kind === 'video') return 'video'
  return 'other'
}

function rawFileKindLabel(raw: RawFileEntryDto): string {
  const ext = raw.extension.toLowerCase()
  if (ext === 'epub' && isOrigBackupFile(raw.file_name)) return t('tool.folderView.kindOrigBackup')
  if (['opf', 'nfo', 'xml'].includes(ext)) return t('tool.folderView.kindMeta')
  if (['lrc', 'srt', 'ass', 'ssa', 'vtt'].includes(ext)) return t('tool.folderView.kindSubLyrics')
  if (['jpg', 'jpeg', 'png', 'webp', 'gif', 'bmp', 'avif', 'svg'].includes(ext)) {
    return t('tool.folderView.kindImage')
  }
  if (raw.is_media && raw.media_kind === 'book') return t('tool.domains.book')
  if (raw.is_media && raw.media_kind === 'comic') return t('tool.domains.comic')
  if (raw.is_media && raw.media_kind === 'music') return t('tool.folderView.kindAudio')
  if (raw.is_media && raw.media_kind === 'video') return t('tool.folderView.kindVideo')
  return t('tool.folderView.kindFile')
}

function handleRawFileRowClick(raw: RawFileEntryDto): void {
  const media = props.mediaEntryMap.get(raw.rel_path)
  if (media) {
    emit('inspectFile', media)
  }
}

function formatModifiedDate(unixSecs: number): string {
  if (!unixSecs) return '—'
  const d = new Date(unixSecs * 1000)
  const y = d.getFullYear()
  const m = String(d.getMonth() + 1).padStart(2, '0')
  const day = String(d.getDate()).padStart(2, '0')
  return `${y}-${m}-${day}`
}
</script>

<template><div class="space-y-3">
    <!-- Multi-root Summary --><div
      v-if="isMultiRootSummary"
      class="divide-y divide-border/35 overflow-hidden rounded-xl bg-card"
    >
      <div v-for="r in domainRoots" :key="`mount-dir-${r.id}`" @click="emit('selectRoot', r.id, 'folders')" class="flex w-full items-center gap-3 rounded-md px-3 py-2 text-left text-sm transition-colors"><div class="shrink-0"><div
            class="flex h-10 w-10 shrink-0 items-center justify-center rounded-md bg-primary text-primary-foreground"
          >
            <LuHardDrive class="h-4 w-4" aria-hidden="true" />
          </div></div><div class="min-w-0 flex-1"><p class="truncate font-medium text-foreground">{{ r.name }}</p><p class="truncate text-xs text-muted-foreground">{{ r.path }}</p></div><div class="shrink-0"><LuChevronRight class="h-4 w-4 shrink-0 text-muted-foreground" aria-hidden="true" /></div></div>
    </div><MdEmptyState
      v-else-if="isEmptyFolder"
      :icon="LuFolder"
      :title="t('tool.folderView.emptyTitle')"
      :description="
        snapshot && snapshot.parent_rel_path !== null
          ? t('tool.folderView.emptyDescSub')
          : t('tool.folderView.emptyDescRoot')
      "
      class="rounded-lg bg-card"
    /><div
      v-else
      class="overflow-hidden rounded-xl bg-card"
    >
      <!-- File Manager Table Header --><div
        class="text-xs font-medium flex items-center gap-3.5 bg-muted/60 px-4 py-2 text-muted-foreground"
      >
        <div class="flex w-5 shrink-0 items-center justify-center">
          <Checkbox v-if="folderModeSelectablePaths.length > 0" :model-value="allFolderItemsSelected" :aria-label="t('tool.actions.selectAll')" @change="emit('toggleSelectAllRaw', folderModeSelectablePaths)" />
        </div><div class="w-10 shrink-0" /><div class="min-w-0 flex-1">{{ t('tool.folderView.colName') }}</div><div class="hidden w-28 shrink-0 text-right md:block">{{ t('tool.folderView.colSize') }}</div><div class="hidden w-24 shrink-0 text-right xl:block">{{ t('tool.folderView.colModified') }}</div><div class="hidden w-32 shrink-0 text-right sm:block">{{ t('tool.folderView.colKind') }}</div><div class="w-24 shrink-0 text-right">{{ t('tool.folderView.colActions') }}</div>
      </div><div class="divide-y divide-border/35">
        <!-- Subfolder Rows (Non-Interactive Container + Sibling Checkbox, Trigger Button & Action Button) --><div
          v-for="folder in sortedFolders"
          :key="`fm-dir-${folder.rel_path}`"
          class="group flex w-full items-center gap-3.5 px-4 py-2.5 transition-colors duration-150"
          :class="selectedPaths.has(folder.rel_path) ? 'bg-primary/35' : 'hover:bg-muted/60'"
        >
          <div
            class="flex w-5 shrink-0 items-center justify-center"
            @click="
              emit('toggleSelectFile', folder.rel_path, $event.shiftKey, folderModeSelectablePaths)
            "
          >
            <Checkbox :model-value="selectedPaths.has(folder.rel_path)" :aria-label="folder.name" />
          </div><button
            type="button"
            class="flex min-w-0 flex-1 cursor-pointer items-center gap-3.5 rounded-md py-0.5 text-left outline-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-secondary"
            @click="emit('enterFolder', folder.rel_path, true)"
          >
            <div
              class="flex h-10 w-10 shrink-0 items-center justify-center rounded-md bg-primary text-primary-foreground"
            >
              <LuFolder class="h-4 w-4" aria-hidden="true" />
            </div><div class="min-w-0 flex-1">
              <div class="flex items-center gap-2">
                <span class="text-sm font-medium truncate text-foreground">
                  {{ folder.name }}
                </span><span
                  class="text-[11px] font-medium shrink-0 rounded-full bg-muted px-2 py-0.5 text-muted-foreground sm:hidden"
                >
                  {{ t('tool.folderView.folderBadge') }}
                </span>
              </div><div class="text-xs mt-0.5 text-muted-foreground md:hidden">
                <template v-if="folder.media_file_count > 0 || folder.child_dir_count > 0">
                  {{ t('tool.folderView.itemsCount', { count: folder.media_file_count }) }}
                  <template v-if="folder.child_dir_count > 0">
                    · {{ t('tool.folderView.subfoldersCount', { count: folder.child_dir_count }) }}
                  </template>
                </template><template v-else>{{ t('tool.folderView.emptyFolder') }}</template>
              </div>
            </div><div
              class="text-[11px] font-medium hidden w-28 shrink-0 text-right font-mono text-muted-foreground md:block"
            >
              <template v-if="folder.media_file_count > 0 || folder.child_dir_count > 0">
                <span>{{ t('tool.folderView.itemsCount', { count: folder.media_file_count }) }}</span><span v-if="folder.child_dir_count > 0" class="opacity-75">
                  {{ t('tool.folderView.dirsSlashCount', { count: folder.child_dir_count }) }}
                </span>
              </template><span v-else class="opacity-80">{{ t('tool.folderView.emptyFolder') }}</span>
            </div><div
              class="text-[11px] font-medium hidden w-24 shrink-0 text-right font-mono text-muted-foreground opacity-80 xl:block"
            >
              —
            </div><div class="hidden w-32 shrink-0 justify-end sm:flex">
              <span
                class="text-[11px] font-medium rounded-full bg-muted px-2 py-0.5 text-muted-foreground"
              >
                {{ t('tool.folderView.folderBadge') }}
              </span>
            </div>
          </button><div class="flex w-24 shrink-0 items-center justify-end gap-0.5 text-muted-foreground">
            <Button variant="ghost" size="icon-sm" :title="t('tool.folderView.deleteFolderTitle')" :aria-label="t('tool.folderView.deleteFolderTitle')" @click="emit('requestDeleteFiles', [folder.rel_path], false)" class="opacity-75 transition [@media(hover:hover)]:opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 focus-visible:opacity-100"><component :is="LuTrash2" class="size-4" aria-hidden="true" /></Button><LuChevronRight
              class="h-4 w-4 opacity-75 transition group-hover:translate-x-0.5 group-hover:opacity-100"
              aria-hidden="true"
            />
          </div>
        </div><!-- Raw File Rows in Current Folder (Non-Interactive Container + Sibling Controls) --><div
          v-for="raw in sortedRawFiles"
          :key="`fm-raw-${raw.rel_path}`"
          class="group flex items-center gap-3.5 px-4 py-2.5 transition-colors duration-150"
          :class="inspectingPath === raw.rel_path ? 'bg-secondary/75' : selectedPaths.has(raw.rel_path) ? 'bg-primary/35' : 'hover:bg-muted/60'"
        >
          <div
            class="flex w-5 shrink-0 items-center justify-center"
            @click="
              emit('toggleSelectFile', raw.rel_path, $event.shiftKey, folderModeSelectablePaths)
            "
          >
            <Checkbox :model-value="selectedPaths.has(raw.rel_path)" :aria-label="raw.file_name" />
          </div><component
            :is="mediaEntryMap.has(raw.rel_path) ? 'button' : 'div'"
            :type="mediaEntryMap.has(raw.rel_path) ? 'button' : undefined"
            class="flex min-w-0 flex-1 items-center gap-3.5 rounded-md py-0.5 text-left outline-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-secondary"
            :class="mediaEntryMap.has(raw.rel_path) ? ' cursor-pointer' : ''"
            @click="mediaEntryMap.has(raw.rel_path) ? handleRawFileRowClick(raw) : undefined"
          >
            <div
              class="flex h-10 w-10 shrink-0 items-center justify-center rounded-md bg-muted text-muted-foreground"
            >
              <LuImage v-if="rawFileCategory(raw) === 'image'" class="h-4 w-4 text-primary" aria-hidden="true" /><LuFileText
                v-else-if="rawFileCategory(raw) === 'sidecar'"
                class="h-4 w-4 text-warning"
                aria-hidden="true"
              /><LuBookOpen
                v-else-if="rawFileCategory(raw) === 'book'"
                class="h-4 w-4 text-primary"
                aria-hidden="true"
              /><LuLayers
                v-else-if="rawFileCategory(raw) === 'comic'"
                class="h-4 w-4 text-primary"
                aria-hidden="true"
              /><LuDisc3
                v-else-if="rawFileCategory(raw) === 'music'"
                class="h-4 w-4 text-primary"
                aria-hidden="true"
              /><LuClapperboard
                v-else-if="rawFileCategory(raw) === 'video'"
                class="h-4 w-4 text-primary"
                aria-hidden="true"
              /><LuFile v-else class="h-4 w-4 opacity-70" aria-hidden="true" />
            </div><div class="min-w-0 flex-1">
              <div class="flex items-center gap-2">
                <span class="text-sm truncate font-mono font-medium text-foreground">
                  {{ raw.file_name }}
                </span><span
                  v-if="raw.extension"
                  class="text-[11px] font-medium shrink-0 rounded-full bg-muted px-2 py-0.5 font-mono uppercase text-muted-foreground"
                >
                  {{ raw.extension }}
                </span>
              </div><div class="text-xs mt-0.5 flex items-center gap-2 text-muted-foreground md:hidden">
                <span class="font-mono">{{ formatBytes(raw.file_size) }}</span><span>·</span><span>{{ rawFileKindLabel(raw) }}</span>
              </div>
            </div><div class="text-[11px] font-medium hidden w-28 shrink-0 text-right font-mono text-muted-foreground md:block">
              {{ formatBytes(raw.file_size) }}
            </div><div class="text-[11px] font-medium hidden w-24 shrink-0 text-right font-mono text-muted-foreground opacity-80 xl:block">
              {{ formatModifiedDate(raw.modified_unix_secs) }}
            </div><div class="hidden w-32 shrink-0 items-center justify-end sm:flex">
              <span
                class="text-[11px] font-medium rounded-full px-2 py-0.5"
                :class="raw.is_media ? 'bg-primary/75 text-primary-foreground' : 'bg-muted text-muted-foreground'"
              >
                {{ rawFileKindLabel(raw) }}
              </span>
            </div>
          </component><div class="flex w-24 shrink-0 items-center justify-end gap-0.5">
            <Button variant="ghost" size="icon-sm" :title="t('tool.folderView.organizeMediaTitle')" v-if="
                mediaEntryMap.get(raw.rel_path) &&
                !mediaEntryMap.get(raw.rel_path)!.completeness.is_organized
              " :aria-label="t('tool.folderView.organizeMediaTitle')" @click="emit('openRename', [mediaEntryMap.get(raw.rel_path)!])"><component :is="LuFileSignature" class="size-4" aria-hidden="true" /></Button><Button variant="ghost" size="icon-sm" :title="t('tool.folderView.deleteRawFileTitle')" :aria-label="t('tool.folderView.deleteRawFileTitle')" @click="emit('requestDeleteFiles', [raw.rel_path], false)"><component :is="LuTrash2" class="size-4" aria-hidden="true" /></Button>
          </div>
        </div>
      </div>
    </div>
  </div></template>
