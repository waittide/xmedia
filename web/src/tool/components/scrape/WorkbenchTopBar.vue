<script setup lang="ts">
import {
  Button,
  Checkbox,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
  FormField,
  SegmentedControl,
} from '@/components/ui'
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  LuArrowDown,
  LuArrowLeft,
  LuArrowUp,
  LuBookOpen,
  LuCheckCircle2,
  LuChevronDown,
  LuClapperboard,
  LuDisc3,
  LuLayers,
  LuPanelLeft,
  LuSlidersHorizontal,
  LuX,
} from 'vue-icons-plus/lu'
import { buildArtworkUrl } from '../../api'
import { entryCompositeKey, isEntryComplete } from '../../completeness'
import type { MediaFileDetail, MediaFileEntry } from '../../types'

type DropdownFilter = 'all' | 'incomplete' | 'missing_cover' | 'saved'

const props = defineProps<{
  detail: MediaFileDetail | null
  entries: MediaFileEntry[]
  savedKeys: Set<string>
  artworkVersion: number
  artworkVersions?: Record<string, number>
  sidebarCollapsed: boolean
  showCompactQueueDropdown: boolean
  queueDropdownOpen: boolean
  hasPrev: boolean
  hasNext: boolean
  positionLabel: string
  isCurrentDirty: boolean
  autoSearchOnSwitch: boolean
}>()

const emit = defineEmits<{
  exit: []
  toggleSidebar: []
  step: [delta: -1 | 1]
  selectEntry: [entry: MediaFileEntry]
  'update:queueDropdownOpen': [value: boolean]
  'update:autoSearchOnSwitch': [value: boolean]
}>()

const { t } = useI18n()
const quickMenuOpen = ref(false)
const dropdownQuery = ref('')
const dropdownFilter = ref<DropdownFilter>('all')

const dropdownFilterOptions = computed(() => [
  { value: 'all' as const, label: t('tool.workbench.queue.tabAll') },
  { value: 'incomplete' as const, label: t('tool.workbench.queue.tabIncomplete') },
  { value: 'missing_cover' as const, label: t('tool.row.missingCover') },
  { value: 'saved' as const, label: t('tool.workbench.queue.tabSaved') },
])

watch(
  () => props.showCompactQueueDropdown,
  (visible) => {
    if (!visible) emit('update:queueDropdownOpen', false)
  },
)

function resolveArtworkVersion(rootId: string, relPath: string): number {
  return props.artworkVersion + (props.artworkVersions?.[`${rootId}::${relPath}`] ?? 0)
}

const dropdownEntries = computed(() => {
  const q = dropdownQuery.value.trim().toLowerCase()
  return props.entries.filter((e) => {
    const key = entryCompositeKey(e)
    if (dropdownFilter.value === 'incomplete' && isEntryComplete(e)) return false
    if (dropdownFilter.value === 'missing_cover' && e.completeness.has_cover) return false
    if (dropdownFilter.value === 'saved' && !props.savedKeys.has(key)) return false
    if (q) {
      const hay = `${e.display_title} ${e.file_name} ${e.display_subtitle}`.toLowerCase()
      if (!hay.includes(q)) return false
    }
    return true
  })
})

const savedSessionCount = computed(() => {
  let n = 0
  for (const e of props.entries) {
    if (props.savedKeys.has(entryCompositeKey(e))) n += 1
  }
  return n
})
</script>

<template><div
    class="relative z-20 flex shrink-0 flex-wrap items-center justify-between gap-2 bg-card px-3.5 py-2"
  >
    <!-- Left: Exit & Sidebar Queue Toggle --><div class="flex shrink-0 items-center gap-1.5">
      <Button variant="secondary" @click="emit('exit')"><component :is="LuArrowLeft" class="size-4 shrink-0" aria-hidden="true" />{{ t('tool.workbench.topBar.exitScrape') }}</Button><Button variant="ghost" size="icon-sm" :title="
          sidebarCollapsed
            ? t('tool.workbench.topBar.expandQueue')
            : t('tool.workbench.topBar.collapseQueue')
        " :aria-label="
          sidebarCollapsed
            ? t('tool.workbench.topBar.expandQueue')
            : t('tool.workbench.topBar.collapseQueue')
        " @click="emit('toggleSidebar')" class="hidden sm:inline-flex"><component :is="LuPanelLeft" class="size-4" aria-hidden="true" /></Button>
    </div><!-- Center: Stepper + Current Entry Indicator --><div class="relative flex min-w-0 flex-1 items-center justify-center gap-1.5">
      <Button variant="ghost" size="icon-sm" :title="t('tool.workbench.queue.prevItem')" :disabled="!hasPrev" :aria-label="t('tool.workbench.queue.prevItem')" @click="emit('step', -1)"><component :is="LuArrowUp" class="size-4" aria-hidden="true" /></Button><DropdownMenu v-if="showCompactQueueDropdown" :open="queueDropdownOpen" @update:open="emit('update:queueDropdownOpen', $event)"><DropdownMenuTrigger as-child><button
            type="button"
            class="text-xs font-medium flex h-8 max-w-[min(420px,55vw)] min-w-0 cursor-pointer items-center gap-2 rounded-full bg-background px-3 text-foreground transition hover:bg-muted"
            :title="t('tool.workbench.topBar.quickSwitchTitle')"
          >
            <span
              v-if="positionLabel"
              class="text-[11px] font-medium shrink-0 rounded-full bg-primary px-1.5 py-0.5 font-mono text-primary-foreground"
            >
              {{ positionLabel }}
            </span><span class="min-w-0 flex-1 truncate">
              {{ detail?.entry.file_name || t('tool.workbench.topBar.noSelection') }}
            </span><span
              v-if="isCurrentDirty"
              class="text-[11px] font-medium shrink-0 rounded-full bg-warning/15 px-1.5 py-0.5 text-warning"
            >
              {{ t('tool.inspector.unsaved') }}
            </span><LuChevronDown
              class="h-3.5 w-3.5 shrink-0 opacity-70 transition"
              
              aria-hidden="true"
            />
          </button></DropdownMenuTrigger><DropdownMenuContent align="start" side="bottom"><div class="flex max-h-[64vh] w-[min(420px,88vw)] flex-col overflow-hidden">
            <div class="shrink-0 space-y-2 bg-muted p-2.5">
              <div class="flex items-center justify-between gap-2">
                <span class="text-xs font-medium text-foreground">
                  {{ t('tool.workbench.topBar.quickSwitchLabel', { count: entries.length }) }}
                </span><Button variant="ghost" size="icon-sm" :aria-label="t('tool.workbench.topBar.closeMenu')" @click="quickMenuOpen = false"><component :is="LuX" class="size-4" aria-hidden="true" /></Button>
              </div><FormField size="sm" v-model="dropdownQuery" type="search" clearable :placeholder="t('tool.workbench.topBar.searchPlaceholder')" :aria-label="t('tool.workbench.topBar.searchPlaceholder')" /><SegmentedControl size="sm" v-model="dropdownFilter" :options="dropdownFilterOptions" />
            </div><div class="min-h-0 flex-1 space-y-1 overflow-y-auto p-1.5">
              <div
                v-if="dropdownEntries.length === 0"
                class="text-xs py-8 text-center text-muted-foreground"
              >
                {{ t('tool.workbench.queue.emptyFiltered') }}
              </div><button
                v-for="entry in dropdownEntries"
                :key="entryCompositeKey(entry)"
                type="button"
                role="menuitem"
                class="flex w-full cursor-pointer items-center gap-2.5 rounded-md px-2.5 py-2 text-left transition"
                :class="detail && entryCompositeKey(detail.entry) === entryCompositeKey(entry) ? 'bg-secondary text-secondary-foreground' : 'text-foreground hover:bg-muted'"
                @click="emit('selectEntry', entry)"
              >
                <div
                  class="shrink-0 overflow-hidden rounded-sm bg-muted"
                  :class="entry.media_kind === 'music' ? 'h-9 w-9' : 'h-10 w-8'"
                >
                  <img
                    v-if="entry.completeness.has_cover"
                    :src="
                      buildArtworkUrl(
                        entry.root_id,
                        entry.rel_path,
                        entry.media_kind,
                        resolveArtworkVersion(entry.root_id, entry.rel_path),
                        entry.media_kind === 'video' ? 'poster' : 'cover',
                      )
                    "
                    alt=""
                    loading="lazy"
                    referrerpolicy="no-referrer"
                    class="h-full w-full object-cover"
                  /><div
                    v-else
                    class="flex h-full w-full items-center justify-center text-muted-foreground/50"
                  >
                    <LuBookOpen v-if="entry.media_kind === 'book'" class="h-3.5 w-3.5" aria-hidden="true" /><LuLayers v-else-if="entry.media_kind === 'comic'" class="h-3.5 w-3.5" aria-hidden="true" /><LuDisc3 v-else-if="entry.media_kind === 'music'" class="h-3.5 w-3.5" aria-hidden="true" /><LuClapperboard v-else class="h-3.5 w-3.5" aria-hidden="true" />
                  </div>
                </div><div class="min-w-0 flex-1">
                  <div class="text-xs font-medium truncate">
                    {{ entry.display_title || entry.file_name }}
                  </div><div class="text-[11px] font-medium truncate font-mono opacity-70">
                    {{ entry.file_name }}
                  </div>
                </div><span
                  v-if="savedKeys.has(entryCompositeKey(entry))"
                  class="inline-flex shrink-0 items-center text-success"
                  :aria-label="t('tool.workbench.queue.sessionSaved')"
                >
                  <LuCheckCircle2 class="h-3.5 w-3.5" aria-hidden="true" />
                </span><span
                  v-else-if="!entry.completeness.has_cover"
                  class="text-[11px] font-medium shrink-0 rounded-full bg-warning/15 px-1.5 py-0.5 text-warning"
                >
                  {{ t('tool.workbench.queue.badgeMissingCover') }}
                </span>
              </button>
            </div>
          </div></DropdownMenuContent></DropdownMenu><div
        v-else
        class="text-xs font-medium flex h-8 max-w-[min(440px,48vw)] min-w-0 items-center gap-2 rounded-full bg-muted px-3 text-foreground"
      >
        <span
          v-if="positionLabel"
          class="text-[11px] font-medium shrink-0 rounded-full bg-primary px-1.5 py-0.5 font-mono text-primary-foreground"
        >
          {{ positionLabel }}
        </span><span class="min-w-0 flex-1 truncate">
          {{ detail?.entry.file_name || t('tool.workbench.topBar.noSelection') }}
        </span><span
          v-if="isCurrentDirty"
          class="text-[11px] font-medium shrink-0 rounded-full bg-warning/15 px-1.5 py-0.5 text-warning"
        >
          {{ t('tool.inspector.unsaved') }}
        </span>
      </div><Button variant="ghost" size="icon-sm" :title="t('tool.workbench.queue.nextItem')" :disabled="!hasNext" :aria-label="t('tool.workbench.queue.nextItem')" @click="emit('step', 1)"><component :is="LuArrowDown" class="size-4" aria-hidden="true" /></Button>
    </div><!-- Right: Session Saved Counter & Strategy Menu --><div class="flex shrink-0 items-center gap-2">
      <span
        class="text-[11px] font-medium hidden rounded-full bg-muted px-2.5 py-1 font-mono text-muted-foreground sm:inline-flex"
      >
        {{ t('tool.workbench.topBar.savedCounter', { saved: savedSessionCount, total: entries.length }) }}
      </span><div class="hidden xl:inline-flex">
        <label class="inline-flex cursor-pointer items-start gap-2.5 text-sm"><Checkbox :model-value="autoSearchOnSwitch" @update:model-value="emit('update:autoSearchOnSwitch', $event)" /><span class="min-w-0 leading-snug"><span class="block font-medium text-foreground">{{ t('tool.workbench.topBar.autoSearchShort') }}</span></span></label>
      </div><DropdownMenu v-model:open="quickMenuOpen"><DropdownMenuTrigger as-child><Button variant="ghost" size="icon-sm" :title="t('tool.workbench.topBar.optionsMenu')" :aria-label="t('tool.workbench.topBar.optionsMenu')"><component :is="LuSlidersHorizontal" class="size-4" aria-hidden="true" /></Button></DropdownMenuTrigger><DropdownMenuContent align="end" side="bottom"><DropdownMenuItem @select="emit('update:autoSearchOnSwitch', !autoSearchOnSwitch)" :class="(autoSearchOnSwitch) ? 'bg-accent font-medium' : ''"><span class="flex-1 truncate">{{ t('tool.workbench.topBar.autoSearchFull') }}</span></DropdownMenuItem></DropdownMenuContent></DropdownMenu>
    </div>
  </div></template>
