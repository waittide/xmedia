<script setup lang="ts">
import { computed, ref } from 'vue'
import {
  LuCopy, LuDownload, LuMoreHorizontal, LuPencil, LuPlus, LuRotateCw, LuTrash2, LuUpload, LuX,
} from 'vue-icons-plus/lu'
import {
  Button, DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator,
  DropdownMenuTrigger, Input, SimpleSelect,
} from '@/components/ui'
import { useBookI18n } from '@/domains/book/i18n'
import { useDialogStore } from '@/stores/dialog'
import { usePreferencesStore } from '@/stores/preferences'
import { useSnackbarStore } from '@/stores/snackbar'
import type { ReaderScheme } from '@/types/api'

defineProps<{ canReset: boolean }>()
const emit = defineEmits<{ reset: [] }>()
const { t } = useBookI18n()
const dialogs = useDialogStore()
const preferencesStore = usePreferencesStore()
const snackbarStore = useSnackbarStore()
const schemeEditMode = ref<'none' | 'create' | 'rename'>('none')
const schemeDraftName = ref('')
const importInputRef = ref<HTMLInputElement | null>(null)

const schemes = computed<ReaderScheme[]>(() => preferencesStore.reader.schemes ?? [])
const activeSchemeId = computed<string | null>(
  () => preferencesStore.reader.active_scheme_id ?? schemes.value[0]?.id ?? null,
)
const activeScheme = computed<ReaderScheme | null>(
  () => schemes.value.find((s) => s.id === activeSchemeId.value) ?? schemes.value[0] ?? null,
)

const schemeOptions = computed(() => schemes.value.map(({ id, name }) => ({ value: id, label: name })))

function startCreateScheme(): void {
  schemeEditMode.value = 'create'
  schemeDraftName.value = ''
}

function startRenameScheme(): void {
  if (!activeScheme.value) return
  schemeEditMode.value = 'rename'
  schemeDraftName.value = activeScheme.value.name
}

function cancelSchemeInput(): void {
  schemeEditMode.value = 'none'
  schemeDraftName.value = ''
}

function submitSchemeInput(): void {
  const clean = schemeDraftName.value.trim()
  if (!clean) return
  if (schemeEditMode.value === 'create') {
    const created = preferencesStore.createReaderScheme(clean)
    if (created) {
      snackbarStore.show(t('reader.schemeCreatedToast', { name: created.name }))
    }
  } else if (schemeEditMode.value === 'rename' && activeScheme.value) {
    if (preferencesStore.renameReaderScheme(activeScheme.value.id, clean)) {
      snackbarStore.show(t('reader.schemeRenamedToast', { name: clean }))
    }
  }
  cancelSchemeInput()
}

function handleDuplicateScheme(): void {
  const cur = activeScheme.value
  if (!cur) return
  const copyName = `${cur.name} ${t('reader.schemeCopySuffix')}`
  const cloned = preferencesStore.duplicateReaderScheme(cur.id, copyName)
  if (cloned) {
    snackbarStore.show(t('reader.schemeCreatedToast', { name: cloned.name }))
  }
}

async function handleDeleteScheme(): Promise<void> {
  const cur = activeScheme.value
  if (!cur || schemes.value.length <= 1) return
  const confirmed = await dialogs.confirm({
    title: t('reader.schemeDeleteBtn'),
    message: t('reader.schemeDeleteConfirm', { name: cur.name }),
    confirmText: t('reader.schemeDeleteBtn'),
    danger: true,
  })
  if (confirmed && preferencesStore.deleteReaderScheme(cur.id)) {
    snackbarStore.show(t('reader.schemeDeletedToast'))
  }
}

function handleExportSchemes(): void {
  const payload = JSON.stringify({ schemes: schemes.value }, null, 2)
  const blob = new Blob([payload], { type: 'application/json;charset=utf-8' })
  const url = URL.createObjectURL(blob)
  const a = document.createElement('a')
  a.href = url
  a.download = 'xmedia-reader-schemes.json'
  document.body.appendChild(a)
  a.click()
  document.body.removeChild(a)
  URL.revokeObjectURL(url)
  snackbarStore.show(t('reader.schemeExportedToast'))
}

async function handleImportFileChange(ev: Event): Promise<void> {
  const input = ev.target as HTMLInputElement | null
  const file = input?.files?.[0]
  if (input) input.value = ''
  if (!file) return
  try {
    const text = await file.text()
    const count = preferencesStore.importReaderSchemes(text)
    if (count > 0) {
      snackbarStore.show(t('reader.schemeImportedToast', { count }))
    } else {
      snackbarStore.show({ message: t('reader.schemeImportError'), tone: 'error' })
    }
  } catch {
    snackbarStore.show({ message: t('reader.schemeImportError'), tone: 'error' })
  }
}

async function confirmReset(): Promise<void> {
  if (await dialogs.confirm({
    title: t('reader.resetTypography'),
    message: t('reader.resetConfirm'),
    confirmText: t('reader.resetTypography'),
  })) emit('reset')
}
</script>

<template>
  <section data-reader-schemes>
    <div v-if="schemeEditMode === 'none'" class="flex items-center gap-2">
      <span class="max-w-[35%] text-sm font-medium">{{ t('reader.schemesSection') }}</span>
      <div class="min-w-0 flex-1">
        <SimpleSelect
          :model-value="activeSchemeId ?? ''"
          :options="schemeOptions"
          :aria-label="t('reader.schemesSection')"
          class="h-10"
          @update:model-value="preferencesStore.selectReaderScheme"
        />
      </div>
      <DropdownMenu>
        <DropdownMenuTrigger as-child>
          <Button variant="outline" size="icon" class="size-10" :aria-label="t('reader.manageSchemes')" :title="t('reader.manageSchemes')">
            <LuMoreHorizontal aria-hidden="true" />
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          <DropdownMenuItem :disabled="schemes.length >= 32" @select="startCreateScheme">
            <LuPlus />{{ t('reader.schemeNewBtn') }}
          </DropdownMenuItem>
          <DropdownMenuItem :disabled="!activeScheme || schemes.length >= 32" @select="handleDuplicateScheme">
            <LuCopy />{{ t('reader.schemeCopyBtn') }}
          </DropdownMenuItem>
          <DropdownMenuItem :disabled="!activeScheme" @select="startRenameScheme">
            <LuPencil />{{ t('reader.schemeRenameBtn') }}
          </DropdownMenuItem>
          <DropdownMenuSeparator />
          <DropdownMenuItem @select="importInputRef?.click()"><LuUpload />{{ t('reader.schemeImportBtn') }}</DropdownMenuItem>
          <DropdownMenuItem @select="handleExportSchemes"><LuDownload />{{ t('reader.schemeExportBtn') }}</DropdownMenuItem>
          <DropdownMenuSeparator />
          <DropdownMenuItem :disabled="!canReset" @select="confirmReset"><LuRotateCw />{{ t('reader.resetTypography') }}</DropdownMenuItem>
          <DropdownMenuItem variant="destructive" :disabled="schemes.length <= 1" @select="handleDeleteScheme">
            <LuTrash2 />{{ t('reader.schemeDeleteBtn') }}
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
    <form v-else class="flex items-center gap-2" @submit.prevent="submitSchemeInput" @keydown.esc.stop.prevent="cancelSchemeInput">
      <Input
        v-model="schemeDraftName"
        maxlength="64"
        autofocus
        class="h-10 min-w-0 flex-1"
        :placeholder="t('reader.schemeNamePlaceholder')"
        :aria-label="t('reader.schemeNamePlaceholder')"
      />
      <Button type="submit" class="h-10" :disabled="!schemeDraftName.trim()">{{ t('reader.schemeSaveBtn') }}</Button>
      <Button variant="ghost" size="icon" :aria-label="t('detail.cancel')" @click="cancelSchemeInput"><LuX /></Button>
    </form>
    <input ref="importInputRef" type="file" accept=".json,application/json" class="hidden" @change="handleImportFileChange" />
  </section>
</template>
