<script setup lang="ts">
import {
  Button,
  Checkbox,
} from '@/components/ui'
import { useI18n } from 'vue-i18n'
import {
  LuBookOpen,
  LuCheck,
  LuKeyboard,
  LuRefreshCw,
  LuSave,
  LuWand2,
  LuX,
} from 'vue-icons-plus/lu'
defineProps<{
  title: string
  docFormat: 'txt' | 'epub'
  chapterCount: number
  totalCharCount: number
  savedBadge: boolean
  hasUnsavedEdits: boolean
  saving: boolean
  converting: boolean
  polishing: boolean
  deleteSourceTxt: boolean
}>()

const emit = defineEmits<{
  'update:deleteSourceTxt': [val: boolean]
  save: []
  convertToEpub: []
  polish: []
  close: []
}>()

const { t } = useI18n()
</script>

<template><header
    class="flex min-h-[calc(3.5rem+var(--safe-area-top))] shrink-0 items-center justify-between gap-3 bg-card pt-[calc(var(--safe-area-top)+0.375rem)] pb-1.5 pl-[calc(var(--safe-area-left)+1rem)] pr-[calc(var(--safe-area-right)+1rem)] select-none"
  >
    <div class="flex min-w-0 items-center gap-3">
      <div
        class="flex h-9 w-9 shrink-0 items-center justify-center rounded-md bg-primary text-primary-foreground"
      >
        <LuBookOpen class="h-4 w-4" />
      </div><div class="min-w-0">
        <div class="flex items-center gap-2">
          <h1 class="truncate text-sm font-medium font-semibold text-foreground">
            {{ title }}
          </h1><span
            class="shrink-0 rounded-sm bg-secondary px-1.5 py-0.5 font-mono text-[11px] font-medium font-semibold uppercase text-secondary-foreground"
          >
            {{ docFormat }}
          </span><span
            v-if="savedBadge"
            class="inline-flex shrink-0 items-center gap-1 rounded-full bg-success/15 px-2.5 py-0.5 text-[11px] font-medium font-semibold text-success"
          >
            <LuCheck class="h-3.5 w-3.5" /><span>{{ t('tool.bookEditor.header.saved') }}</span>
          </span><span
            v-else-if="hasUnsavedEdits"
            class="shrink-0 rounded-full bg-warning/15 px-2.5 py-0.5 text-[11px] font-medium font-semibold text-warning"
          >
            {{ t('tool.bookEditor.header.unsaved') }}
          </span>
        </div><p class="truncate text-[11px] font-medium text-muted-foreground">
          {{
            t('tool.bookEditor.header.stats', {
              chapters: chapterCount,
              chars: totalCharCount.toLocaleString(),
            })
          }}
        </p>
      </div>
    </div><div class="flex shrink-0 items-center gap-2">
      <div class="group relative">
        <Button variant="ghost" size="icon-sm" :aria-label="t('tool.bookEditor.header.shortcutsAria')" :title="t('tool.bookEditor.header.shortcutsAria')"><LuKeyboard class="h-4 w-4" /></Button><div
          class="pointer-events-none invisible absolute top-full right-0 z-20 mt-1.5 w-64 rounded-lg bg-muted p-3.5 text-xs text-foreground opacity-0 shadow-md transition group-focus-within:visible group-focus-within:opacity-100 group-hover:visible group-hover:opacity-100"
        >
          <p class="mb-2 text-xs font-medium font-semibold text-foreground">
            {{ t('tool.bookEditor.header.shortcutsHeading') }}
          </p><ul class="space-y-1.5 text-xs font-medium text-muted-foreground">
            <li class="flex justify-between gap-2">
              <span>{{ t('tool.bookEditor.header.scSave') }}</span><kbd class="font-mono text-foreground">Ctrl+S</kbd>
            </li><li class="flex justify-between gap-2">
              <span>{{ t('tool.bookEditor.header.scFind') }}</span><kbd class="font-mono text-foreground">Ctrl+F</kbd>
            </li><li class="flex justify-between gap-2">
              <span>{{ t('tool.bookEditor.header.scSplit') }}</span><kbd class="font-mono text-foreground">Ctrl+Shift+Enter</kbd>
            </li><li class="flex justify-between gap-2">
              <span>{{ t('tool.bookEditor.header.scNav') }}</span><kbd class="font-mono text-foreground">Alt+↑ / ↓</kbd>
            </li><li class="flex justify-between gap-2">
              <span>{{ t('tool.bookEditor.header.scExit') }}</span><kbd class="font-mono text-foreground">Esc</kbd>
            </li>
          </ul>
        </div>
      </div><template v-if="docFormat === 'txt'">
        <div class="hidden sm:block">
          <label class="inline-flex cursor-pointer items-start gap-2.5 text-sm"><Checkbox :model-value="deleteSourceTxt" @update:model-value="emit('update:deleteSourceTxt', $event)" /><span class="min-w-0 leading-snug"><span class="block font-medium text-foreground">{{ t('tool.bookEditor.header.deleteTxtAfter') }}</span></span></label>
        </div><Button variant="outline" :disabled="saving || converting || chapterCount === 0" @click="emit('save')"><LuSave class="h-4 w-4" /><span>{{ saving ? t('tool.actions.saving') : t('tool.bookEditor.header.saveTxt') }}</span></Button><Button :disabled="converting || saving || chapterCount === 0" @click="emit('convertToEpub')"><LuBookOpen class="h-4 w-4" /><span>{{ converting ? t('tool.bookEditor.header.packing') : t('tool.bookEditor.header.convertToEpub') }}</span></Button>
      </template><template v-else>
        <Button variant="secondary" :disabled="polishing || saving || chapterCount === 0" @click="emit('polish')"><LuRefreshCw v-if="polishing" class="h-4 w-4 animate-spin" /><LuWand2 v-else class="h-4 w-4" /><span class="hidden sm:inline">
            {{ polishing ? t('tool.bookEditor.header.polishing') : t('tool.bookEditor.header.polish') }}
          </span></Button><Button :disabled="saving || polishing || chapterCount === 0" :title="t('tool.bookEditor.header.saveCtrlS')" @click="emit('save')"><LuSave class="h-4 w-4" /><span>{{ saving ? t('tool.actions.saving') : t('tool.common.save') }}</span></Button>
      </template><Button variant="ghost" size="icon-sm" :title="t('tool.bookEditor.header.exitWorkbench')" :aria-label="t('tool.bookEditor.header.exitWorkbench')" @click="emit('close')"><LuX class="h-4 w-4" /></Button>
    </div>
  </header></template>
