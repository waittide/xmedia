<script setup lang="ts">
import {
  Button,
  FormField,
} from '@/components/ui'
import { computed, nextTick, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuAlertTriangle,
  LuChevronDown,
  LuChevronRight,
  LuFolderPlus,
  LuGripVertical,
  LuListTree,
  LuMerge,
  LuPencil,
  LuPlus,
  LuRefreshCw,
  LuSearch,
  LuTrash2,
  LuX,
} from 'vue-icons-plus/lu'
export interface TocChapterSummary {
  key: string
  title: string
  level: number
  charCount: number
  hasRichMedia: boolean
}

const props = defineProps<{
  chapters: TocChapterSummary[]
  activeIndex: number
  activeCharCount: number
  docFormat: string
  resegmenting: boolean
  resetKey: number
}>()

const emit = defineEmits<{
  select: [idx: number]
  insertBelow: [idx: number]
  insertVolumeBelow: [idx: number]
  toggleLevel: [idx: number]
  rename: [idx: number, newTitle: string]
  mergePrev: [idx: number]
  delete: [idx: number]
  reorder: [fromIdx: number, targetIdx: number, pos: 'before' | 'after']
  autoDetectHierarchy: []
  flattenLevels: []
  syncTitlesFromBody: []
  resegmentTxt: [chapterRegex?: string, volumeRegex?: string]
}>()

const { t } = useI18n()

const tocSearchQuery = ref('')
const onlyShowAnomalies = ref(false)
const tocToolsOpen = ref(false)
const renamingIdx = ref<number | null>(null)
const renameDraft = ref('')
const draggingIdx = ref<number | null>(null)
const dragOverIdx = ref<number | null>(null)
const dragDropPos = ref<'before' | 'after'>('after')

const regexPanelOpen = ref(false)
const chapterRegexInput = ref('')
const volumeRegexInput = ref('')

const regexPresets = computed(() => [
  { label: t('tool.bookEditor.toc.presetDefault'), chapter: '', volume: '' },
  {
    label: t('tool.bookEditor.toc.presetNumeric'),
    chapter: '^\\s*\\d{1,4}[\\.、\\s]\\s*\\S+.*$',
    volume: '',
  },
  {
    label: t('tool.bookEditor.toc.presetCnChapter'),
    chapter: '^\\s*第[零一二三四五六七八九十百千万两0-9]+[章节回话集].*$',
    volume: '^\\s*第[零一二三四五六七八九十百千万两0-9]+[卷部篇册].*$',
  },
  {
    label: t('tool.bookEditor.toc.presetEnChapter'),
    chapter: '(?i)^\\s*(?:chapter|section|prologue|epilogue)\\b.*$',
    volume: '(?i)^\\s*(?:volume|book|part)\\b.*$',
  },
])

watch(
  () => props.resetKey,
  () => {
    tocSearchQuery.value = ''
    onlyShowAnomalies.value = false
    tocToolsOpen.value = false
    regexPanelOpen.value = false
    renamingIdx.value = null
  },
)

const VOLUME_TITLE_RE =
  /^\s*(?:第\s*[零一二三四五六七八九十百千万两〇廿卅卌壹贰叁肆伍陆柒捌玖拾佰仟0-9０-９]+\s*[卷部集册篇](?:[\s：:、—\-].*)?|卷\s*[零一二三四五六七八九十百千万两〇廿卅卌壹贰叁肆伍陆柒捌玖拾佰仟0-9０-９]+.*|(?:volume|vol\.?|book|part)\s+[0-9ivxlcdm]+.*)$/i

function isVolumeEntry(ch: TocChapterSummary, idx: number): boolean {
  if (ch.level !== 0 || ch.title === '书籍简介') return false
  const next = props.chapters[idx + 1]
  return Boolean(next && next.level > 0) || VOLUME_TITLE_RE.test(ch.title.trim())
}

function getChapterAnomaly(ch: TocChapterSummary, idx: number): 'short' | 'long' | null {
  const count = idx === props.activeIndex ? props.activeCharCount : ch.charCount
  if (count > 20000) return 'long'
  if (count < 80 && !ch.hasRichMedia && ch.title !== '书籍简介' && !isVolumeEntry(ch, idx)) {
    return 'short'
  }
  return null
}

const anomalyCount = computed(() =>
  props.chapters.reduce((acc, ch, idx) => (getChapterAnomaly(ch, idx) ? acc + 1 : acc), 0),
)

const filteredTocItems = computed(() => {
  const q = tocSearchQuery.value.trim().toLowerCase()
  const all = props.chapters.map((ch, idx) => ({
    ch,
    idx,
    anomaly: getChapterAnomaly(ch, idx),
  }))
  return all.filter(({ ch, idx, anomaly }) => {
    if (onlyShowAnomalies.value && !anomaly) return false
    if (!q) return true
    const label = (ch.title || `#${idx + 1}`).toLowerCase()
    return label.includes(q)
  })
})

const renameInputRef = ref<HTMLInputElement[] | HTMLInputElement | null>(null)

function startInlineRename(idx: number): void {
  const target = props.chapters[idx]
  if (!target) return
  renamingIdx.value = idx
  renameDraft.value = target.title
  void nextTick(() => {
    const el = Array.isArray(renameInputRef.value) ? renameInputRef.value[0] : renameInputRef.value
    el?.focus()
    el?.select()
  })
}

function commitInlineRename(): void {
  if (renamingIdx.value === null) return
  const idx = renamingIdx.value
  const cleanTitle = renameDraft.value.trim()
  renamingIdx.value = null
  if (cleanTitle) {
    emit('rename', idx, cleanTitle)
  }
}

function onTocDragStart(idx: number, ev: DragEvent): void {
  draggingIdx.value = idx
  if (ev.dataTransfer) {
    ev.dataTransfer.effectAllowed = 'move'
    ev.dataTransfer.setData('text/plain', String(idx))
  }
}

function onTocDragOver(idx: number, ev: DragEvent): void {
  if (draggingIdx.value === null || draggingIdx.value === idx) return
  const rect = (ev.currentTarget as HTMLElement).getBoundingClientRect()
  dragOverIdx.value = idx
  dragDropPos.value = ev.clientY < rect.top + rect.height / 2 ? 'before' : 'after'
}

function onTocDragEnd(): void {
  draggingIdx.value = null
  dragOverIdx.value = null
}

function onTocDrop(targetIdx: number): void {
  const fromIdx = draggingIdx.value
  const pos = dragDropPos.value
  draggingIdx.value = null
  dragOverIdx.value = null
  if (fromIdx === null || fromIdx === targetIdx) return
  emit('reorder', fromIdx, targetIdx, pos)
}
</script>

<template><aside
    class="flex w-68 shrink-0 flex-col bg-card select-none lg:w-76"
  >
    <!-- TOC Header + Search --><div class="space-y-2 p-2.5">
      <div class="flex items-center justify-between gap-1.5">
        <span class="px-1 text-xs font-medium font-semibold text-foreground">
          {{ t('tool.bookEditor.toc.heading', { count: chapters.length }) }}
        </span><div class="flex items-center gap-1">
          <Button size="xs" :variant="(tocToolsOpen) ? 'default' : 'outline'" :title="t('tool.bookEditor.toc.organizeHint')" @click="tocToolsOpen = !tocToolsOpen" class="h-7 rounded-md text-xs"><template #icon>
              <LuListTree class="h-3.5 w-3.5" />
            </template></Button><Button size="xs" :variant="(regexPanelOpen) ? 'default' : 'outline'" v-if="docFormat === 'txt'" @click="regexPanelOpen = !regexPanelOpen" class="h-7 rounded-md text-xs"><template #icon>
              <LuChevronDown v-if="regexPanelOpen" class="h-3.5 w-3.5" /><LuChevronRight v-else class="h-3.5 w-3.5" />
            </template></Button>
        </div>
      </div><div class="grid grid-cols-2 gap-1.5">
        <Button variant="secondary" @click="emit('insertVolumeBelow', activeIndex)" class="w-full"><LuFolderPlus class="h-3.5 w-3.5" /><span>{{ t('tool.bookEditor.toc.newVolume') }}</span></Button><Button variant="secondary" @click="emit('insertBelow', activeIndex)" class="w-full"><LuPlus class="h-3.5 w-3.5" /><span>{{ t('tool.bookEditor.toc.newChapter') }}</span></Button>
      </div><div class="flex items-center gap-1.5">
        <div class="min-w-0 flex-1">
          <FormField size="sm" v-model="tocSearchQuery" :aria-label="t('tool.bookEditor.toc.searchPlaceholder')" :placeholder="t('tool.bookEditor.toc.searchPlaceholder')"><template #leading>
              <LuSearch class="h-4 w-4" />
            </template><template v-if="tocSearchQuery" #trailing>
              <Button variant="ghost" size="icon-sm" :aria-label="t('tool.actions.close')" @click="tocSearchQuery = ''"><LuX class="h-3.5 w-3.5" /></Button>
            </template></FormField>
        </div><Button size="xs" :variant="(onlyShowAnomalies) ? 'default' : 'outline'" v-if="anomalyCount > 0 || onlyShowAnomalies" :title="t('tool.bookEditor.toc.anomalyHint')" @click="onlyShowAnomalies = !onlyShowAnomalies" class="h-7 rounded-md text-xs"><template #icon>
            <LuAlertTriangle class="h-3.5 w-3.5" />
          </template></Button>
      </div>
    </div><!-- Collapsible Batch TOC Hierarchy & Sync Panel --><div
      v-if="tocToolsOpen"
      class="mx-2 mb-2 space-y-1.5 rounded-md bg-muted p-2.5"
    >
      <div class="grid grid-cols-2 gap-1.5">
        <Button variant="outline" :title="t('tool.bookEditor.toc.autoHierarchy')" @click="emit('autoDetectHierarchy')" class="w-full">{{ t('tool.bookEditor.toc.autoHierarchyBtn') }}</Button><Button variant="outline" :title="t('tool.bookEditor.toc.flattenLevels')" @click="emit('flattenLevels')" class="w-full">{{ t('tool.bookEditor.toc.flattenLevelsBtn') }}</Button>
      </div><Button variant="secondary" :title="t('tool.bookEditor.toc.syncFromHeadings')" @click="emit('syncTitlesFromBody')" class="w-full">{{ t('tool.bookEditor.toc.syncFromHeadingsBtn') }}</Button>
    </div><!-- Collapsible TXT Regex Panel --><div
      v-if="docFormat === 'txt' && regexPanelOpen"
      class="mx-2 mb-2 space-y-2 rounded-md bg-muted p-2.5"
    >
      <div class="flex flex-wrap gap-1">
        <Button size="xs" variant="outline" v-for="p in regexPresets" :key="p.label" @click="chapterRegexInput = p.chapter; volumeRegexInput = p.volume" class="h-7 rounded-md text-xs"><span>{{ p.label }}</span></Button>
      </div><FormField size="sm" v-model="chapterRegexInput" :label="t('tool.bookEditor.toc.chapterRegexLabel')" /><FormField size="sm" v-model="volumeRegexInput" :label="t('tool.bookEditor.toc.volumeRegexLabel')" /><Button :disabled="resegmenting" @click="emit('resegmentTxt', chapterRegexInput.trim() || undefined, volumeRegexInput.trim() || undefined)" class="w-full"><LuRefreshCw class="h-3.5 w-3.5" :class="resegmenting ? 'animate-spin' : ''" /><span>{{ t('tool.bookEditor.toc.resegmentBtn') }}</span></Button>
    </div><!-- Draggable Chapter Rows (Sibling interactive controls — zero nested button/option A11y violation) --><nav
      class="flex-1 space-y-0.5 overflow-y-auto p-1.5"
      :aria-label="t('tool.bookEditor.toc.heading', { count: chapters.length })"
    >
      <div
        v-for="{ ch, idx, anomaly } in filteredTocItems"
        :key="ch.key"
        :draggable="!tocSearchQuery && !onlyShowAnomalies && renamingIdx !== idx"
        class="group relative flex min-h-10 items-center gap-1 rounded-md px-2 transition"
        :class="[ ch.level > 0 ? 'pl-5' : '', activeIndex === idx ? 'bg-secondary text-secondary-foreground' : 'text-muted-foreground hover:bg-muted hover:text-foreground', dragOverIdx === idx && dragDropPos === 'before' ? 'border-t-2 border-primary' : '', dragOverIdx === idx && dragDropPos === 'after' ? 'border-b-2 border-primary' : '', ]"
        @dragstart="onTocDragStart(idx, $event)"
        @dragover.prevent="onTocDragOver(idx, $event)"
        @dragend="onTocDragEnd"
        @drop.prevent="onTocDrop(idx)"
      >
        <LuGripVertical
          v-if="!tocSearchQuery"
          aria-hidden="true"
          class="h-3.5 w-3.5 shrink-0 cursor-grab opacity-35 group-hover:opacity-80"
        /><button
          type="button"
          class="shrink-0 rounded-sm px-1.5 py-0.5 text-[11px] font-medium font-semibold transition hover:opacity-90"
          :class="ch.level > 0 ? 'bg-muted text-muted-foreground' : isVolumeEntry(ch, idx) ? 'bg-primary text-primary-foreground' : 'bg-muted text-muted-foreground'"
          @click="emit('toggleLevel', idx)"
        >
          {{
            ch.level > 0
              ? t('tool.bookEditor.toc.subChapter')
              : isVolumeEntry(ch, idx)
                ? t('tool.bookEditor.toc.volume')
                : t('tool.bookEditor.toc.chapter')
          }}
        </button><input
          v-if="renamingIdx === idx"
          ref="renameInputRef"
          v-model="renameDraft"
          type="text"
          :aria-label="t('tool.bookEditor.toc.renameAria')"
          class="h-7 min-w-0 flex-1 rounded-sm border border-primary bg-card px-2 text-xs text-foreground outline-none"
          @keydown.enter.prevent="commitInlineRename"
          @keydown.esc.prevent="renamingIdx = null"
          @blur="commitInlineRename"
        /><button
          v-else
          type="button"
          :aria-current="activeIndex === idx ? 'true' : undefined"
          class="flex min-w-0 flex-1 items-center gap-1.5 py-1.5 text-left outline-none focus-visible:underline"
          @click="emit('select', idx)"
          @dblclick="startInlineRename(idx)"
        >
          <span
            class="min-w-0 flex-1 truncate text-xs"
            :class="ch.level === 0 ? 'font-semibold' : 'font-normal'"
          >
            {{ ch.title || `#${idx + 1}` }}
          </span><span
            v-if="anomaly"
            class="shrink-0 rounded-sm px-1.5 py-0.5 text-[11px] font-medium font-semibold group-hover:hidden"
            :class="anomaly === 'short' ? 'bg-warning/15 text-warning' : 'bg-destructive/15 text-destructive'"
          >
            {{ anomaly === 'short' ? t('tool.bookEditor.toc.anomalyShort') : t('tool.bookEditor.toc.anomalyLong') }}
          </span>
        </button><div
          v-if="renamingIdx !== idx"
          class="hidden shrink-0 items-center gap-0.5 group-hover:flex group-focus-within:flex"
        >
          <Button variant="ghost" size="icon-sm" :title="t('tool.bookEditor.toc.renameAria')" :aria-label="t('tool.bookEditor.toc.renameAria')" @click="startInlineRename(idx)"><LuPencil class="h-3.5 w-3.5" /></Button><Button variant="ghost" size="icon-sm" v-if="idx > 0" :title="t('tool.bookEditor.toc.mergePrev')" :aria-label="t('tool.bookEditor.toc.mergePrev')" @click="emit('mergePrev', idx)"><LuMerge class="h-3.5 w-3.5" /></Button><Button variant="ghost" size="icon-sm" :title="t('tool.bookEditor.toc.deleteChapter')" :aria-label="t('tool.bookEditor.toc.deleteChapter')" @click="emit('delete', idx)"><LuTrash2 class="h-3.5 w-3.5 text-destructive" /></Button>
        </div>
      </div>
    </nav>
  </aside></template>
